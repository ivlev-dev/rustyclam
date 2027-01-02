use crate::app::{EngineState, RustyClamApp, ScanRunning, ScanRuntime, ScanScope, Screen};
use crate::format::{compact_path, file_name, format_bytes, format_duration};
use crate::i18n::{Strings, format as fmt};
use crate::icons::{Icon, icon, spinning};
use crate::picker::PickerPurpose;
use crate::theme::*;
use crate::views::Layout;
use crate::widgets::*;
use gpui::{
    ClickEvent, Context, Div, FontWeight, SharedString, Stateful, div, prelude::*, px, relative,
};
use rustyclam_protocol::types::{Detection, Language, ScanReport, ScanStatus};
use std::path::PathBuf;

struct ScopeCardDef {
    scope: ScanScope,
    id: &'static str,
    title: &'static str,
    description: &'static str,
    icon_name: Icon,
    badge: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
fn scope_card(
    app: &RustyClamApp,
    cx: &mut Context<RustyClamApp>,
    id: &'static str,
    scope: ScanScope,
    selected: bool,
    title: &'static str,
    description: &'static str,
    icon_name: Icon,
    badge: Option<&'static str>,
    theme: &Theme,
    locked: bool,
) -> Stateful<Div> {
    let row_id = SharedString::from(format!("scope-{id}"));
    let hovered = !selected && !locked && app.is_hovered(&row_id);
    let id_hover = row_id.clone();
    div()
        .id(row_id)
        .relative()
        .flex()
        .items_center()
        .gap(px(12.))
        .p(px(14.))
        .rounded(px(14.))
        .border_1()
        .border_color(if selected {
            theme.accent
        } else if hovered {
            theme.border_strong
        } else {
            theme.border
        })
        .bg(if selected {
            theme.accent_soft
        } else {
            theme.surface
        })
        .when(selected, |this| this.shadow_xs())
        .when(!locked, |this| this.cursor_pointer())
        .when(locked, |this| this.opacity(0.7))
        .on_hover(cx.listener(move |app, is_hovered: &bool, _, cx| {
            app.set_hovered(id_hover.clone(), *is_hovered, cx);
        }))
        .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| app.set_scan_scope(scope, cx)))
        .child(icon_badge(
            icon_name,
            38.0,
            19.0,
            10.0,
            if selected {
                theme.accent
            } else {
                theme.text_muted
            },
            if selected {
                theme.surface_raised
            } else {
                theme.sunken
            },
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .flex_1()
                .min_w(px(0.))
                .child({
                    let mut title_row =
                        div().flex().items_center().gap(px(6.)).min_w(px(0.)).child(
                            div()
                                .text_size(px(TEXT_BODY))
                                .font_weight(FontWeight::MEDIUM)
                                .line_height(px(20.))
                                .text_color(theme.text)
                                .child(title),
                        );
                    if let Some(badge) = badge {
                        title_row = title_row.child(pill(
                            badge,
                            if selected {
                                theme.accent
                            } else {
                                theme.text_muted
                            },
                            if selected {
                                theme.surface_raised
                            } else {
                                theme.sunken
                            },
                            false,
                        ));
                    }
                    title_row
                })
                .child(
                    div()
                        .text_size(px(TEXT_TINY))
                        .line_height(px(16.))
                        .text_color(theme.text_muted)
                        .child(description),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(20.))
                .rounded_full()
                .border_1()
                .border_color(if selected {
                    theme.accent
                } else {
                    theme.border_strong
                })
                .bg(if selected {
                    theme.accent
                } else {
                    theme.surface_raised
                })
                .when(selected, |this| {
                    this.child(icon(Icon::Check, 12.0, theme.on_accent))
                }),
        )
}

fn progress_bar(fraction: f32, theme: &Theme) -> Div {
    div()
        .w_full()
        .h(px(8.))
        .rounded_full()
        .bg(theme.track)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(theme.accent)
                .w(relative(fraction.clamp(0.02, 1.0))),
        )
}

fn metrics_strip(items: &[(&'static str, String, gpui::Rgba)], theme: &Theme) -> Div {
    let mut row = div().flex().flex_wrap();
    for (index, (label, value, color)) in items.iter().enumerate() {
        let cell = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .py(px(2.))
            .pr(px(22.))
            .min_w(px(104.))
            .when(index > 0, |this| {
                this.border_l_1().border_color(theme.border).pl(px(22.))
            })
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(TEXT_STAT))
                    .line_height(px(26.))
                    .text_color(*color)
                    .child(value.clone()),
            )
            .child(
                div()
                    .text_size(px(TEXT_TINY))
                    .line_height(px(15.))
                    .text_color(theme.text_faint)
                    .child(*label),
            );
        row = row.child(cell);
    }
    row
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
        .py(px(12.))
        .child(icon_badge(
            Icon::Alert,
            34.0,
            17.0,
            10.0,
            theme.danger,
            theme.danger_soft,
        ))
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
                        .line_height(px(20.))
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
                        .line_height(px(15.))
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
                        .line_height(px(15.))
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
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(section_label(s.scan_detections_title, theme))
                .child(pill(
                    detections.len().to_string(),
                    theme.danger,
                    theme.danger_soft,
                    false,
                )),
        )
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
                .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| {
                    let detections = current_detections(app);
                    app.ask_quarantine_all(detections, cx);
                })),
            )
        });
    let total = detections.len();
    let mut rows = div().flex().flex_col();
    for (index, detection) in detections.iter().enumerate() {
        let row = div()
            .px(px(18.))
            .when(index + 1 < total, |this| {
                this.border_b_1().border_color(theme.border)
            })
            .child(detection_row(app, index, detection, theme, s, compact, cx));
        rows = rows.child(row);
    }
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(header)
        .child(panel(theme).overflow_hidden().child(rows))
}

fn current_detections(app: &RustyClamApp) -> Vec<Detection> {
    match &app.scan {
        ScanRuntime::Running(run) => run.detections.clone(),
        ScanRuntime::Finished(report) => report.detections.clone(),
        _ => Vec::new(),
    }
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
    let cancelling = app.is_cancelling();
    let percent = format!("{}%", (fraction * 100.0).round() as i64);
    let scope_label = match app.scan_scope {
        ScanScope::Quick => s.scope_quick,
        ScanScope::Home => s.scope_home,
        ScanScope::Full => s.scope_full,
        ScanScope::Custom => s.scope_custom,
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
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(section_label(s.scan_progress_title, theme))
                        .child(pill(scope_label, theme.accent, theme.accent_soft, false)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(20.))
                                .line_height(px(24.))
                                .text_color(theme.accent)
                                .child(percent),
                        )
                        .child(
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
                                ControlSize::Small,
                                !cancelling,
                            )
                            .on_click(
                                cx.listener(|app, _: &ClickEvent, _, cx| app.cancel_scan(cx)),
                            ),
                        ),
                ),
        )
        .child(progress_bar(fraction, theme))
        .child(
            div()
                .text_size(px(TEXT_SMALL))
                .line_height(px(18.))
                .text_color(theme.text_muted)
                .child(fmt(
                    s.scan_progress_counts,
                    &[
                        ("done", &run.done.to_string()),
                        ("total", &run.total.to_string()),
                    ],
                )),
        )
        .child(metrics_strip(
            &[
                (s.scan_stat_files, run.done.to_string(), theme.text),
                (
                    s.scan_stat_threats,
                    run.detections.len().to_string(),
                    if run.detections.is_empty() {
                        theme.text
                    } else {
                        theme.danger
                    },
                ),
                (
                    s.scan_stat_errors,
                    run.errors.to_string(),
                    if run.errors > 0 {
                        theme.warning
                    } else {
                        theme.text
                    },
                ),
                (
                    s.scan_stat_elapsed,
                    format_duration(run.started_at.elapsed().as_millis() as u64, language),
                    theme.text,
                ),
            ],
            theme,
        ));
    if !run.current.as_os_str().is_empty() {
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .px(px(12.))
                .py(px(9.))
                .rounded(px(10.))
                .bg(theme.sunken)
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .text_size(px(TEXT_TINY))
                        .line_height(px(15.))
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
                        .line_height(px(16.))
                        .text_color(theme.text_muted)
                        .child(compact_path(&run.current, if compact { 48 } else { 96 })),
                ),
        );
    }
    if cancelling {
        body = body.child(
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
                        .line_height(px(16.))
                        .text_color(theme.warning)
                        .child(s.scan_stopping_hint),
                ),
        );
    }
    let mut page = div().flex().flex_col().gap(px(18.)).child(
        panel(theme)
            .overflow_hidden()
            .px(px(20.))
            .py(px(18.))
            .child(body),
    );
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
    let (text, color, soft, icon_name) = match report.status {
        ScanStatus::Clean => (
            s.scan_done_clean.to_string(),
            theme.accent,
            theme.accent_soft,
            Icon::Check,
        ),
        ScanStatus::ThreatsFound => (
            fmt(
                s.scan_done_threats,
                &[("n", &report.detections.len().to_string())],
            ),
            theme.danger,
            theme.danger_soft,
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
            theme.warning_soft,
            Icon::Alert,
        ),
        ScanStatus::Cancelled => (
            fmt(
                s.scan_done_cancelled,
                &[("n", &report.files_scanned.to_string())],
            ),
            theme.warning,
            theme.warning_soft,
            Icon::Info,
        ),
        ScanStatus::Failed => (
            s.overview_status_failed.to_string(),
            theme.danger,
            theme.danger_soft,
            Icon::Alert,
        ),
    };
    let mut body = div().flex().flex_col().gap(px(12.)).child(metrics_strip(
        &[
            (
                s.scan_stat_files,
                report.files_scanned.to_string(),
                theme.text,
            ),
            (
                s.scan_stat_threats,
                report.detections.len().to_string(),
                if report.detections.is_empty() {
                    theme.text
                } else {
                    theme.danger
                },
            ),
            (
                s.scan_stat_errors,
                report.errors.to_string(),
                if report.errors > 0 {
                    theme.warning
                } else {
                    theme.text
                },
            ),
            (
                s.scan_stat_elapsed,
                format_duration(report.duration_ms, language),
                theme.text,
            ),
        ],
        theme,
    ));
    if report.files_scanned > 0 {
        body = body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(TEXT_TINY))
                .line_height(px(15.))
                .text_color(theme.text_faint)
                .child(format_bytes(report.bytes_scanned, language)),
        );
    }
    let header = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(20.))
        .py(px(14.))
        .bg(soft)
        .border_b_1()
        .border_color(theme.border)
        .child(icon_badge(
            icon_name,
            34.0,
            18.0,
            10.0,
            color,
            theme.surface_raised,
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(px(TEXT_SECTION))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(px(20.))
                .text_color(theme.text)
                .child(text),
        );
    let mut page = div().flex().flex_col().gap(px(18.)).child(
        panel(theme)
            .overflow_hidden()
            .child(header)
            .child(div().px(px(20.)).py(px(16.)).child(body)),
    );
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

fn targets_block(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let compact = layout.is_compact();
    match app.scan_scope {
        ScanScope::Quick => {
            let paths = app.quick_scan_paths();
            let columns = if compact { 1 } else { 2 };
            let mut list = div().flex().flex_col().gap(px(8.));
            for chunk in paths.chunks(columns) {
                let mut row = div().flex().flex_row().gap(px(16.));
                for path in chunk {
                    row = row.child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(icon(Icon::Folder, 14.0, theme.accent))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .font_family(FONT_MONO)
                                    .text_size(px(TEXT_TINY))
                                    .line_height(px(16.))
                                    .text_color(theme.text_muted)
                                    .child(compact_path(path, if compact { 42 } else { 56 })),
                            ),
                    );
                }
                list = list.child(row);
            }
            panel(theme)
                .overflow_hidden()
                .child(
                    div().px(px(16.)).pt(px(12.)).pb(px(8.)).child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .line_height(px(18.))
                            .text_color(theme.text)
                            .child(s.targets_title),
                    ),
                )
                .child(div().px(px(16.)).pb(px(12.)).child(list))
        }
        ScanScope::Home | ScanScope::Full => {
            let path = if app.scan_scope == ScanScope::Home {
                app.home_scan_path()
            } else {
                PathBuf::from("/")
            };
            let note = s.targets_home_note;
            panel(theme)
                .overflow_hidden()
                .child(
                    div().px(px(16.)).pt(px(12.)).pb(px(8.)).child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .line_height(px(18.))
                            .text_color(theme.text)
                            .child(s.targets_title),
                    ),
                )
                .child(
                    div()
                        .px(px(16.))
                        .pb(px(14.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(icon(
                                    if app.scan_scope == ScanScope::Home {
                                        Icon::Home
                                    } else {
                                        Icon::Monitor
                                    },
                                    15.0,
                                    theme.accent,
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
                                        .line_height(px(18.))
                                        .text_color(theme.text)
                                        .child(compact_path(&path, if compact { 42 } else { 82 })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(icon(Icon::Info, 14.0, theme.text_muted))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .text_size(px(TEXT_TINY))
                                        .line_height(px(16.))
                                        .text_color(theme.text_muted)
                                        .child(note),
                                ),
                        ),
                )
        }
        ScanScope::Custom => {
            let header = div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .flex_wrap()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(8.))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .line_height(px(18.))
                        .text_color(theme.text)
                        .child(s.targets_title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            button(
                                app,
                                cx,
                                "scan-add-folder",
                                s.add_folder,
                                Some(Icon::FolderPlus),
                                theme,
                                ButtonKind::Secondary,
                                ControlSize::Small,
                                true,
                            )
                            .on_click(cx.listener(
                                |app, _: &ClickEvent, _, cx| {
                                    app.open_picker(PickerPurpose::ScanFolder, cx)
                                },
                            )),
                        )
                        .child(
                            button(
                                app,
                                cx,
                                "scan-add-file",
                                s.add_file,
                                Some(Icon::File),
                                theme,
                                ButtonKind::Secondary,
                                ControlSize::Small,
                                true,
                            )
                            .on_click(cx.listener(
                                |app, _: &ClickEvent, _, cx| {
                                    app.open_picker(PickerPurpose::ScanFile, cx)
                                },
                            )),
                        ),
                );
            let mut body = div().flex().flex_col();
            if app.custom_paths.is_empty() {
                body = body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .px(px(16.))
                        .pb(px(14.))
                        .pt(px(2.))
                        .child(icon(Icon::FolderPlus, 15.0, theme.text_faint))
                        .child(
                            div()
                                .text_size(px(TEXT_SMALL))
                                .line_height(px(18.))
                                .text_color(theme.text_faint)
                                .child(s.targets_empty),
                        ),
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
                        .min_h(px(38.))
                        .pl(px(16.))
                        .pr(px(8.))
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
                                .line_height(px(18.))
                                .text_color(theme.text)
                                .child(compact_path(&path, if compact { 42 } else { 82 })),
                        )
                        .child(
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
                        );
                    body = body.child(row);
                }
            }
            panel(theme).overflow_hidden().child(header).child(body)
        }
    }
}

fn engine_notice(
    app: &RustyClamApp,
    cx: &mut Context<RustyClamApp>,
    theme: &Theme,
    s: &Strings,
) -> Option<Div> {
    if app.is_updating() {
        return Some(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(12.))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .child(spinning(
                    "scan-update-spinner",
                    Icon::Refresh,
                    15.0,
                    theme.accent,
                ))
                .child(
                    div()
                        .text_size(px(TEXT_SMALL))
                        .line_height(px(18.))
                        .text_color(theme.text_muted)
                        .child(s.updating_button),
                ),
        );
    }
    match &app.engine {
        EngineState::Ready(_) => None,
        EngineState::Loading { .. } => Some(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(12.))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .child(spinning(
                    "scan-engine-spinner",
                    Icon::Refresh,
                    15.0,
                    theme.text_muted,
                ))
                .child(
                    div()
                        .text_size(px(TEXT_SMALL))
                        .line_height(px(18.))
                        .text_color(theme.text_muted)
                        .child(app.loading_text(s)),
                ),
        ),
        EngineState::Unavailable(_) => Some(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(12.))
                .bg(theme.danger_soft)
                .border_1()
                .border_color(theme.danger)
                .child(icon(Icon::Alert, 16.0, theme.danger))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(px(TEXT_SMALL))
                        .line_height(px(18.))
                        .text_color(theme.text)
                        .child(s.overview_subtitle_engine_error),
                )
                .child(
                    button(
                        app,
                        cx,
                        "scan-engine-settings",
                        s.nav_settings,
                        Some(Icon::Settings),
                        theme,
                        ButtonKind::Secondary,
                        ControlSize::Small,
                        true,
                    )
                    .on_click(cx.listener(|app, _: &ClickEvent, _, cx| {
                        app.set_screen(Screen::Settings, cx)
                    })),
                ),
        ),
    }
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

    let mut page = div().flex().flex_col().gap(px(20.)).child(screen_header(
        s.scan_title,
        s.scan_subtitle,
        theme,
    ));

    if !scanning {
        let helper_badge = app.system.helper_active.then_some(s.scope_helper_badge);
        let scopes = [
            ScopeCardDef {
                scope: ScanScope::Quick,
                id: "scan-scope-quick",
                title: s.scope_quick,
                description: s.scope_quick_desc,
                icon_name: Icon::Scan,
                badge: None,
            },
            ScopeCardDef {
                scope: ScanScope::Home,
                id: "scan-scope-home",
                title: s.scope_home,
                description: s.scope_home_desc,
                icon_name: Icon::Home,
                badge: helper_badge,
            },
            ScopeCardDef {
                scope: ScanScope::Full,
                id: "scan-scope-full",
                title: s.scope_full,
                description: s.scope_full_desc,
                icon_name: Icon::Monitor,
                badge: helper_badge,
            },
            ScopeCardDef {
                scope: ScanScope::Custom,
                id: "scan-scope-custom",
                title: s.scope_custom,
                description: s.scope_custom_desc,
                icon_name: Icon::Folder,
                badge: None,
            },
        ];
        let mut scope_block = div().flex().flex_col().gap(px(10.));
        if compact {
            for def in scopes {
                scope_block = scope_block.child(scope_card(
                    app,
                    cx,
                    def.id,
                    def.scope,
                    app.scan_scope == def.scope,
                    def.title,
                    def.description,
                    def.icon_name,
                    def.badge,
                    theme,
                    locked,
                ));
            }
        } else {
            for pair in scopes.chunks(2) {
                let mut row = div().flex().gap(px(10.));
                for def in pair {
                    row = row.child(div().flex_1().min_w(px(0.)).child(scope_card(
                        app,
                        cx,
                        def.id,
                        def.scope,
                        app.scan_scope == def.scope,
                        def.title,
                        def.description,
                        def.icon_name,
                        def.badge,
                        theme,
                        locked,
                    )));
                }
                scope_block = scope_block.child(row);
            }
        }
        page = page.child(scope_block);

        page = page.child(targets_block(app, theme, s, layout, cx));

        let can_start = app.engine_ready()
            && match app.scan_scope {
                ScanScope::Quick | ScanScope::Home | ScanScope::Full => true,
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
        let mut actions = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .flex_wrap()
            .child(start);
        if app.scan_scope == ScanScope::Quick {
            actions = actions.child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .text_size(px(TEXT_TINY))
                    .line_height(px(16.))
                    .text_color(theme.text_faint)
                    .child(s.quick_scan_hint),
            );
        }
        page = page.child(actions);
        if matches!(app.scan_scope, ScanScope::Home | ScanScope::Full) {
            let helper_active = app.system.helper_active;
            page = page.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(
                        if helper_active {
                            Icon::ShieldCheck
                        } else {
                            Icon::Alert
                        },
                        15.0,
                        if helper_active {
                            theme.accent
                        } else {
                            theme.warning
                        },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(TEXT_TINY))
                            .line_height(px(16.))
                            .text_color(if helper_active {
                                theme.text_muted
                            } else {
                                theme.warning
                            })
                            .child(if helper_active {
                                s.privileged_scan_hint
                            } else {
                                s.privileged_scan_unavailable_hint
                            }),
                    ),
            );
        }

        if let Some(notice) = engine_notice(app, cx, theme, s) {
            page = page.child(notice);
        }
    }

    let runtime_block = match &app.scan {
        ScanRuntime::Idle => None,
        ScanRuntime::Preparing { targets } => Some(
            panel(theme)
                .overflow_hidden()
                .px(px(20.))
                .py(px(18.))
                .child(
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
                                .min_w(px(0.))
                                .child(
                                    div()
                                        .text_size(px(TEXT_BODY))
                                        .font_weight(FontWeight::MEDIUM)
                                        .line_height(px(20.))
                                        .text_color(theme.text)
                                        .child(s.scan_preparing),
                                )
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .font_family(FONT_MONO)
                                        .text_size(px(TEXT_TINY))
                                        .line_height(px(15.))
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
            div()
                .flex()
                .items_start()
                .gap(px(10.))
                .px(px(16.))
                .py(px(12.))
                .rounded(px(12.))
                .bg(theme.danger_soft)
                .border_1()
                .border_color(theme.danger)
                .child(icon(Icon::Alert, 18.0, theme.danger))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(px(TEXT_SMALL))
                        .text_color(theme.text)
                        .line_height(px(19.))
                        .child(fmt(s.scan_failed, &[("error", message)])),
                ),
        ),
    };
    if let Some(block) = runtime_block {
        page = page.child(block);
    }
    page
}
