use crate::app::{EngineState, RustyClamApp, ScanRuntime, UpdateState, database_is_stale};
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

fn legend_row(label: &'static str, value: String, color: Rgba, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(dot(color, 7.))
        .child(
            div()
                .w(px(150.))
                .text_size(px(TEXT_SMALL))
                .text_color(theme.text_muted)
                .child(label),
        )
        .child(
            div()
                .text_size(px(TEXT_SMALL))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text)
                .child(value),
        )
}

fn render_legend(app: &RustyClamApp, s: &Strings, theme: &Theme) -> Div {
    let (engine_color, engine_value) = match &app.engine {
        EngineState::Loading { .. } => (theme.text_faint, app.loading_text(s)),
        EngineState::Ready(info) => (
            theme.accent,
            fmt(
                s.signatures_count,
                &[("n", &format_count(info.signatures, app.settings.language))],
            ),
        ),
        EngineState::Unavailable(_) => (theme.danger, s.ring_not_ready.to_string()),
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

    let realtime_on = app.settings.realtime_protection;
    let (realtime_color, realtime_value) = if realtime_on {
        (theme.accent, s.status_enabled.to_string())
    } else {
        (theme.text_faint, s.status_disabled.to_string())
    };

    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .pt(px(6.))
        .child(legend_row(s.ring_engine, engine_value, engine_color, theme))
        .child(legend_row(s.ring_last_scan, last_value, last_color, theme))
        .child(legend_row(
            s.ring_quarantine,
            quarantine_value,
            quarantine_color,
            theme,
        ))
        .child(legend_row(
            s.section_realtime,
            realtime_value,
            realtime_color,
            theme,
        ))
}

fn render_journal(app: &RustyClamApp, s: &Strings, theme: &Theme, layout: Layout) -> Div {
    let compact = layout.is_compact();
    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(section_label(s.events_title, theme));
    if app.events.is_empty() {
        section = section.child(
            panel(theme).px(px(20.)).py(px(24.)).child(
                div()
                    .max_w(px(520.))
                    .text_size(px(TEXT_SMALL))
                    .text_color(theme.text_muted)
                    .line_height(px(19.))
                    .child(s.events_empty),
            ),
        );
        return section;
    }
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
            .min_h(px(42.))
            .py(px(6.))
            .when(index + 1 < total, |this| {
                this.border_b_1().border_color(theme.border)
            });
        if !compact {
            row = row.child(
                div()
                    .w(px(86.))
                    .flex_none()
                    .font_family(FONT_MONO)
                    .text_size(px(TEXT_TINY))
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
                    .text_color(theme.text)
                    .child(text),
            );
        rows = rows.child(row);
    }
    section.child(panel(theme).px(px(20.)).py(px(2.)).child(rows))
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

    let side = if wide {
        250.0
    } else if compact {
        178.0
    } else {
        214.0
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
            width: 7.0,
        },
        EngineState::Loading { .. } => RingSpec {
            progress: loading_percent
                .map(|value| (value as f32 / 100.0).clamp(0.02, 1.0))
                .unwrap_or(0.02),
            color: theme.accent,
            track: theme.track,
            width: 7.0,
        },
        EngineState::Unavailable(_) => RingSpec {
            progress: 1.0,
            color: theme.danger,
            track: theme.track,
            width: 7.0,
        },
    };

    let last_ring = if app.is_scanning() {
        let progress = app.scan_progress().unwrap_or(0.06).max(0.06);
        RingSpec {
            progress,
            color: theme.accent,
            track: theme.track,
            width: 6.0,
        }
    } else {
        match app.last_report() {
            None => RingSpec {
                progress: 0.0,
                color: theme.track,
                track: theme.track,
                width: 6.0,
            },
            Some(report) => RingSpec {
                progress: 1.0,
                color: match report.status {
                    ScanStatus::Clean => theme.accent,
                    ScanStatus::ThreatsFound | ScanStatus::Failed => theme.danger,
                    ScanStatus::CompletedWithErrors | ScanStatus::Cancelled => theme.warning,
                },
                track: theme.track,
                width: 6.0,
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
        width: 5.0,
    };

    let center_icon = if app.is_scanning()
        || app.is_updating()
        || matches!(app.engine, EngineState::Loading { .. })
    {
        spinning(
            "overview-spinner",
            Icon::Refresh,
            if compact { 28.0 } else { 34.0 },
            scan_state.color,
        )
    } else {
        icon(
            scan_state.icon,
            if compact { 28.0 } else { 34.0 },
            scan_state.color,
        )
        .into_any_element()
    };
    let center = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.))
        .child(center_icon)
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(if compact { 14. } else { 16. }))
                .text_color(theme.text_muted)
                .child(scan_state.center.clone()),
        );

    let gauge = ring_gauge(side, [engine_ring, last_ring, quarantine_ring], center);

    let mut actions = div().flex().items_center().gap(px(10.)).pt(px(6.));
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

    let mut text_column = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .min_w(px(0.))
        .w_full()
        .when(wide, |this| this.flex_1())
        .items_start()
        .child(
            div()
                .text_size(px(if compact { 24. } else { TEXT_DISPLAY }))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(px(if compact { 30. } else { 38. }))
                .text_color(theme.text)
                .child(scan_state.title),
        )
        .child(
            div()
                .max_w(px(560.))
                .text_size(px(TEXT_BODY))
                .text_color(theme.text_muted)
                .line_height(px(21.))
                .child(scan_state.subtitle.clone()),
        )
        .child(actions)
        .child(
            div()
                .pt(px(2.))
                .max_w(px(520.))
                .text_size(px(TEXT_TINY))
                .text_color(theme.text_faint)
                .line_height(px(16.))
                .child(s.quick_scan_hint),
        )
        .child(render_legend(app, s, theme));
    let (helper_text, helper_color) = if app.system.helper_active {
        (s.helper_active_label, theme.accent)
    } else {
        (s.helper_inactive_label, theme.text_faint)
    };
    text_column = text_column.child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(dot(helper_color, 7.))
            .child(
                div()
                    .text_size(px(TEXT_TINY))
                    .text_color(theme.text_muted)
                    .child(helper_text),
            ),
    );
    if matches!(app.engine, EngineState::Loading { .. }) {
        text_column = text_column.child(
            div()
                .pt(px(2.))
                .max_w(px(520.))
                .text_size(px(TEXT_TINY))
                .text_color(theme.text_faint)
                .line_height(px(16.))
                .child(s.engine_first_load_hint),
        );
    }

    let hero = div()
        .flex()
        .items_center()
        .gap(px(if wide {
            48.
        } else if compact {
            18.
        } else {
            32.
        }))
        .flex_col()
        .when(wide, |this| this.flex_row())
        .child(gauge)
        .child(text_column);

    let mut page = div().flex().flex_col().gap(px(26.)).child(
        div()
            .text_size(px(TEXT_TITLE))
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(px(30.))
            .text_color(theme.text)
            .child(s.overview_title),
    );
    if app.engine_ready() && database_is_stale(&app.system) {
        page = page.child(
            panel(theme)
                .border_color(theme.warning)
                .px(px(16.))
                .py(px(12.))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(icon(Icon::Alert, 18.0, theme.warning))
                .child(
                    div()
                        .text_size(px(TEXT_SMALL))
                        .text_color(theme.warning)
                        .child(s.database_stale_warning),
                ),
        );
    }
    page.child(hero)
        .child(render_journal(app, s, theme, layout))
}
