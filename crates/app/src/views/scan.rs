use crate::app::{EngineState, RustyClamApp, ScanRunning, ScanRuntime, ScanScope};
use crate::format::{compact_path, file_name, format_bytes, format_duration};
use crate::i18n::{Strings, format as fmt};
use crate::icons::{Icon, icon, spinning};
use crate::picker::PickerPurpose;
use crate::theme::*;
use crate::views::Layout;
use crate::widgets::*;
use gpui::{
    ClickEvent, Context, Div, FontWeight, IntoElement, SharedString, Stateful, div, prelude::*, px,
    relative,
};
use rustyclam_protocol::types::{Detection, Language, ScanReport, ScanStatus};

fn radio_mark(selected: bool, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.))
        .rounded_full()
        .border_1()
        .border_color(if selected {
            theme.accent
        } else {
            theme.border_strong
        })
        .when(selected, |this| {
            this.child(div().size(px(8.)).rounded_full().bg(theme.accent))
        })
}

#[allow(clippy::too_many_arguments)]
fn scope_option(
    id: &'static str,
    scope: ScanScope,
    selected: bool,
    title: &'static str,
    description: &'static str,
    theme: &Theme,
    locked: bool,
    cx: &mut Context<RustyClamApp>,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(12.))
        .p(px(12.))
        .rounded(px(10.))
        .border_1()
        .border_color(if selected { theme.accent } else { theme.border })
        .bg(if selected {
            theme.accent_soft
        } else {
            theme.surface
        })
        .when(!selected && !locked, |this| {
            this.cursor_pointer()
                .hover(|style| style.border_color(theme.border_strong))
        })
        .when(locked, |this| this.opacity(0.65))
        .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| app.set_scan_scope(scope, cx)))
        .child(radio_mark(selected, theme))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(TEXT_BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.text_muted)
                        .child(description),
                ),
        )
}

fn progress_bar(fraction: f32, theme: &Theme) -> Div {
    div()
        .w_full()
        .h(px(6.))
        .rounded_full()
        .bg(theme.track)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(theme.accent)
                .w(relative(fraction.clamp(0.015, 1.0))),
        )
}

fn detection_row(
    app: &RustyClamApp,
    index: usize,
    detection: &Detection,
    theme: &Theme,
    s: &Strings,
    compact: bool,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let detection = detection.clone();
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .py(px(10.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(32.))
                .rounded(px(9.))
                .bg(theme.danger_soft)
                .child(icon(Icon::Alert, 16.0, theme.danger)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(TEXT_BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .child(file_name(&detection.path)),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.text_faint)
                        .child(compact_path(&detection.path, if compact { 44 } else { 92 })),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.danger)
                        .child(detection.signature.clone()),
                ),
        )
        .child(
            button(
                app,
                cx,
                SharedString::from(format!("det-quarantine-{index}")),
                s.quarantine_action,
                None,
                theme,
                ButtonKind::DangerGhost,
                ControlSize::Small,
                true,
            )
            .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| {
                app.ask_quarantine(detection.clone(), cx)
            })),
        )
}

fn detections_block(
    app: &RustyClamApp,
    detections: &[Detection],
    scan_id: &str,
    theme: &Theme,
    s: &Strings,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let compact = layout.is_compact();
    let mut block = div().flex().flex_col().gap(px(8.)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(section_label(s.scan_detections_title, theme))
            .when(detections.len() > 1, |this| {
                this.child(
                    button(
                        app,
                        cx,
                        SharedString::from(format!("quarantine-all-{scan_id}")),
                        s.quarantine_all,
                        None,
                        theme,
                        ButtonKind::DangerGhost,
                        ControlSize::Small,
                        true,
                    )
                    .on_click(cx.listener(
                        move |app, _: &ClickEvent, _, cx| {
                            let detections = current_detections(app);
                            app.ask_quarantine_all(detections, cx);
                        },
                    )),
                )
            }),
    );
    let total = detections.len();
    let mut rows = div().flex().flex_col();
    for (index, detection) in detections.iter().enumerate() {
        rows = rows.child(
            detection_row(app, index, detection, theme, s, compact, cx)
                .when(index + 1 < total, |this| {
                    this.border_b_1().border_color(theme.border)
                }),
        );
    }
    block = block.child(panel(theme).px(px(18.)).py(px(2.)).child(rows));
    block
}

fn current_detections(app: &RustyClamApp) -> Vec<Detection> {
    match &app.scan {
        ScanRuntime::Running(run) => run.detections.clone(),
        ScanRuntime::Finished(report) => report.detections.clone(),
        _ => Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn stats_row(
    files: u64,
    threats: usize,
    errors: u64,
    elapsed_ms: u64,
    language: Language,
    s: &Strings,
    theme: &Theme,
    compact: bool,
) -> Div {
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(if compact { 20. } else { 32. }))
        .flex_wrap();
    row = row
        .child(stat_block(s.scan_stat_files, files.to_string(), theme))
        .child(stat_block(s.scan_stat_threats, threats.to_string(), theme))
        .child(stat_block(s.scan_stat_errors, errors.to_string(), theme))
        .child(stat_block(
            s.scan_stat_elapsed,
            format_duration(elapsed_ms, language),
            theme,
        ));
    row
}

fn render_running(
    app: &RustyClamApp,
    run: &ScanRunning,
    language: Language,
    theme: &Theme,
    s: &Strings,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let compact = layout.is_compact();
    let fraction = if run.total == 0 {
        0.0
    } else {
        run.done as f32 / run.total as f32
    };
    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(section_label(s.scan_progress_title, theme))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_SMALL))
                        .text_color(theme.text_muted)
                        .child(fmt(
                            s.scan_progress_counts,
                            &[
                                ("done", &run.done.to_string()),
                                ("total", &run.total.to_string()),
                            ],
                        )),
                ),
        )
        .child(progress_bar(fraction, theme))
        .child(stats_row(
            run.done,
            run.detections.len(),
            run.errors,
            run.started_at.elapsed().as_millis() as u64,
            language,
            s,
            theme,
            compact,
        ));
    if !run.current.as_os_str().is_empty() {
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .pt(px(2.))
                .child(
                    div()
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.text_faint)
                        .child(s.scan_progress_current),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.text_muted)
                        .child(compact_path(&run.current, if compact { 48 } else { 96 })),
                ),
        );
    }
    let mut page = div()
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(panel(theme).px(px(20.)).py(px(18.)).child(body));
    if !run.detections.is_empty() {
        page = page.child(detections_block(
            app,
            &run.detections,
            "running",
            theme,
            s,
            layout,
            cx,
        ));
    }
    page
}

fn render_finished(
    app: &RustyClamApp,
    report: &ScanReport,
    language: Language,
    theme: &Theme,
    s: &Strings,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let compact = layout.is_compact();
    let (text, color, icon_name) = match report.status {
        ScanStatus::Clean => (s.scan_done_clean.to_string(), theme.accent, Icon::Check),
        ScanStatus::ThreatsFound => (
            fmt(
                s.scan_done_threats,
                &[("n", &report.detections.len().to_string())],
            ),
            theme.danger,
            Icon::Alert,
        ),
        ScanStatus::CompletedWithErrors => (
            fmt(
                s.scan_done_completed_with_errors,
                &[
                    ("files", &report.files_scanned.to_string()),
                    ("errors", &report.errors.to_string()),
                ],
            ),
            theme.warning,
            Icon::Alert,
        ),
        ScanStatus::Cancelled => (
            fmt(
                s.scan_done_cancelled,
                &[("n", &report.files_scanned.to_string())],
            ),
            theme.warning,
            Icon::Info,
        ),
        ScanStatus::Failed => (
            s.overview_status_failed.to_string(),
            theme.danger,
            Icon::Alert,
        ),
    };
    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(icon(icon_name, 20.0, color))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(TEXT_SECTION))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(text),
                ),
        )
        .child(stats_row(
            report.files_scanned,
            report.detections.len(),
            report.errors,
            report.duration_ms,
            language,
            s,
            theme,
            compact,
        ));
    if report.files_scanned > 0 {
        body = body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(TEXT_TINY))
                .text_color(theme.text_faint)
                .child(format_bytes(report.bytes_scanned, language)),
        );
    }
    let mut page = div()
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(panel(theme).px(px(20.)).py(px(18.)).child(body));
    if !report.detections.is_empty() {
        page = page.child(detections_block(
            app,
            &report.detections,
            &report.id,
            theme,
            s,
            layout,
            cx,
        ));
    }
    page
}

pub fn render_scan(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let compact = layout.is_compact();
    let scanning = app.is_scanning();
    let locked = scanning;
    let language = app.settings.language;

    let mut page = div().flex().flex_col().gap(px(22.)).child(screen_header(
        s.scan_title,
        s.scan_subtitle,
        theme,
    ));

    let mut scope_block = div().flex().flex_col().gap(px(8.));
    scope_block = scope_block
        .child(scope_option(
            "scan-scope-quick",
            ScanScope::Quick,
            app.scan_scope == ScanScope::Quick,
            s.scope_quick,
            s.scope_quick_desc,
            theme,
            locked,
            cx,
        ))
        .child(scope_option(
            "scan-scope-custom",
            ScanScope::Custom,
            app.scan_scope == ScanScope::Custom,
            s.scope_custom,
            s.scope_custom_desc,
            theme,
            locked,
            cx,
        ));
    page = page.child(scope_block);

    let targets_block = match app.scan_scope {
        ScanScope::Quick => {
            let paths = app.quick_scan_paths();
            let mut list = div().flex().flex_col().gap(px(8.));
            for path in paths {
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .child(icon(Icon::Folder, 15.0, theme.accent))
                        .child(
                            div()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .font_family(FONT_MONO)
                                .text_size(px(TEXT_SMALL))
                                .text_color(theme.text_muted)
                                .child(compact_path(&path, if compact { 48 } else { 90 })),
                        ),
                );
            }
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.text_faint)
                        .child(s.targets_title),
                )
                .child(panel(theme).px(px(16.)).py(px(14.)).child(list))
        }
        ScanScope::Custom => {
            let mut content = div().flex().flex_col().gap(px(6.));
            if app.custom_paths.is_empty() {
                content = content.child(
                    div()
                        .text_size(px(TEXT_SMALL))
                        .text_color(theme.text_faint)
                        .child(s.targets_empty),
                );
            } else {
                let total = app.custom_paths.len();
                for (index, path) in app.custom_paths.iter().enumerate() {
                    let is_dir = app.custom_path_is_dir(path);
                    let path = path.clone();
                    let path_for_remove = path.clone();
                    let row = div()
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .min_h(px(34.))
                        .when(index + 1 < total, |this| {
                            this.border_b_1().border_color(theme.border)
                        })
                        .child(icon(
                            if is_dir { Icon::Folder } else { Icon::File },
                            15.0,
                            if is_dir {
                                theme.accent
                            } else {
                                theme.text_muted
                            },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .font_family(FONT_MONO)
                                .text_size(px(TEXT_SMALL))
                                .text_color(theme.text)
                                .child(compact_path(&path, if compact { 46 } else { 88 })),
                        );
                    let row = if locked {
                        row.opacity(0.6)
                    } else {
                        row.child(
                            icon_button(
                                app,
                                cx,
                                SharedString::from(format!("remove-target-{index}")),
                                Icon::Close,
                                theme,
                                ButtonKind::Ghost,
                                ControlSize::Small,
                                true,
                            )
                            .on_click(cx.listener(
                                move |app, _: &ClickEvent, _, cx| {
                                    app.remove_custom_path(&path_for_remove, cx)
                                },
                            )),
                        )
                    };
                    content = content.child(row);
                }
            }
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.text_faint)
                        .child(s.targets_title),
                )
                .child(panel(theme).px(px(16.)).py(px(10.)).child(content))
        }
    };
    page = page.child(targets_block);

    let mut actions = div().flex().items_center().gap(px(8.)).flex_wrap();
    if scanning {
        let cancelling = app.is_cancelling();
        actions = actions.child(
            button(
                app,
                cx,
                "scan-stop",
                if cancelling {
                    s.stopping_scan
                } else {
                    s.stop_scan
                },
                Some(Icon::Stop),
                theme,
                ButtonKind::Secondary,
                ControlSize::Normal,
                !cancelling,
            )
            .on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.cancel_scan(cx))),
        );
    } else {
        let can_start = app.engine_ready()
            && match app.scan_scope {
                ScanScope::Quick => true,
                ScanScope::Custom => !app.custom_paths.is_empty(),
            }
            && !app.is_updating();
        let mut start = button(
            app,
            cx,
            "scan-start",
            s.start_scan,
            Some(Icon::Scan),
            theme,
            ButtonKind::Primary,
            ControlSize::Normal,
            can_start,
        );
        if can_start {
            start = start.on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.start_scan(cx)));
        }
        actions = actions.child(start);
    }
    if app.scan_scope == ScanScope::Custom {
        let can_add = !locked;
        let mut add_folder = button(
            app,
            cx,
            "scan-add-folder",
            s.add_folder,
            Some(Icon::FolderPlus),
            theme,
            ButtonKind::Secondary,
            ControlSize::Normal,
            can_add,
        );
        if can_add {
            add_folder = add_folder.on_click(cx.listener(|app, _: &ClickEvent, _, cx| {
                app.open_picker(PickerPurpose::ScanFolder, cx)
            }));
        }
        let mut add_file = button(
            app,
            cx,
            "scan-add-file",
            s.add_file,
            Some(Icon::File),
            theme,
            ButtonKind::Secondary,
            ControlSize::Normal,
            can_add,
        );
        if can_add {
            add_file = add_file.on_click(cx.listener(|app, _: &ClickEvent, _, cx| {
                app.open_picker(PickerPurpose::ScanFile, cx)
            }));
        }
        actions = actions.child(add_folder).child(add_file);
    }
    page = page.child(actions);

    if scanning && app.is_cancelling() {
        page = page.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(spinning(
                    "scan-stopping-spinner",
                    Icon::Refresh,
                    14.0,
                    theme.warning,
                ))
                .child(
                    div()
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.warning)
                        .child(s.scan_stopping_hint),
                ),
        );
    }

    if !app.engine_ready() && !scanning {
        let (message, loading) = match &app.engine {
            EngineState::Loading { .. } => (app.loading_text(s), true),
            EngineState::Unavailable(_) => (s.overview_subtitle_engine_error.to_string(), false),
            EngineState::Ready(_) => (String::new(), false),
        };
        if !message.is_empty() {
            let leading = if loading {
                spinning("scan-engine-spinner", Icon::Refresh, 14.0, theme.text_faint)
            } else {
                icon(Icon::Info, 14.0, theme.text_faint).into_any_element()
            };
            page = page.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(leading)
                    .child(
                        div()
                            .text_size(px(TEXT_TINY))
                            .text_color(theme.text_faint)
                            .child(message),
                    ),
            );
        }
    }

    let runtime_block = match &app.scan {
        ScanRuntime::Idle => None,
        ScanRuntime::Preparing { targets } => Some(
            panel(theme).px(px(20.)).py(px(18.)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(spinning(
                        "scan-preparing-spinner",
                        Icon::Refresh,
                        18.0,
                        theme.text_muted,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(TEXT_BODY))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text)
                                    .child(s.scan_preparing),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(TEXT_TINY))
                                    .text_color(theme.text_faint)
                                    .child(format!(
                                        "{} · {}",
                                        targets.len(),
                                        targets
                                            .first()
                                            .map(|path| compact_path(path, 60))
                                            .unwrap_or_default()
                                    )),
                            ),
                    ),
            ),
        ),
        ScanRuntime::Running(run) => Some(render_running(app, run, language, theme, s, layout, cx)),
        ScanRuntime::Finished(report) => {
            Some(render_finished(app, report, language, theme, s, layout, cx))
        }
        ScanRuntime::Failed(message) => Some(
            panel(theme)
                .px(px(20.))
                .py(px(16.))
                .border_color(theme.danger)
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(10.))
                        .child(icon(Icon::Alert, 18.0, theme.danger))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(TEXT_SMALL))
                                .text_color(theme.danger)
                                .line_height(px(19.))
                                .child(fmt(s.scan_failed, &[("error", message)])),
                        ),
                ),
        ),
    };
    if let Some(block) = runtime_block {
        page = page.child(block);
    }
    page
}
