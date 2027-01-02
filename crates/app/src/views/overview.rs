use crate::app::{EngineState, RustyClamApp, ScanRuntime, Screen, UpdateState, database_is_stale};
use crate::format::format_count;
use crate::gauge::{RingSpec, ring_gauge};
use crate::i18n::{Strings, format as fmt};
use crate::icons::{Icon, icon, spinning};
use crate::theme::*;
use crate::views::{Layout, event_presentation, event_time};
use crate::widgets::*;
use gpui::{ClickEvent, Context, Div, FontWeight, Rgba, div, prelude::*, px};
use rustyclam_protocol::types::{ScanStatus, UpdateStage};

struct Verdict {
    title: &'static str,
    subtitle: String,
    icon: Icon,
    color: Rgba,
    center: String,
}

struct LedgerEntry {
    label: &'static str,
    value: String,
    color: Rgba,
}

fn update_progress_text(app: &RustyClamApp, s: &Strings) -> String {
    match &app.update {
        UpdateState::Running(running) => match running.stage {
            UpdateStage::Checking => s.update_stage_checking.to_string(),
            UpdateStage::Downloading => {
                fmt(s.update_stage_downloading, &[("name", &running.message)])
            }
            UpdateStage::Loading => s.update_stage_loading.to_string(),
            UpdateStage::Done => s.update_stage_done.to_string(),
        },
        UpdateState::Idle => String::new(),
    }
}

fn verdict(app: &RustyClamApp, s: &Strings, theme: &Theme) -> Verdict {
    if app.is_cancelling() {
        return Verdict {
            title: s.stopping_scan,
            subtitle: s.scan_stopping_hint.to_string(),
            icon: Icon::Refresh,
            color: theme.warning,
            center: String::from("…"),
        };
    }
    if app.is_scanning() {
        let (subtitle, center) = match &app.scan {
            ScanRuntime::Running(run) => {
                let percent = if run.total > 0 {
                    format!(
                        "{}%",
                        (run.done as f32 / run.total as f32 * 100.0).round() as i64
                    )
                } else {
                    String::from("0%")
                };
                (
                    fmt(
                        s.scan_progress_counts,
                        &[
                            ("done", &run.done.to_string()),
                            ("total", &run.total.to_string()),
                        ],
                    ),
                    percent,
                )
            }
            _ => (s.scan_preparing.to_string(), String::from("…")),
        };
        return Verdict {
            title: s.overview_status_scanning,
            subtitle,
            icon: Icon::Scan,
            color: theme.accent,
            center,
        };
    }
    if app.is_updating() {
        return Verdict {
            title: s.overview_status_updating,
            subtitle: update_progress_text(app, s),
            icon: Icon::Refresh,
            color: theme.accent,
            center: String::from("…"),
        };
    }
    match &app.engine {
        EngineState::Loading { percent } => Verdict {
            title: s.overview_status_loading,
            subtitle: app.loading_text(s),
            icon: Icon::Refresh,
            color: theme.text_faint,
            center: match percent {
                Some(value) => format!("{value}%"),
                None => String::from("…"),
            },
        },
        EngineState::Unavailable(_) => Verdict {
            title: s.overview_status_engine_error,
            subtitle: s.overview_subtitle_engine_error.to_string(),
            icon: Icon::Alert,
            color: theme.danger,
            center: s.ring_not_ready.to_string(),
        },
        EngineState::Ready(_) => match app.last_report() {
            None => Verdict {
                title: s.overview_status_never,
                subtitle: s.overview_subtitle_never.to_string(),
                icon: Icon::ShieldCheck,
                color: theme.text_faint,
                center: s.ring_ready.to_string(),
            },
            Some(report) => match report.status {
                ScanStatus::Clean => Verdict {
                    title: s.overview_status_protected,
                    subtitle: s.overview_subtitle_clean.to_string(),
                    icon: Icon::ShieldCheck,
                    color: theme.accent,
                    center: s.ring_clean.to_string(),
                },
                ScanStatus::ThreatsFound => Verdict {
                    title: s.overview_status_threats,
                    subtitle: fmt(
                        s.overview_subtitle_threats,
                        &[("n", &report.detections.len().to_string())],
                    ),
                    icon: Icon::Alert,
                    color: theme.danger,
                    center: fmt(
                        s.ring_threats,
                        &[("n", &report.detections.len().to_string())],
                    ),
                },
                ScanStatus::CompletedWithErrors => Verdict {
                    title: s.overview_status_completed_with_errors,
                    subtitle: fmt(
                        s.scan_done_completed_with_errors,
                        &[
                            ("files", &report.files_scanned.to_string()),
                            ("errors", &report.errors.to_string()),
                        ],
                    ),
                    icon: Icon::Alert,
                    color: theme.warning,
                    center: s.ring_completed_with_errors.to_string(),
                },
                ScanStatus::Cancelled => Verdict {
                    title: s.overview_status_cancelled,
                    subtitle: fmt(
                        s.scan_done_cancelled,
                        &[("n", &report.files_scanned.to_string())],
                    ),
                    icon: Icon::Info,
                    color: theme.warning,
                    center: s.ring_cancelled.to_string(),
                },
                ScanStatus::Failed => Verdict {
                    title: s.overview_status_failed,
                    subtitle: s.overview_subtitle_failed.to_string(),
                    icon: Icon::Alert,
                    color: theme.danger,
                    center: s.ring_not_ready.to_string(),
                },
            },
        },
    }
}

fn ledger_entries(app: &RustyClamApp, s: &Strings, theme: &Theme) -> Vec<LedgerEntry> {
    let (engine_color, engine_value) = match &app.engine {
        EngineState::Loading { .. } => (theme.text_faint, app.loading_text(s)),
        EngineState::Ready(info) => (
            theme.accent,
            fmt(
                s.signatures_count,
                &[("n", &format_count(info.signatures, app.settings.language))],
            ),
        ),
        EngineState::Unavailable(_) => (theme.danger, s.database_missing.to_string()),
    };

    let (last_color, last_value) = if app.is_scanning() {
        (theme.accent, s.ring_scanning.to_string())
    } else {
        match app.last_report() {
            None => (theme.text_faint, s.ring_never.to_string()),
            Some(report) => match report.status {
                ScanStatus::Clean => (theme.accent, s.ring_clean.to_string()),
                ScanStatus::ThreatsFound => (
                    theme.danger,
                    fmt(
                        s.ring_threats,
                        &[("n", &report.detections.len().to_string())],
                    ),
                ),
                ScanStatus::CompletedWithErrors => {
                    (theme.warning, s.ring_completed_with_errors.to_string())
                }
                ScanStatus::Cancelled => (theme.warning, s.ring_cancelled.to_string()),
                ScanStatus::Failed => (theme.danger, s.event_failed.to_string()),
            },
        }
    };

    let quarantine_count = app.quarantine_entries.len();
    let (quarantine_color, quarantine_value) = if quarantine_count > 0 {
        (theme.warning, quarantine_count.to_string())
    } else {
        (theme.text_faint, String::from("0"))
    };

    let (realtime_color, realtime_value) = if app.settings.realtime_protection {
        (theme.accent, s.status_enabled.to_string())
    } else {
        (theme.text_faint, s.status_disabled.to_string())
    };

    let (helper_color, helper_value) = if app.system.helper_active {
        (theme.accent, String::from("fanotify"))
    } else {
        (theme.text_faint, String::from("inotify"))
    };

    vec![
        LedgerEntry {
            label: s.ring_engine,
            value: engine_value,
            color: engine_color,
        },
        LedgerEntry {
            label: s.ring_last_scan,
            value: last_value,
            color: last_color,
        },
        LedgerEntry {
            label: s.ring_quarantine,
            value: quarantine_value,
            color: quarantine_color,
        },
        LedgerEntry {
            label: s.section_realtime,
            value: realtime_value,
            color: realtime_color,
        },
        LedgerEntry {
            label: s.ledger_helper,
            value: helper_value,
            color: helper_color,
        },
    ]
}

fn render_ledger(entries: Vec<LedgerEntry>, theme: &Theme, layout: Layout) -> Div {
    let columns = if layout.is_wide() {
        5
    } else if layout.is_compact() {
        2
    } else {
        3
    };
    let mut rows = div().flex().flex_col().w_full();
    for (row_index, chunk) in entries.chunks(columns).enumerate() {
        let mut row = div()
            .flex()
            .flex_row()
            .w_full()
            .when(row_index > 0, |this| {
                this.border_t_1().border_color(theme.border)
            });
        for (col_index, entry) in chunk.iter().enumerate() {
            let cell = div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .px(px(16.))
                .py(px(12.))
                .when(col_index > 0, |this| {
                    this.border_l_1().border_color(theme.border)
                })
                .child(
                    div()
                        .text_size(px(TEXT_TINY))
                        .line_height(px(15.))
                        .text_color(theme.text_muted)
                        .child(entry.label),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .min_w(px(0.))
                        .child(dot(entry.color, 7.))
                        .child(
                            div()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(TEXT_SMALL))
                                .font_weight(FontWeight::MEDIUM)
                                .line_height(px(18.))
                                .text_color(theme.text)
                                .child(entry.value.clone()),
                        ),
                );
            row = row.child(cell);
        }
        rows = rows.child(row);
    }
    div()
        .w_full()
        .bg(theme.sunken)
        .border_t_1()
        .border_color(theme.border)
        .child(rows)
}

fn render_journal(
    app: &RustyClamApp,
    s: &Strings,
    theme: &Theme,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let compact = layout.is_compact();
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(20.))
        .py(px(10.))
        .border_b_1()
        .border_color(theme.border)
        .child(section_label(s.events_title, theme))
        .child(
            button(
                app,
                cx,
                "overview-history-link",
                s.events_history_link,
                Some(Icon::History),
                theme,
                ButtonKind::Ghost,
                ControlSize::Small,
                true,
            )
            .on_click(
                cx.listener(|app, _: &ClickEvent, _, cx| app.set_screen(Screen::History, cx)),
            ),
        );

    let body = if app.events.is_empty() {
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(20.))
            .py(px(22.))
            .child(icon_badge(
                Icon::History,
                36.0,
                17.0,
                10.0,
                theme.accent,
                theme.accent_soft,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(px(TEXT_SMALL))
                    .text_color(theme.text_muted)
                    .line_height(px(19.))
                    .child(s.events_empty),
            )
    } else {
        let visible: Vec<_> = app
            .events
            .iter()
            .take(if compact { 5 } else { 7 })
            .cloned()
            .collect();
        let total = visible.len();
        let mut rows = div().flex().flex_col();
        for (index, item) in visible.iter().enumerate() {
            let (category, text, fg, bg) = event_presentation(item, s, theme);
            let mut row = div()
                .flex()
                .items_center()
                .gap(px(12.))
                .min_h(px(44.))
                .px(px(20.))
                .py(px(8.))
                .when(index + 1 < total, |this| {
                    this.border_b_1().border_color(theme.border)
                });
            if !compact {
                row = row.child(
                    div()
                        .w(px(96.))
                        .flex_none()
                        .whitespace_nowrap()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .line_height(px(15.))
                        .text_color(theme.text_faint)
                        .child(event_time(item)),
                );
            }
            row = row
                .child(div().flex_none().child(pill(category, fg, bg, false)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(TEXT_SMALL))
                        .line_height(px(18.))
                        .text_color(theme.text)
                        .child(text),
                );
            rows = rows.child(row);
        }
        rows
    };

    panel(theme).overflow_hidden().child(header).child(body)
}

pub fn render_overview(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let wide = layout.is_wide();
    let compact = layout.is_compact();
    let scan_state = verdict(app, s, theme);
    let centered = !wide;

    let side = if wide {
        252.0
    } else if compact {
        176.0
    } else {
        204.0
    };

    let loading_percent = match &app.engine {
        EngineState::Loading { percent } => *percent,
        _ => None,
    };
    let engine_ring = match &app.engine {
        EngineState::Ready(_) => RingSpec {
            progress: 1.0,
            color: theme.accent,
            track: theme.track,
            width: 8.0,
        },
        EngineState::Loading { .. } => RingSpec {
            progress: loading_percent
                .map(|value| (value as f32 / 100.0).clamp(0.02, 1.0))
                .unwrap_or(0.02),
            color: theme.accent,
            track: theme.track,
            width: 8.0,
        },
        EngineState::Unavailable(_) => RingSpec {
            progress: 1.0,
            color: theme.danger,
            track: theme.track,
            width: 8.0,
        },
    };

    let last_ring = if app.is_scanning() {
        let progress = app.scan_progress().unwrap_or(0.06).max(0.06);
        RingSpec {
            progress,
            color: theme.accent,
            track: theme.track,
            width: 7.0,
        }
    } else {
        match app.last_report() {
            None => RingSpec {
                progress: 0.0,
                color: theme.track,
                track: theme.track,
                width: 7.0,
            },
            Some(report) => RingSpec {
                progress: 1.0,
                color: match report.status {
                    ScanStatus::Clean => theme.accent,
                    ScanStatus::ThreatsFound | ScanStatus::Failed => theme.danger,
                    ScanStatus::CompletedWithErrors | ScanStatus::Cancelled => theme.warning,
                },
                track: theme.track,
                width: 7.0,
            },
        }
    };

    let quarantine_ring = RingSpec {
        progress: if app.quarantine_entries.is_empty() {
            0.0
        } else {
            1.0
        },
        color: theme.warning,
        track: theme.track,
        width: 6.0,
    };

    let center_icon = if app.is_scanning()
        || app.is_updating()
        || matches!(app.engine, EngineState::Loading { .. })
    {
        spinning(
            "overview-spinner",
            Icon::Refresh,
            if compact { 26.0 } else { 32.0 },
            scan_state.color,
        )
    } else {
        icon(
            scan_state.icon,
            if compact { 26.0 } else { 32.0 },
            scan_state.color,
        )
        .into_any_element()
    };
    let plate = side * 0.44;
    let center = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(3.))
        .size(px(plate))
        .rounded_full()
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.border)
        .child(center_icon)
        .child(
            div()
                .max_w(px(plate - 8.))
                .whitespace_nowrap()
                .text_center()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(if compact {
                    11.5
                } else if wide {
                    14.
                } else {
                    13.
                }))
                .line_height(px(17.))
                .text_color(theme.text_muted)
                .child(scan_state.center.clone()),
        );

    let gauge = ring_gauge(side, [engine_ring, last_ring, quarantine_ring], center);

    let mut actions = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .pt(px(4.))
        .flex_wrap()
        .when(centered, |this| this.justify_center());
    if app.is_scanning() {
        let cancelling = app.is_cancelling();
        actions = actions.child(
            button(
                app,
                cx,
                "overview-scan",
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
    } else if app.is_updating() {
        actions = actions.child(button(
            app,
            cx,
            "overview-scan",
            s.updating_button,
            Some(Icon::Refresh),
            theme,
            ButtonKind::Primary,
            ControlSize::Normal,
            false,
        ));
    } else if app.engine_ready() {
        actions = actions.child(
            button(
                app,
                cx,
                "overview-scan",
                s.scan_now,
                Some(Icon::Scan),
                theme,
                ButtonKind::Primary,
                ControlSize::Normal,
                true,
            )
            .on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.start_quick_scan(cx))),
        );
    } else {
        actions = actions.child(button(
            app,
            cx,
            "overview-scan",
            s.scan_now,
            Some(Icon::Scan),
            theme,
            ButtonKind::Primary,
            ControlSize::Normal,
            false,
        ));
    }

    if !app.is_scanning() && !app.is_updating() {
        if matches!(app.engine, EngineState::Unavailable(_)) {
            actions = actions.child(
                button(
                    app,
                    cx,
                    "overview-secondary",
                    s.overview_action_settings,
                    Some(Icon::Settings),
                    theme,
                    ButtonKind::Secondary,
                    ControlSize::Normal,
                    true,
                )
                .on_click(
                    cx.listener(|app, _: &ClickEvent, _, cx| app.set_screen(Screen::Settings, cx)),
                ),
            );
        } else if app.engine_ready() {
            let threats = app
                .last_report()
                .is_some_and(|report| report.status == ScanStatus::ThreatsFound);
            let (label, icon_name, screen) = if threats && !app.quarantine_entries.is_empty() {
                (
                    s.overview_action_quarantine,
                    Icon::Quarantine,
                    Screen::Quarantine,
                )
            } else {
                (s.overview_action_scope, Icon::Folder, Screen::Scan)
            };
            actions = actions.child(
                button(
                    app,
                    cx,
                    "overview-secondary",
                    label,
                    Some(icon_name),
                    theme,
                    ButtonKind::Secondary,
                    ControlSize::Normal,
                    true,
                )
                .on_click(
                    cx.listener(move |app, _: &ClickEvent, _, cx| app.set_screen(screen, cx)),
                ),
            );
        }
    }

    let mut text_column = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .min_w(px(0.))
        .when(wide, |this| this.flex_1().items_start())
        .when(centered, |this| this.items_center())
        .child(
            div()
                .text_size(px(if compact { 24. } else { TEXT_DISPLAY }))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(px(if compact { 30. } else { 38. }))
                .text_color(theme.text)
                .when(centered, |this| this.text_center())
                .child(scan_state.title),
        )
        .child(
            div()
                .max_w(px(540.))
                .text_size(px(TEXT_BODY))
                .text_color(theme.text_muted)
                .line_height(px(21.))
                .when(centered, |this| this.text_center())
                .child(scan_state.subtitle.clone()),
        )
        .child(actions)
        .child(
            div()
                .max_w(px(540.))
                .text_size(px(TEXT_TINY))
                .text_color(theme.text_faint)
                .line_height(px(16.))
                .when(centered, |this| this.text_center())
                .child(s.quick_scan_hint),
        );
    if matches!(app.engine, EngineState::Loading { .. }) {
        text_column = text_column.child(
            div()
                .max_w(px(540.))
                .text_size(px(TEXT_TINY))
                .text_color(theme.text_faint)
                .line_height(px(16.))
                .when(centered, |this| this.text_center())
                .child(s.engine_first_load_hint),
        );
    }

    let hero_top = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(if compact {
            16.
        } else if wide {
            44.
        } else {
            24.
        }))
        .px(px(if compact { 20. } else { 28. }))
        .py(px(if compact { 22. } else { 28. }))
        .when(wide, |this| this.flex_row())
        .child(gauge)
        .child(text_column);

    let hero = panel(theme)
        .overflow_hidden()
        .child(hero_top)
        .child(render_ledger(ledger_entries(app, s, theme), theme, layout));

    let mut page = div().flex().flex_col().gap(px(20.)).child(
        div()
            .text_size(px(TEXT_TITLE))
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(px(30.))
            .text_color(theme.text)
            .child(s.overview_title),
    );

    if app.engine_ready() && database_is_stale(&app.system) {
        let updating = app.is_updating();
        page = page.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(12.))
                .bg(theme.warning_soft)
                .border_1()
                .border_color(theme.warning)
                .child(icon(Icon::Alert, 16.0, theme.warning))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(px(TEXT_SMALL))
                        .line_height(px(18.))
                        .text_color(theme.text)
                        .child(s.database_stale_warning),
                )
                .child(
                    button(
                        app,
                        cx,
                        "overview-update-bases",
                        if updating {
                            s.updating_button
                        } else {
                            s.update_button
                        },
                        Some(Icon::Refresh),
                        theme,
                        ButtonKind::Secondary,
                        ControlSize::Small,
                        !updating,
                    )
                    .when(!updating, |this| {
                        this.on_click(
                            cx.listener(|app, _: &ClickEvent, _, cx| app.start_update(cx)),
                        )
                    }),
                ),
        );
    }

    page.child(hero)
        .child(render_journal(app, s, theme, layout, cx))
}
