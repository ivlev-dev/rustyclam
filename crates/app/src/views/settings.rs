use crate::app::{EngineState, RustyClamApp};
use crate::format::{compact_path, format_count};
use crate::i18n::{Strings, format as fmt};
use crate::icons::{Icon, spinning};
use crate::picker::PickerPurpose;
use crate::theme::*;
use crate::views::Layout;
use crate::widgets::*;
use gpui::{ClickEvent, Context, Div, FontWeight, IntoElement, div, prelude::*, px};
use rustyclam_protocol::types::{Language, ThemeMode, max_threads};

fn settings_row(
    label: &'static str,
    hint: Option<&'static str>,
    theme: &Theme,
    compact: bool,
    control: impl IntoElement,
) -> Div {
    let mut text = div().flex().flex_col().gap(px(3.)).max_w(px(460.)).child(
        div()
            .text_size(px(TEXT_BODY))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.text)
            .child(label),
    );
    if let Some(hint) = hint {
        text = text.child(
            div()
                .text_size(px(TEXT_TINY))
                .text_color(theme.text_muted)
                .line_height(px(16.))
                .child(hint),
        );
    }
    div()
        .flex()
        .gap(px(16.))
        .py(px(14.))
        .items_start()
        .justify_between()
        .when(compact, |this| this.flex_col())
        .when(!compact, |this| this.flex_row().items_center())
        .child(text)
        .child(div().flex_none().child(control))
}

fn section(title: &'static str, theme: &Theme, rows: Vec<Div>) -> Div {
    let mut body = div().flex().flex_col().pt(px(4.));
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            body = body.child(divider(theme));
        }
        body = body.child(row);
    }
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(section_label(title, theme))
        .child(body)
}

#[allow(clippy::too_many_arguments)]
fn toggle_row(
    label: &'static str,
    hint: Option<&'static str>,
    id: &'static str,
    checked: bool,
    theme: &Theme,
    compact: bool,
    cx: &mut Context<RustyClamApp>,
    handler: fn(&mut RustyClamApp, &mut Context<RustyClamApp>),
) -> Div {
    settings_row(
        label,
        hint,
        theme,
        compact,
        toggle(id, checked, theme, true)
            .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| handler(app, cx))),
    )
}

fn thread_control(
    app: &RustyClamApp,
    cx: &mut Context<RustyClamApp>,
    id_prefix: &'static str,
    value: u32,
    max: u32,
    theme: &Theme,
    on_change: fn(&mut RustyClamApp, i32, &mut Context<RustyClamApp>),
) -> Div {
    let dec_id = gpui::SharedString::from(format!("{id_prefix}-dec"));
    let inc_id = gpui::SharedString::from(format!("{id_prefix}-inc"));
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            icon_button(
                app,
                cx,
                dec_id,
                Icon::Minus,
                theme,
                ButtonKind::Secondary,
                ControlSize::Small,
                value > 1,
            )
            .when(value > 1, |this| {
                this.on_click(cx.listener(move |app, _: &ClickEvent, _, cx| on_change(app, -1, cx)))
            }),
        )
        .child(
            div()
                .w(px(48.))
                .flex()
                .justify_center()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(TEXT_BODY))
                .text_color(theme.text)
                .child(value.to_string()),
        )
        .child(
            icon_button(
                app,
                cx,
                inc_id,
                Icon::Plus,
                theme,
                ButtonKind::Secondary,
                ControlSize::Small,
                value < max,
            )
            .when(value < max, |this| {
                this.on_click(cx.listener(move |app, _: &ClickEvent, _, cx| on_change(app, 1, cx)))
            }),
        )
}

fn engine_line(app: &RustyClamApp, theme: &Theme, s: &Strings) -> Div {
    let loading = matches!(app.engine, EngineState::Loading { .. });
    let (color, text) = match &app.engine {
        EngineState::Loading { .. } => (theme.text_faint, app.loading_text(s)),
        EngineState::Ready(info) => (
            theme.accent,
            format!(
                "{}  ·  {}",
                fmt(s.version_line, &[("version", &info.clamav_version)]),
                fmt(
                    s.signatures_count,
                    &[("n", &format_count(info.signatures, app.settings.language))],
                ),
            ),
        ),
        EngineState::Unavailable(_) => (theme.danger, s.database_missing.to_string()),
    };
    let leading = if loading {
        spinning("settings-spinner", Icon::Refresh, 13.0, theme.text_muted)
    } else {
        dot(color, 7.).into_any_element()
    };
    let row = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(leading)
        .child(
            div()
                .text_size(px(TEXT_TINY))
                .text_color(theme.text_muted)
                .child(text),
        );
    let mut wrapper = div().flex().flex_col().gap(px(4.)).child(row);
    if let EngineState::Unavailable(message) = &app.engine {
        wrapper = wrapper.child(
            div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .font_family(FONT_MONO)
                .text_size(px(TEXT_TINY))
                .text_color(theme.text_faint)
                .child(message.clone()),
        );
    }
    wrapper
}

pub fn render_settings(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let compact = layout.is_compact();

    let theme_segments = [
        Segment {
            value: ThemeMode::Light,
            label: s.theme_light,
            icon: Some(Icon::Sun),
        },
        Segment {
            value: ThemeMode::Dark,
            label: s.theme_dark,
            icon: Some(Icon::Moon),
        },
        Segment {
            value: ThemeMode::System,
            label: s.theme_system,
            icon: Some(Icon::Monitor),
        },
    ];
    let language_segments = [
        Segment {
            value: Language::Ru,
            label: s.language_ru,
            icon: Some(Icon::Globe),
        },
        Segment {
            value: Language::En,
            label: s.language_en,
            icon: Some(Icon::Globe),
        },
    ];

    let appearance = section(
        s.section_appearance,
        theme,
        vec![
            settings_row(
                s.theme_label,
                None,
                theme,
                compact,
                segmented(
                    app,
                    cx,
                    "settings-theme",
                    &theme_segments,
                    app.settings.theme,
                    theme,
                    |app, value, _window, cx| app.set_theme(value, cx),
                ),
            ),
            settings_row(
                s.language_label,
                None,
                theme,
                compact,
                segmented(
                    app,
                    cx,
                    "settings-language",
                    &language_segments,
                    app.settings.language,
                    theme,
                    |app, value, _window, cx| app.set_language(value, cx),
                ),
            ),
        ],
    );

    let max_size = app.settings.scan.max_file_size_mb;
    let size_control = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            icon_button(
                app,
                cx,
                "size-decrease",
                Icon::Minus,
                theme,
                ButtonKind::Secondary,
                ControlSize::Small,
                max_size > 10,
            )
            .when(max_size > 10, |this| {
                this.on_click(
                    cx.listener(|app, _: &ClickEvent, _, cx| app.adjust_max_file_size(-1, cx)),
                )
            }),
        )
        .child(
            div()
                .w(px(64.))
                .flex()
                .justify_center()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(TEXT_BODY))
                .text_color(theme.text)
                .child(max_size.to_string()),
        )
        .child(
            icon_button(
                app,
                cx,
                "size-increase",
                Icon::Plus,
                theme,
                ButtonKind::Secondary,
                ControlSize::Small,
                max_size < 1000,
            )
            .when(max_size < 1000, |this| {
                this.on_click(
                    cx.listener(|app, _: &ClickEvent, _, cx| app.adjust_max_file_size(1, cx)),
                )
            }),
        );

    let add_exclude = button(
        app,
        cx,
        "exclude-add",
        s.add_exclude,
        Some(Icon::FolderPlus),
        theme,
        ButtonKind::Secondary,
        ControlSize::Small,
        true,
    )
    .on_click(
        cx.listener(|app, _: &ClickEvent, _, cx| app.open_picker(PickerPurpose::ExcludeFolder, cx)),
    );

    let mut scan_rows = vec![
        toggle_row(
            s.scan_archives_label,
            Some(s.scan_archives_hint),
            "toggle-archives",
            app.settings.scan.scan_archives,
            theme,
            compact,
            cx,
            |app, cx| app.toggle_archives(cx),
        ),
        toggle_row(
            s.heuristic_label,
            Some(s.heuristic_hint),
            "toggle-heuristic",
            app.settings.scan.heuristic,
            theme,
            compact,
            cx,
            |app, cx| app.toggle_heuristic(cx),
        ),
        toggle_row(
            s.symlinks_label,
            Some(s.symlinks_hint),
            "toggle-symlinks",
            app.settings.scan.follow_symlinks,
            theme,
            compact,
            cx,
            |app, cx| app.toggle_symlinks(cx),
        ),
        settings_row(
            s.max_size_label,
            Some(s.max_size_hint),
            theme,
            compact,
            size_control,
        ),
        settings_row(
            s.scan_threads_label,
            Some(s.scan_threads_hint),
            theme,
            compact,
            thread_control(
                app,
                cx,
                "scan-threads",
                app.settings.scan_threads,
                max_threads(),
                theme,
                |app, delta, cx| app.adjust_scan_threads(delta, cx),
            ),
        ),
        settings_row(s.excludes_label, None, theme, compact, add_exclude),
    ];

    if app.settings.scan.exclude_paths.is_empty() {
        scan_rows.push(
            div()
                .pb(px(12.))
                .text_size(px(TEXT_TINY))
                .text_color(theme.text_faint)
                .child(s.excludes_empty),
        );
    } else {
        let total = app.settings.scan.exclude_paths.len();
        let mut list = div().flex().flex_col().pb(px(8.));
        for (index, path) in app.settings.scan.exclude_paths.iter().enumerate() {
            let path = path.clone();
            let row = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_h(px(32.))
                .when(index + 1 < total, |this| {
                    this.border_b_1().border_color(theme.border)
                })
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.text_muted)
                        .child(compact_path(&path, if compact { 42 } else { 70 })),
                )
                .child(
                    icon_button(
                        app,
                        cx,
                        gpui::SharedString::from(format!("exclude-remove-{index}")),
                        Icon::Close,
                        theme,
                        ButtonKind::Ghost,
                        ControlSize::Small,
                        true,
                    )
                    .on_click(cx.listener(
                        move |app, _: &ClickEvent, _, cx| app.remove_exclude(path.clone(), cx),
                    )),
                );
            list = list.child(row);
        }
        scan_rows.push(list);
    }
    let scan_section = section(s.section_scan, theme, scan_rows);

    let helper_label = if app.system.helper_active {
        s.helper_active_label
    } else {
        s.helper_inactive_label
    };
    let realtime = section(
        s.section_realtime,
        theme,
        vec![
            toggle_row(
                s.toggle_realtime_label,
                Some(s.toggle_realtime_hint),
                "toggle-realtime",
                app.settings.realtime_protection,
                theme,
                compact,
                cx,
                |app, cx| app.toggle_realtime(cx),
            ),
            toggle_row(
                s.toggle_autostart_label,
                Some(s.toggle_autostart_hint),
                "toggle-autostart",
                app.settings.autostart,
                theme,
                compact,
                cx,
                |app, cx| app.toggle_autostart(cx),
            ),
            settings_row(
                s.realtime_threads_label,
                Some(s.realtime_threads_hint),
                theme,
                compact,
                thread_control(
                    app,
                    cx,
                    "realtime-threads",
                    app.settings.realtime_threads,
                    max_threads(),
                    theme,
                    |app, delta, cx| app.adjust_realtime_threads(delta, cx),
                ),
            ),
            div()
                .pb(px(12.))
                .text_size(px(TEXT_TINY))
                .text_color(theme.text_muted)
                .child(helper_label),
        ],
    );

    let notifications = section(
        s.section_notifications,
        theme,
        vec![
            toggle_row(
                s.notifications_label,
                Some(s.notifications_hint),
                "toggle-notifications",
                app.settings.notifications,
                theme,
                compact,
                cx,
                |app, cx| app.toggle_notifications(cx),
            ),
            toggle_row(
                s.auto_update_label,
                Some(s.auto_update_hint),
                "toggle-auto-update",
                app.settings.auto_update,
                theme,
                compact,
                cx,
                |app, cx| app.toggle_auto_update(cx),
            ),
        ],
    );

    let db_path = app.database_path();
    let mut db_buttons = div().flex().items_center().gap(px(8.)).child(
        button(
            app,
            cx,
            "db-choose",
            s.db_path_choose,
            Some(Icon::Folder),
            theme,
            ButtonKind::Secondary,
            ControlSize::Small,
            true,
        )
        .on_click(cx.listener(|app, _: &ClickEvent, _, cx| {
            app.open_picker(PickerPurpose::DatabaseFolder, cx)
        })),
    );
    if app.settings.database_path.is_some() {
        db_buttons = db_buttons.child(
            button(
                app,
                cx,
                "db-reset",
                s.db_path_reset,
                None,
                theme,
                ButtonKind::Ghost,
                ControlSize::Small,
                true,
            )
            .on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.reset_database_path(cx))),
        );
    }
    let database = section(
        s.section_database,
        theme,
        vec![
            settings_row(
                s.db_path_label,
                Some(s.db_path_hint),
                theme,
                compact,
                db_buttons,
            ),
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .pb(px(14.))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.text_muted)
                        .child(compact_path(&db_path, if compact { 44 } else { 80 })),
                )
                .child(engine_line(app, theme, s)),
        ],
    );

    div()
        .w_full()
        .max_w(px(800.))
        .flex()
        .flex_col()
        .gap(px(26.))
        .child(screen_header(s.settings_title, s.settings_subtitle, theme))
        .child(appearance)
        .child(scan_section)
        .child(realtime)
        .child(notifications)
        .child(database)
}
