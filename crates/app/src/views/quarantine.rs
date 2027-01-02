use crate::app::{RustyClamApp, Screen};
use crate::format::{compact_path, format_bytes, format_datetime};
use crate::i18n::{Strings, format as fmt};
use crate::icons::Icon;
use crate::theme::*;
use crate::views::{Layout, empty_state, screen_title_row};
use crate::widgets::*;
use gpui::{ClickEvent, Context, Div, FontWeight, SharedString, div, prelude::*, px};
use rustyclam_protocol::types::{Language, QuarantineEntry};

fn entry_actions(
    app: &RustyClamApp,
    entry: &QuarantineEntry,
    index: usize,
    theme: &Theme,
    s: &Strings,
    show_delete_label: bool,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let for_restore = entry.clone();
    let for_delete = entry.clone();
    let restore = button(
        app,
        cx,
        SharedString::from(format!("q-restore-{index}")),
        s.action_restore,
        Some(Icon::Restore),
        theme,
        ButtonKind::Secondary,
        ControlSize::Small,
        true,
    )
    .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| app.ask_restore(&for_restore, cx)));
    let delete = if show_delete_label {
        button(
            app,
            cx,
            SharedString::from(format!("q-delete-{index}")),
            s.action_delete,
            Some(Icon::Trash),
            theme,
            ButtonKind::DangerGhost,
            ControlSize::Small,
            true,
        )
    } else {
        icon_button(
            app,
            cx,
            SharedString::from(format!("q-delete-{index}")),
            Icon::Trash,
            theme,
            ButtonKind::DangerGhost,
            ControlSize::Small,
            true,
        )
    };
    let delete = delete
        .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| app.ask_delete(&for_delete, cx)));
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(6.))
        .child(restore)
        .child(delete)
}

fn table_header(theme: &Theme, s: &Strings) -> Div {
    let cell = |text: &'static str| {
        div()
            .text_size(px(TEXT_TINY))
            .font_weight(FontWeight::MEDIUM)
            .line_height(px(15.))
            .text_color(theme.text_muted)
            .child(text)
    };
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(18.))
        .py(px(10.))
        .bg(theme.sunken)
        .border_b_1()
        .border_color(theme.border)
        .child(div().flex_1().min_w(px(0.)).child(cell(s.col_file)))
        .child(div().w(px(164.)).flex_none().child(cell(s.col_detection)))
        .child(div().w(px(124.)).flex_none().child(cell(s.col_date)))
        .child(
            div()
                .w(px(60.))
                .flex_none()
                .flex()
                .justify_end()
                .child(cell(s.col_size)),
        )
        .child(div().w(px(184.)).flex_none())
}

pub fn render_quarantine(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let language: Language = app.settings.language;
    let wide = layout.is_wide();
    let compact = layout.is_compact();
    let count = app.quarantine_entries.len();

    let trailing = if count > 0 {
        Some(pill(
            fmt(s.quarantine_count, &[("n", &count.to_string())]),
            theme.accent,
            theme.accent_soft,
            false,
        ))
    } else {
        None
    };

    let mut page = div().flex().flex_col().gap(px(20.)).child(screen_title_row(
        s.quarantine_title,
        s.quarantine_subtitle,
        theme,
        trailing,
    ));

    if app.quarantine_entries.is_empty() {
        let cta = button(
            app,
            cx,
            "quarantine-empty-scan",
            s.empty_run_scan,
            Some(Icon::Scan),
            theme,
            ButtonKind::Primary,
            ControlSize::Normal,
            true,
        )
        .on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.set_screen(Screen::Scan, cx)))
        .into_any_element();
        page = page.child(empty_state(
            Icon::Quarantine,
            s.quarantine_empty_title,
            s.quarantine_empty_body,
            theme,
            Some(cta),
        ));
        return page;
    }

    if wide {
        let mut table = div().flex().flex_col().child(table_header(theme, s));
        let total = app.quarantine_entries.len();
        for (index, entry) in app.quarantine_entries.iter().enumerate() {
            let path_text = compact_path(&entry.original_path, 58);
            let date_text = format_datetime(&entry.quarantined_at);
            let size_text = format_bytes(entry.size_bytes, language);
            let row_id = SharedString::from(format!("q-row-{index}"));
            let hovered = app.is_hovered(&row_id);
            let id_hover = row_id.clone();
            let row = div()
                .id(row_id)
                .relative()
                .flex()
                .items_center()
                .gap(px(12.))
                .mx(px(6.))
                .px(px(12.))
                .py(px(12.))
                .rounded(px(8.))
                .when(index + 1 < total, |this| {
                    this.border_b_1().border_color(theme.border)
                })
                .on_hover(cx.listener(move |app, is_hovered: &bool, _, cx| {
                    app.set_hovered(id_hover.clone(), *is_hovered, cx);
                }))
                .child(tint_layer(
                    SharedString::from(format!("q-tint-{index}")),
                    hovered,
                    8.0,
                    theme.hover,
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
                                .child(entry.file_name.clone()),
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
                                .child(path_text),
                        ),
                )
                .child(
                    div()
                        .w(px(164.))
                        .flex_none()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .line_height(px(15.))
                        .text_color(theme.danger)
                        .child(entry.signature.clone()),
                )
                .child(
                    div()
                        .w(px(124.))
                        .flex_none()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .line_height(px(15.))
                        .text_color(theme.text_muted)
                        .child(date_text),
                )
                .child(
                    div()
                        .w(px(60.))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .line_height(px(15.))
                        .text_color(theme.text_faint)
                        .child(size_text),
                )
                .child(
                    div()
                        .w(px(184.))
                        .flex_none()
                        .child(entry_actions(app, entry, index, theme, s, false, cx)),
                );
            table = table.child(row);
        }
        page = page.child(panel(theme).overflow_hidden().child(table));
    } else {
        let total = app.quarantine_entries.len();
        let mut cards = div().flex().flex_col();
        for (index, entry) in app.quarantine_entries.iter().enumerate() {
            let path_text = compact_path(&entry.original_path, if compact { 42 } else { 64 });
            let date_text = format_datetime(&entry.quarantined_at);
            let size_text = format_bytes(entry.size_bytes, language);
            let card = div()
                .flex()
                .flex_col()
                .gap(px(7.))
                .px(px(16.))
                .py(px(14.))
                .when(index + 1 < total, |this| {
                    this.border_b_1().border_color(theme.border)
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(TEXT_BODY))
                                .font_weight(FontWeight::MEDIUM)
                                .line_height(px(20.))
                                .text_color(theme.text)
                                .child(entry.file_name.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .font_family(FONT_MONO)
                                .text_size(px(TEXT_TINY))
                                .line_height(px(15.))
                                .text_color(theme.text_faint)
                                .child(date_text),
                        ),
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
                        .child(path_text),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .font_family(FONT_MONO)
                                        .text_size(px(TEXT_TINY))
                                        .line_height(px(15.))
                                        .text_color(theme.danger)
                                        .child(entry.signature.clone()),
                                )
                                .child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(TEXT_TINY))
                                        .line_height(px(15.))
                                        .text_color(theme.text_faint)
                                        .child(size_text),
                                ),
                        )
                        .child(entry_actions(app, entry, index, theme, s, false, cx)),
                );
            cards = cards.child(card);
        }
        page = page.child(panel(theme).overflow_hidden().child(cards));
    }
    page
}
