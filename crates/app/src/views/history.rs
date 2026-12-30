use crate::app::RustyClamApp;
use crate::format::{compact_path, format_duration, format_short_datetime};
use crate::i18n::Strings;
use crate::icons::Icon;
use crate::theme::*;
use crate::views::{Layout, empty_state, screen_title_row};
use crate::widgets::*;
use gpui::{ClickEvent, Context, Div, FontWeight, div, prelude::*, px};
use rustyclam_protocol::types::{Language, ScanReport, ScanStatus};

fn status_visual(
    status: ScanStatus,
    s: &Strings,
    theme: &Theme,
) -> (&'static str, gpui::Rgba, gpui::Rgba) {
    match status {
        ScanStatus::Clean => (s.status_clean, theme.accent, theme.accent_soft),
        ScanStatus::ThreatsFound => (s.status_threats, theme.danger, theme.danger_soft),
        ScanStatus::CompletedWithErrors => (
            s.status_completed_with_errors,
            theme.warning,
            theme.warning_soft,
        ),
        ScanStatus::Cancelled => (s.status_cancelled, theme.warning, theme.warning_soft),
        ScanStatus::Failed => (s.status_failed, theme.danger, theme.danger_soft),
    }
}

fn scope_visual(
    report: &ScanReport,
    quick_targets: &[std::path::PathBuf],
    s: &Strings,
) -> (&'static str, String) {
    let is_quick = report.targets == quick_targets;
    if report.targets.len() == 1 && report.targets[0] == std::path::Path::new("/") {
        (s.history_scope_system, String::new())
    } else if is_quick {
        (s.history_scope_quick, String::new())
    } else {
        let first = report
            .targets
            .first()
            .map(|path| compact_path(path, 48))
            .unwrap_or_default();
        let detail = if report.targets.len() > 1 {
            format!("{first}  +{}", report.targets.len() - 1)
        } else {
            first
        };
        (s.history_scope_custom, detail)
    }
}

fn table_header(theme: &Theme, s: &Strings) -> Div {
    let cell = |text: &'static str| {
        div()
            .text_size(px(TEXT_TINY))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.text_faint)
            .child(text)
    };
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .px(px(18.))
        .py(px(10.))
        .border_b_1()
        .border_color(theme.border)
        .child(div().w(px(120.)).flex_none().child(cell(s.col_status)))
        .child(div().flex_1().min_w(px(0.)).child(cell(s.col_scope)))
        .child(
            div()
                .w(px(76.))
                .flex_none()
                .flex()
                .justify_end()
                .child(cell(s.col_files)),
        )
        .child(
            div()
                .w(px(76.))
                .flex_none()
                .flex()
                .justify_end()
                .child(cell(s.col_threats)),
        )
        .child(
            div()
                .w(px(100.))
                .flex_none()
                .flex()
                .justify_end()
                .child(cell(s.col_duration)),
        )
        .child(
            div()
                .w(px(132.))
                .flex_none()
                .flex()
                .justify_end()
                .child(cell(s.col_date)),
        )
}

pub fn render_history(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let language: Language = app.settings.language;
    let wide = layout.is_wide();
    let mut reports: Vec<&ScanReport> = app
        .history
        .iter()
        .chain(app.system_reports.iter())
        .collect();
    reports.sort_by_key(|a| std::cmp::Reverse(a.started_at));
    let quick_targets = app.quick_scan_paths();

    let trailing = if !app.history.is_empty() {
        Some(
            button(
                app,
                cx,
                "history-clear",
                s.clear_history,
                Some(Icon::Trash),
                theme,
                ButtonKind::DangerGhost,
                ControlSize::Small,
                true,
            )
            .on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.ask_clear_history(cx))),
        )
    } else {
        None
    };

    let mut page = div().flex().flex_col().gap(px(22.)).child(screen_title_row(
        s.history_title,
        s.history_subtitle,
        theme,
        trailing,
    ));

    if reports.is_empty() {
        page = page.child(empty_state(
            Icon::History,
            s.history_empty_title,
            s.history_empty_body,
            theme,
        ));
        return page;
    }

    if wide {
        let mut table = div().flex().flex_col().child(table_header(theme, s));
        let total = reports.len();
        for (index, report) in reports.iter().copied().enumerate() {
            let (status_label, fg, bg) = status_visual(report.status, s, theme);
            let (scope_label, scope_detail) = scope_visual(report, &quick_targets, s);
            let row = div()
                .flex()
                .items_center()
                .gap(px(14.))
                .px(px(18.))
                .py(px(11.))
                .when(index + 1 < total, |this| {
                    this.border_b_1().border_color(theme.border)
                })
                .child(
                    div()
                        .w(px(120.))
                        .flex_none()
                        .child(pill(status_label, fg, bg, true)),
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
                                .text_size(px(TEXT_BODY))
                                .text_color(theme.text)
                                .child(scope_label),
                        )
                        .when(!scope_detail.is_empty(), |this| {
                            this.child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .font_family(FONT_MONO)
                                    .text_size(px(TEXT_TINY))
                                    .text_color(theme.text_faint)
                                    .child(scope_detail),
                            )
                        }),
                )
                .child(mono_cell(
                    report.files_scanned.to_string(),
                    76.0,
                    theme.text_muted,
                    theme,
                ))
                .child(mono_cell(
                    report.detections.len().to_string(),
                    76.0,
                    if report.detections.is_empty() {
                        theme.text_faint
                    } else {
                        theme.danger
                    },
                    theme,
                ))
                .child(mono_cell(
                    format_duration(report.duration_ms, language),
                    100.0,
                    theme.text_muted,
                    theme,
                ))
                .child(
                    div()
                        .w(px(132.))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.text_faint)
                        .child(format_short_datetime(&report.started_at)),
                );
            table = table.child(row);
        }
        page = page.child(panel(theme).child(table));
    } else {
        let total = reports.len();
        let mut cards = div().flex().flex_col();
        for (index, report) in reports.iter().copied().enumerate() {
            let (status_label, fg, bg) = status_visual(report.status, s, theme);
            let (scope_label, scope_detail) = scope_visual(report, &quick_targets, s);
            let metrics = format!(
                "{}: {}  ·  {}: {}  ·  {}",
                s.col_files,
                report.files_scanned,
                s.col_threats,
                report.detections.len(),
                format_duration(report.duration_ms, language),
            );
            let card = div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .px(px(16.))
                .py(px(13.))
                .when(index + 1 < total, |this| {
                    this.border_b_1().border_color(theme.border)
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .child(pill(status_label, fg, bg, true))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(TEXT_TINY))
                                .text_color(theme.text_faint)
                                .child(format_short_datetime(&report.started_at)),
                        ),
                )
                .child(
                    div()
                        .text_size(px(TEXT_BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .child(scope_label),
                )
                .when(!scope_detail.is_empty(), |this| {
                    this.child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_family(FONT_MONO)
                            .text_size(px(TEXT_TINY))
                            .text_color(theme.text_faint)
                            .child(scope_detail),
                    )
                })
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.text_muted)
                        .child(metrics),
                );
            cards = cards.child(card);
        }
        page = page.child(panel(theme).child(cards));
    }

    page
}

fn mono_cell(value: String, width: f32, color: gpui::Rgba, theme: &Theme) -> Div {
    let _ = theme;
    div()
        .w(px(width))
        .flex_none()
        .flex()
        .justify_end()
        .font_family(FONT_MONO)
        .text_size(px(TEXT_SMALL))
        .text_color(color)
        .child(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::strings;

    #[test]
    fn completed_with_errors_status_uses_warning_colors() {
        let theme = crate::theme::dark();
        let s = strings(Language::En);
        let (label, fg, bg) = status_visual(ScanStatus::CompletedWithErrors, s, theme);
        assert_eq!(label, "Completed with errors");
        assert_eq!(fg, theme.warning);
        assert_eq!(bg, theme.warning_soft);
        assert_eq!(
            status_visual(
                ScanStatus::CompletedWithErrors,
                strings(Language::Ru),
                theme
            )
            .0,
            "Завершено с ошибками"
        );
    }
}
