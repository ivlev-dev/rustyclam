use crate::app::{EngineState, RustyClamApp};
use crate::format::{compact_path, format_count};
use crate::i18n::{Strings, format as fmt};
use crate::icons::{Icon, icon, spinning};
use crate::picker::PickerPurpose;
use crate::theme::*;
use crate::views::Layout;
use crate::widgets::*;
use gpui::{ClickEvent, Context, Div, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use rustyclam_protocol::types::{Language, ThemeMode, max_threads};

fn row_text(label: &'static str, hint: Option<&'static str>, theme: &Theme) -> Div {
    let mut text = div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .flex_1()
        .min_w(px(0.))
        .max_w(px(480.))
        .child(
            div()
                .text_size(px(TEXT_BODY))
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(20.))
                .text_color(theme.text)
                .child(label),
        );
    if let Some(hint) = hint {
        text = text.child(
            div()
                .text_size(px(TEXT_SMALL))
                .text_color(theme.text_muted)
                .line_height(px(17.))
                .child(hint),
        );
    }
    text
}

fn settings_row(
    label: &'static str,
    hint: Option<&'static str>,
    theme: &Theme,
    compact: bool,
    control: impl IntoElement,
) -> Div {
    div()
        .flex()
        .gap(px(16.))
        .px(px(12.))
        .py(px(12.))
        .rounded(px(RADIUS_ROW))
        .items_start()
        .justify_between()
        .when(compact, |this| this.flex_col())
        .when(!compact, |this| this.flex_row().items_center())
        .child(row_text(label, hint, theme))
        .child(div().flex_none().child(control))
}

fn panel_section(icon_name: Icon, title: &'static str, theme: &Theme, rows: Vec<Div>) -> Div {
    let mut body = div().flex().flex_col().p(px(8.)).pb(px(10.));
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            body = body.child(div().h(px(1.)).mx(px(12.)).bg(theme.border));
        }
        body = body.child(row);
    }
    div()
        .flex()
        .flex_col()
        .rounded(px(RADIUS_PANEL))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(20.))
                .pt(px(16.))
                .pb(px(10.))
                .child(icon_badge(
                    icon_name,
                    28.0,
                    15.0,
                    8.0,
                    theme.accent,
                    theme.accent_soft,
                ))
                .child(section_label(title, theme)),
        )
        .child(body)
}

#[allow(clippy::too_many_arguments)]
fn toggle_row(
    app: &RustyClamApp,
    cx: &mut Context<RustyClamApp>,
    label: &'static str,
    hint: Option<&'static str>,
    id: &'static str,
    checked: bool,
    theme: &Theme,
    handler: fn(&mut RustyClamApp, &mut Context<RustyClamApp>),
) -> Div {
    let row_id = SharedString::from(format!("row-{id}"));
    let hovered = app.is_hovered(&row_id);
    let id_hover = row_id.clone();
    let inner = div()
        .id(row_id)
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .px(px(12.))
        .py(px(12.))
        .rounded(px(RADIUS_ROW))
        .cursor_pointer()
        .on_hover(cx.listener(move |app, is_hovered: &bool, _, cx| {
            app.set_hovered(id_hover.clone(), *is_hovered, cx);
        }))
        .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| handler(app, cx)))
        .child(tint_layer(
            SharedString::from(format!("row-tint-{id}")),
            hovered,
            RADIUS_ROW,
            theme.hover,
        ))
        .child(row_text(label, hint, theme))
        .child(toggle(id, checked, theme, true));
    div().w_full().child(inner)
}

#[allow(clippy::too_many_arguments)]
fn stepper_control(
    app: &RustyClamApp,
    cx: &mut Context<RustyClamApp>,
    id_prefix: &'static str,
    value: u32,
    min: u32,
    max: u32,
    value_width: f32,
    theme: &Theme,
    on_change: fn(&mut RustyClamApp, i32, &mut Context<RustyClamApp>),
) -> Div {
    let dec_id = SharedString::from(format!("{id_prefix}-dec"));
    let inc_id = SharedString::from(format!("{id_prefix}-inc"));
    let dec_enabled = value > min;
    let inc_enabled = value < max;
    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.surface_raised)
        .child(
            icon_button(
                app,
                cx,
                dec_id,
                Icon::Minus,
                theme,
                ButtonKind::Ghost,
                ControlSize::Small,
                dec_enabled,
            )
            .when(dec_enabled, |this| {
                this.on_click(cx.listener(move |app, _: &ClickEvent, _, cx| on_change(app, -1, cx)))
            }),
        )
        .child(
            div()
                .w(px(value_width))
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
                ButtonKind::Ghost,
                ControlSize::Small,
                inc_enabled,
            )
            .when(inc_enabled, |this| {
                this.on_click(cx.listener(move |app, _: &ClickEvent, _, cx| on_change(app, 1, cx)))
            }),
        )
}

fn engine_card(
    app: &RustyClamApp,
    cx: &mut Context<RustyClamApp>,
    theme: &Theme,
    s: &Strings,
) -> Div {
    let loading = matches!(app.engine, EngineState::Loading { .. });
    let (color, text, detail) = match &app.engine {
        EngineState::Loading { .. } => (theme.text_faint, app.loading_text(s), None),
        EngineState::Ready(info) => (
            theme.accent,
            s.database_ready.to_string(),
            Some((
                fmt(s.version_line, &[("version", &info.clamav_version)]),
                fmt(
                    s.signatures_count,
                    &[("n", &format_count(info.signatures, app.settings.language))],
                ),
            )),
        ),
        EngineState::Unavailable(message) => (
            theme.danger,
            s.database_missing.to_string(),
            Some((message.clone(), String::new())),
        ),
    };
    let leading = if loading {
        spinning("settings-spinner", Icon::Refresh, 14.0, theme.text_muted)
    } else {
        dot(color, 7.).into_any_element()
    };
    let mut info = div()
        .flex()
        .flex_col()
        .gap(px(5.))
        .flex_1()
        .min_w(px(0.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(leading)
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .line_height(px(18.))
                        .text_color(theme.text)
                        .child(text),
                ),
        );
    if let Some((first, second)) = detail {
        if second.is_empty() {
            info = info.child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(FONT_MONO)
                    .text_size(px(TEXT_TINY))
                    .line_height(px(15.))
                    .text_color(theme.text_faint)
                    .child(first),
            );
        } else {
            info = info.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .flex_wrap()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(TEXT_TINY))
                            .line_height(px(15.))
                            .text_color(theme.text_muted)
                            .child(first),
                    )
                    .child(div().w(px(1.)).h(px(12.)).bg(theme.border))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(TEXT_TINY))
                            .line_height(px(15.))
                            .text_color(theme.text_muted)
                            .child(second),
                    ),
            );
        }
    }
    let updating = app.is_updating();
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .mx(px(12.))
        .mb(px(12.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(12.))
        .bg(theme.sunken)
        .border_1()
        .border_color(theme.border)
        .child(info)
        .child(
            button(
                app,
                cx,
                "settings-db-update",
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
                this.on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.start_update(cx)))
            }),
        )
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

    let appearance = panel_section(
        Icon::Sun,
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
            app,
            cx,
            s.scan_archives_label,
            Some(s.scan_archives_hint),
            "toggle-archives",
            app.settings.scan.scan_archives,
            theme,
            |app, cx| app.toggle_archives(cx),
        ),
        toggle_row(
            app,
            cx,
            s.heuristic_label,
            Some(s.heuristic_hint),
            "toggle-heuristic",
            app.settings.scan.heuristic,
            theme,
            |app, cx| app.toggle_heuristic(cx),
        ),
        toggle_row(
            app,
            cx,
            s.symlinks_label,
            Some(s.symlinks_hint),
            "toggle-symlinks",
            app.settings.scan.follow_symlinks,
            theme,
            |app, cx| app.toggle_symlinks(cx),
        ),
        settings_row(
            s.max_size_label,
            Some(s.max_size_hint),
            theme,
            compact,
            stepper_control(
                app,
                cx,
                "size",
                app.settings.scan.max_file_size_mb as u32,
                10,
                1000,
                64.0,
                theme,
                |app, direction, cx| app.adjust_max_file_size(direction, cx),
            ),
        ),
        settings_row(
            s.scan_threads_label,
            Some(s.scan_threads_hint),
            theme,
            compact,
            stepper_control(
                app,
                cx,
                "scan-threads",
                app.settings.scan_threads,
                1,
                max_threads(),
                48.0,
                theme,
                |app, delta, cx| app.adjust_scan_threads(delta, cx),
            ),
        ),
        settings_row(s.excludes_label, None, theme, compact, add_exclude),
    ];

    if app.settings.scan.exclude_paths.is_empty() {
        scan_rows.push(
            div()
                .px(px(12.))
                .pb(px(12.))
                .text_size(px(TEXT_SMALL))
                .text_color(theme.text_faint)
                .line_height(px(17.))
                .child(s.excludes_empty),
        );
    } else {
        let total = app.settings.scan.exclude_paths.len();
        let mut list = div()
            .flex()
            .flex_col()
            .mx(px(12.))
            .mb(px(12.))
            .rounded(px(10.))
            .bg(theme.sunken)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden();
        for (index, path) in app.settings.scan.exclude_paths.iter().enumerate() {
            let path = path.clone();
            let row = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_h(px(38.))
                .pl(px(12.))
                .pr(px(4.))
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
                        SharedString::from(format!("exclude-remove-{index}")),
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
    let scan_section = panel_section(Icon::Scan, s.section_scan, theme, scan_rows);

    let helper_label = if app.system.helper_active {
        s.helper_active_label
    } else {
        s.helper_inactive_label
    };
    let realtime = panel_section(
        Icon::ShieldCheck,
        s.section_realtime,
        theme,
        vec![
            toggle_row(
                app,
                cx,
                s.toggle_realtime_label,
                Some(s.toggle_realtime_hint),
                "toggle-realtime",
                app.settings.realtime_protection,
                theme,
                |app, cx| app.toggle_realtime(cx),
            ),
            toggle_row(
                app,
                cx,
                s.toggle_autostart_label,
                Some(s.toggle_autostart_hint),
                "toggle-autostart",
                app.settings.autostart,
                theme,
                |app, cx| app.toggle_autostart(cx),
            ),
            settings_row(
                s.realtime_threads_label,
                Some(s.realtime_threads_hint),
                theme,
                compact,
                stepper_control(
                    app,
                    cx,
                    "realtime-threads",
                    app.settings.realtime_threads,
                    1,
                    max_threads(),
                    48.0,
                    theme,
                    |app, delta, cx| app.adjust_realtime_threads(delta, cx),
                ),
            ),
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .mx(px(12.))
                .mb(px(12.))
                .px(px(12.))
                .py(px(9.))
                .rounded(px(10.))
                .bg(theme.sunken)
                .border_1()
                .border_color(theme.border)
                .child(dot(
                    if app.system.helper_active {
                        theme.accent
                    } else {
                        theme.text_faint
                    },
                    7.,
                ))
                .child(
                    div()
                        .text_size(px(TEXT_SMALL))
                        .text_color(theme.text_muted)
                        .line_height(px(18.))
                        .child(helper_label),
                ),
        ],
    );

    let notifications = panel_section(
        Icon::Bell,
        s.section_notifications,
        theme,
        vec![
            toggle_row(
                app,
                cx,
                s.notifications_label,
                Some(s.notifications_hint),
                "toggle-notifications",
                app.settings.notifications,
                theme,
                |app, cx| app.toggle_notifications(cx),
            ),
            toggle_row(
                app,
                cx,
                s.auto_update_label,
                Some(s.auto_update_hint),
                "toggle-auto-update",
                app.settings.auto_update,
                theme,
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
    let database = panel_section(
        Icon::Folder,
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
                .mx(px(12.))
                .mb(px(10.))
                .px(px(12.))
                .py(px(9.))
                .rounded(px(10.))
                .bg(theme.sunken)
                .border_1()
                .border_color(theme.border)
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
                        .text_color(theme.text_muted)
                        .child(compact_path(&db_path, if compact { 44 } else { 80 })),
                ),
            engine_card(app, cx, theme, s),
        ],
    );

    div()
        .w_full()
        .max_w(px(840.))
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(screen_header(s.settings_title, s.settings_subtitle, theme))
        .child(appearance)
        .child(scan_section)
        .child(realtime)
        .child(notifications)
        .child(database)
}
