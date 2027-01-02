pub mod history;
pub mod overview;
pub mod quarantine;
pub mod scan;
pub mod settings;

use crate::app::{
    ConfirmDialog, EngineState, EventItem, EventKind, RustyClamApp, Screen, database_is_stale,
};
use crate::format::{compact_path, format_count, format_short_datetime};
use crate::i18n::{Strings, format as fmt};
use crate::icons::{Icon, icon, spinning};
use crate::picker::{entry_size_label, picker_confirm_label};
use crate::theme::*;
use crate::widgets::hover_spring;
use crate::widgets::*;
use gpui::{
    Animation, AnimationExt as _, AnyElement, ClickEvent, Context, Div, FontWeight, IntoElement,
    Pixels, Rgba, SharedString, Stateful, Window, deferred, div, ease_out_quint, prelude::*, px,
};
use std::time::Duration as StdDuration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    Wide,
    Medium,
    Compact,
}

impl Layout {
    pub fn from_width(width: Pixels) -> Self {
        if width >= px(1040.) {
            Layout::Wide
        } else if width >= px(720.) {
            Layout::Medium
        } else {
            Layout::Compact
        }
    }

    pub fn content_padding(self) -> f32 {
        match self {
            Layout::Compact => 16.0,
            Layout::Medium => 24.0,
            Layout::Wide => 32.0,
        }
    }

    pub fn content_vertical(self) -> f32 {
        match self {
            Layout::Compact => 18.0,
            Layout::Medium => 24.0,
            Layout::Wide => 28.0,
        }
    }

    pub fn is_compact(self) -> bool {
        matches!(self, Layout::Compact)
    }

    pub fn is_wide(self) -> bool {
        matches!(self, Layout::Wide)
    }
}

pub fn render_root(
    app: &mut RustyClamApp,
    window: &mut Window,
    cx: &mut Context<RustyClamApp>,
) -> impl IntoElement {
    let theme = app.theme(window);
    let s = app.strings();
    let layout = Layout::from_width(window.viewport_size().width);
    let content = render_content(app, theme, s, layout, cx);
    let overlay = render_overlay(app, theme, s, cx);
    let toasts = render_toasts(app, theme, layout, cx);

    let mut root = div()
        .relative()
        .size_full()
        .bg(theme.bg)
        .text_color(theme.text)
        .font_family(FONT_SANS)
        .overflow_hidden();

    if layout.is_compact() {
        root = root
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_hidden()
                    .child(content),
            )
            .child(render_bottom_nav(app, theme, s, cx));
    } else {
        root = root
            .flex()
            .flex_row()
            .child(render_sidebar(app, theme, s, layout, cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .overflow_hidden()
                    .child(content),
            );
    }

    root = root
        .when_some(overlay, |this, overlay| this.child(overlay))
        .child(toasts);
    root
}

fn render_content(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Stateful<Div> {
    let padding = layout.content_padding();
    let vertical = layout.content_vertical();
    let page = match app.screen {
        Screen::Overview => overview::render_overview(app, theme, s, layout, cx),
        Screen::Scan => scan::render_scan(app, theme, s, layout, cx),
        Screen::Quarantine => quarantine::render_quarantine(app, theme, s, layout, cx),
        Screen::History => history::render_history(app, theme, s, layout, cx),
        Screen::Settings => settings::render_settings(app, theme, s, layout, cx),
    };
    let screen_key = SharedString::from(format!("screen-{:?}", app.screen));
    div()
        .id("page-scroll")
        .size_full()
        .overflow_y_scroll()
        .child(
            div().w_full().flex().justify_center().child(
                div()
                    .w_full()
                    .max_w(px(1080.))
                    .px(px(padding))
                    .py(px(vertical))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(24.))
                            .with_animation(
                                screen_key,
                                Animation::new(StdDuration::from_millis(240))
                                    .with_easing(ease_out_quint()),
                                move |element, t| element.opacity(t).mt(px((1.0 - t) * 10.0)),
                            )
                            .child(page),
                    ),
            ),
        )
}

fn nav_item(screen: Screen, s: &Strings) -> (&'static str, Icon) {
    match screen {
        Screen::Overview => (s.nav_overview, Icon::Overview),
        Screen::Scan => (s.nav_scan, Icon::Scan),
        Screen::Quarantine => (s.nav_quarantine, Icon::Quarantine),
        Screen::History => (s.nav_history, Icon::History),
        Screen::Settings => (s.nav_settings, Icon::Settings),
    }
}

fn render_sidebar(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let wide = layout.is_wide();
    let mut sidebar = div()
        .flex_none()
        .h_full()
        .w(px(if wide { 240. } else { 72. }))
        .bg(theme.sidebar_bg)
        .border_r_1()
        .border_color(theme.sidebar_border)
        .flex()
        .flex_col()
        .px(px(if wide { 14. } else { 12. }))
        .py(px(18.));

    let logo_tile = |size: f32, icon_size: f32| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(size))
            .rounded(px(11.))
            .bg(gpui::rgba(0xFFFFFF0F))
            .border_1()
            .border_color(theme.sidebar_border)
            .child(icon(Icon::Logo, icon_size, theme.sidebar_accent))
    };

    let brand = if wide {
        div()
            .flex()
            .items_center()
            .gap(px(11.))
            .px(px(6.))
            .pb(px(24.))
            .child(logo_tile(38.0, 22.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(px(20.))
                            .text_color(theme.sidebar_text)
                            .child(s.app_name),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .line_height(px(14.))
                            .text_color(theme.sidebar_muted)
                            .child(s.tagline),
                    ),
            )
    } else {
        div()
            .flex()
            .justify_center()
            .pb(px(22.))
            .child(logo_tile(40.0, 23.0))
    };
    sidebar = sidebar.child(brand);

    let mut nav = div().flex().flex_col().gap(px(4.));
    for screen in Screen::ALL {
        let active = app.screen == screen;
        let (label, icon_name) = nav_item(screen, s);
        let id = SharedString::from(format!("nav-{screen:?}"));
        let hovered = !active && app.is_hovered(&id);
        let target = active || hovered;
        let tint = if active {
            theme.sidebar_active
        } else {
            theme.sidebar_hover
        };
        let base_color = if active {
            theme.sidebar_accent
        } else {
            theme.sidebar_muted
        };
        let text_base = if active {
            theme.sidebar_text
        } else {
            theme.sidebar_muted
        };
        let id_hover = id.clone();
        let theme_copy = *theme;
        let icon_element = icon(icon_name, 18.0, base_color).with_spring(
            SharedString::from(format!("nav-icon-{screen:?}")),
            hover_spring(hovered),
            move |svg, phase| {
                svg.text_color(lerp_color(base_color, theme_copy.sidebar_text, phase.0))
            },
        );
        let mut item = div()
            .id(id)
            .relative()
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(40.))
            .px(px(if wide { 11. } else { 0. }))
            .rounded(px(10.))
            .justify_start()
            .when(!wide, |this| this.justify_center())
            .text_size(px(TEXT_BODY))
            .font_weight(if active {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .cursor_pointer()
            .on_hover(cx.listener(move |app, is_hovered: &bool, _, cx| {
                app.set_hovered(id_hover.clone(), *is_hovered, cx);
            }))
            .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| app.set_screen(screen, cx)))
            .child(tint_layer(
                SharedString::from(format!("nav-bg-{screen:?}")),
                target,
                10.0,
                tint,
            ));
        if active {
            item = item.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(11.))
                    .bottom(px(11.))
                    .w(px(3.))
                    .rounded_full()
                    .bg(theme.sidebar_accent),
            );
        }
        item = item.child(icon_element);
        if wide {
            item = item.child(
                div()
                    .with_spring(
                        SharedString::from(format!("nav-fg-{screen:?}")),
                        hover_spring(hovered),
                        move |text, phase| {
                            text.text_color(lerp_color(text_base, theme_copy.sidebar_text, phase.0))
                        },
                    )
                    .child(label),
            );
        }
        nav = nav.child(item);
    }
    sidebar = sidebar.child(nav).child(div().flex_1());
    sidebar = sidebar.child(render_sidebar_footer(app, theme, s, wide, cx));
    sidebar
}

fn render_sidebar_footer(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    wide: bool,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let loading = matches!(app.engine, EngineState::Loading { .. });
    let stale = app.engine_ready() && database_is_stale(&app.system);
    let (status_color, status_text, detail) = match &app.engine {
        EngineState::Loading { .. } => (theme.sidebar_muted, app.loading_text(s), None),
        EngineState::Ready(info) => (
            if stale {
                theme.warning
            } else {
                theme.sidebar_accent
            },
            fmt(
                s.signatures_count,
                &[("n", &format_count(info.signatures, app.settings.language))],
            ),
            Some(fmt(s.version_line, &[("version", &info.clamav_version)])),
        ),
        EngineState::Unavailable(_) => (theme.sidebar_danger, s.database_missing.to_string(), None),
    };
    let updating = app.is_updating();
    let update_label = if updating {
        s.updating_button
    } else {
        s.update_button
    };

    if !wide {
        return div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(36.))
                    .rounded(px(10.))
                    .bg(gpui::rgba(0xFFFFFF0A))
                    .border_1()
                    .border_color(theme.sidebar_border)
                    .child(if loading {
                        spinning(
                            "sidebar-rail-status-spinner",
                            Icon::Refresh,
                            15.0,
                            theme.sidebar_muted,
                        )
                    } else {
                        dot(status_color, 8.).into_any_element()
                    }),
            )
            .child(
                div()
                    .id("sidebar-update-rail")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(36.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(theme.sidebar_border)
                    .bg(gpui::rgba(0xFFFFFF12))
                    .text_color(theme.sidebar_text)
                    .when(!updating, |this| {
                        this.cursor_pointer().hover(|style| {
                            style
                                .bg(gpui::rgba(0xFFFFFF20))
                                .border_color(gpui::rgba(0xFFFFFF26))
                                .text_color(theme.sidebar_text)
                        })
                    })
                    .when(updating, |this| this.opacity(0.6))
                    .on_click(cx.listener(|app, _: &ClickEvent, _, cx| {
                        if !app.is_updating() {
                            app.start_update(cx);
                        }
                    }))
                    .child(if updating {
                        spinning(
                            "sidebar-rail-update-spinner",
                            Icon::Refresh,
                            16.0,
                            theme.sidebar_text,
                        )
                    } else {
                        icon(Icon::Refresh, 16.0, theme.sidebar_text).into_any_element()
                    }),
            );
    }

    let status_leading = if loading {
        spinning(
            "sidebar-status-spinner",
            Icon::Refresh,
            13.0,
            theme.sidebar_muted,
        )
    } else {
        dot(status_color, 7.).into_any_element()
    };
    let mut panel = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .p(px(13.))
        .rounded(px(14.))
        .bg(gpui::rgba(0xFFFFFF0A))
        .border_1()
        .border_color(theme.sidebar_border)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(status_leading)
                .child(
                    div()
                        .text_size(px(11.5))
                        .line_height(px(15.))
                        .text_color(theme.sidebar_muted)
                        .child(s.database_label),
                ),
        )
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(18.))
                .text_color(theme.sidebar_text)
                .child(status_text),
        );
    if let Some(detail) = detail {
        panel = panel.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(10.5))
                .line_height(px(14.))
                .text_color(theme.sidebar_muted)
                .child(detail),
        );
    }
    panel = panel.child(
        div()
            .id("sidebar-update")
            .flex()
            .items_center()
            .justify_center()
            .gap(px(7.))
            .h(px(34.))
            .w_full()
            .mt(px(4.))
            .rounded(px(9.))
            .border_1()
            .border_color(theme.sidebar_border)
            .bg(gpui::rgba(0xFFFFFF12))
            .text_color(theme.sidebar_text)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(TEXT_SMALL))
            .when(!updating, |this| {
                this.cursor_pointer().hover(|style| {
                    style
                        .bg(gpui::rgba(0xFFFFFF20))
                        .border_color(gpui::rgba(0xFFFFFF26))
                        .text_color(theme.sidebar_text)
                })
            })
            .when(updating, |this| this.opacity(0.6))
            .on_click(cx.listener(|app, _: &ClickEvent, _, cx| {
                if !app.is_updating() {
                    app.start_update(cx);
                }
            }))
            .child(if updating {
                spinning("sidebar-spinner", Icon::Refresh, 14.0, theme.sidebar_text)
            } else {
                icon(Icon::Refresh, 14.0, theme.sidebar_text).into_any_element()
            })
            .child(update_label),
    );
    panel
}

fn render_bottom_nav(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    cx: &mut Context<RustyClamApp>,
) -> Div {
    let mut bar = div()
        .flex_none()
        .h(px(64.))
        .w_full()
        .bg(theme.sidebar_bg)
        .border_t_1()
        .border_color(theme.sidebar_border)
        .flex()
        .items_center()
        .justify_around()
        .px(px(8.));
    for screen in Screen::ALL {
        let active = app.screen == screen;
        let (label, icon_name) = nav_item(screen, s);
        let id = SharedString::from(format!("bottom-nav-{screen:?}"));
        let hovered = !active && app.is_hovered(&id);
        let target = active || hovered;
        let tint = if active {
            theme.sidebar_active
        } else {
            theme.sidebar_hover
        };
        let color = if active {
            theme.sidebar_accent
        } else {
            theme.sidebar_muted
        };
        let label_color = if active {
            theme.sidebar_accent
        } else {
            theme.sidebar_muted
        };
        let id_hover = id.clone();
        let theme_copy = *theme;
        let icon_element = icon(icon_name, 20.0, color).with_spring(
            SharedString::from(format!("bottom-icon-{screen:?}")),
            hover_spring(hovered),
            move |svg, phase| svg.text_color(lerp_color(color, theme_copy.sidebar_text, phase.0)),
        );
        bar = bar.child(
            div()
                .id(id)
                .relative()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(3.))
                .px(px(14.))
                .py(px(6.))
                .rounded(px(10.))
                .cursor_pointer()
                .on_hover(cx.listener(move |app, is_hovered: &bool, _, cx| {
                    app.set_hovered(id_hover.clone(), *is_hovered, cx);
                }))
                .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| app.set_screen(screen, cx)))
                .child(tint_layer(
                    SharedString::from(format!("bottom-bg-{screen:?}")),
                    target,
                    10.0,
                    tint,
                ))
                .child(icon_element)
                .child(
                    div()
                        .text_size(px(10.5))
                        .line_height(px(13.))
                        .with_spring(
                            SharedString::from(format!("bottom-fg-{screen:?}")),
                            hover_spring(hovered),
                            move |text, phase| {
                                text.text_color(lerp_color(
                                    label_color,
                                    theme_copy.sidebar_text,
                                    phase.0,
                                ))
                            },
                        )
                        .child(label),
                ),
        );
    }
    bar
}

fn render_overlay(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    cx: &mut Context<RustyClamApp>,
) -> Option<AnyElement> {
    if let Some(confirm) = app.confirm.clone() {
        return Some(
            deferred(render_confirm(app, theme, s, &confirm, cx))
                .priority(100)
                .into_any_element(),
        );
    }
    if app.picker.is_some() {
        return Some(
            deferred(render_picker_modal(app, theme, s, cx))
                .priority(100)
                .into_any_element(),
        );
    }
    None
}

fn render_confirm(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    confirm: &ConfirmDialog,
    cx: &mut Context<RustyClamApp>,
) -> Stateful<Div> {
    let (accent, soft, icon_name) = if confirm.danger {
        (theme.danger, theme.danger_soft, Icon::Alert)
    } else {
        (theme.accent, theme.accent_soft, Icon::Restore)
    };
    modal_backdrop(theme, "confirm-backdrop")
        .on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.close_confirm(cx)))
        .child(
            modal_card(theme, 460.0)
                .px(px(24.))
                .py(px(22.))
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(icon_badge(icon_name, 40.0, 20.0, 12.0, accent, soft))
                        .child(
                            div()
                                .text_size(px(TEXT_HEADING))
                                .font_weight(FontWeight::SEMIBOLD)
                                .line_height(px(24.))
                                .text_color(theme.text)
                                .child(confirm.title.clone()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(TEXT_BODY))
                        .text_color(theme.text_muted)
                        .line_height(px(21.))
                        .child(confirm.body.clone()),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .pt(px(8.))
                        .child(
                            button(
                                app,
                                cx,
                                "confirm-cancel",
                                s.cancel,
                                None,
                                theme,
                                ButtonKind::Secondary,
                                ControlSize::Normal,
                                true,
                            )
                            .on_click(
                                cx.listener(|app, _: &ClickEvent, _, cx| app.close_confirm(cx)),
                            ),
                        )
                        .child(
                            button(
                                app,
                                cx,
                                "confirm-ok",
                                confirm.confirm_label.clone(),
                                None,
                                theme,
                                if confirm.danger {
                                    ButtonKind::Danger
                                } else {
                                    ButtonKind::Primary
                                },
                                ControlSize::Normal,
                                true,
                            )
                            .on_click(
                                cx.listener(|app, _: &ClickEvent, _, cx| app.execute_confirm(cx)),
                            ),
                        ),
                ),
        )
}

fn render_picker_modal(
    app: &RustyClamApp,
    theme: &Theme,
    s: &Strings,
    cx: &mut Context<RustyClamApp>,
) -> Stateful<Div> {
    let Some(picker) = &app.picker else {
        return div().id("picker-placeholder");
    };
    let language = app.settings.language;
    let purpose = picker.purpose;
    let current_dir = picker.current_dir.clone();
    let entries = picker.entries.clone();
    let selected = picker.selected_file.clone();
    let error = picker.error.clone();
    let up_enabled = current_dir.parent().is_some();
    let can_confirm = picker.can_confirm();
    let confirm_label = picker_confirm_label(purpose, s);

    let mut card = modal_card(theme, 640.0);
    card = card.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(20.))
            .py(px(16.))
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_size(px(TEXT_HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(24.))
                    .text_color(theme.text)
                    .child(purpose.title(s)),
            )
            .child(
                icon_button(
                    app,
                    cx,
                    "picker-close",
                    Icon::Close,
                    theme,
                    ButtonKind::Ghost,
                    ControlSize::Small,
                    true,
                )
                .on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.close_picker(cx))),
            ),
    );

    let path_bar = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(20.))
        .pt(px(14.))
        .pb(px(10.))
        .child(
            icon_button(
                app,
                cx,
                "picker-up",
                Icon::ArrowUp,
                theme,
                ButtonKind::Secondary,
                ControlSize::Small,
                up_enabled,
            )
            .when(up_enabled, |this| {
                this.on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.picker_go_up(cx)))
            }),
        )
        .child(
            icon_button(
                app,
                cx,
                "picker-home",
                Icon::Home,
                theme,
                ButtonKind::Secondary,
                ControlSize::Small,
                true,
            )
            .on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.picker_go_home(cx))),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .h(px(34.))
                .px(px(11.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(RADIUS_CONTROL))
                .bg(theme.sunken)
                .border_1()
                .border_color(theme.border)
                .child(icon(Icon::Folder, 14.0, theme.accent))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_SMALL))
                        .text_color(theme.text_muted)
                        .child(compact_path(&current_dir, 90)),
                ),
        );
    card = card.child(path_bar);

    let mut list = div()
        .id("picker-list")
        .flex()
        .flex_col()
        .gap(px(2.))
        .overflow_y_scroll()
        .h(px(320.))
        .px(px(10.))
        .pb(px(10.));
    if picker.loading {
        list = list.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .py(px(48.))
                .child(spinning(
                    "picker-spinner",
                    Icon::Refresh,
                    20.0,
                    theme.text_muted,
                )),
        );
    } else if let Some(error) = error {
        list = list.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .py(px(36.))
                .child(icon_badge(
                    Icon::Alert,
                    40.0,
                    19.0,
                    12.0,
                    theme.danger,
                    theme.danger_soft,
                ))
                .child(
                    div()
                        .max_w(px(420.))
                        .text_center()
                        .text_size(px(TEXT_SMALL))
                        .text_color(theme.danger)
                        .line_height(px(18.))
                        .child(fmt(s.picker_error, &[("error", &error)])),
                ),
        );
    } else if entries.is_empty() {
        list = list.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.))
                .py(px(40.))
                .child(icon_badge(
                    Icon::Folder,
                    40.0,
                    19.0,
                    12.0,
                    theme.accent,
                    theme.accent_soft,
                ))
                .child(
                    div()
                        .text_size(px(TEXT_SMALL))
                        .text_color(theme.text_muted)
                        .child(s.picker_empty),
                ),
        );
    } else {
        for (index, entry) in entries.iter().enumerate() {
            let is_dir = entry.is_dir;
            let path = entry.path.clone();
            let is_selected = !is_dir && selected.as_ref() == Some(&entry.path);
            let row_id = SharedString::from(format!("picker-row-{index}"));
            let hovered = app.is_hovered(&row_id);
            let id_hover = row_id.clone();
            let row_icon = if is_dir {
                icon(Icon::Folder, 17.0, theme.accent)
            } else {
                icon(Icon::File, 17.0, theme.text_muted)
            };
            let size_text = entry_size_label(entry, language);
            let mut row = div()
                .id(row_id)
                .relative()
                .flex()
                .items_center()
                .gap(px(10.))
                .h(px(38.))
                .px(px(10.))
                .rounded(px(8.))
                .cursor_pointer()
                .on_hover(cx.listener(move |app, is_hovered: &bool, _, cx| {
                    app.set_hovered(id_hover.clone(), *is_hovered, cx);
                }))
                .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| {
                    if is_dir {
                        app.picker_navigate(path.clone(), cx);
                    } else {
                        app.picker_select(path.clone(), cx);
                    }
                }))
                .child(tint_layer(
                    SharedString::from(format!("picker-bg-{index}")),
                    hovered || is_selected,
                    8.0,
                    theme.accent_soft,
                ))
                .child(row_icon)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(TEXT_BODY))
                        .text_color(theme.text)
                        .when(is_selected, |this| this.font_weight(FontWeight::MEDIUM))
                        .child(entry.name.clone()),
                );
            if !size_text.is_empty() {
                row = row.child(
                    div()
                        .flex_none()
                        .font_family(FONT_MONO)
                        .text_size(px(TEXT_TINY))
                        .text_color(theme.text_faint)
                        .child(size_text),
                );
            }
            if is_dir {
                row = row.child(icon(Icon::ChevronRight, 14.0, theme.text_faint));
            } else if is_selected {
                row = row.child(icon(Icon::Check, 15.0, theme.accent));
            }
            list = list.child(row);
        }
    }
    card = card.child(list);

    let mut confirm_button = button(
        app,
        cx,
        "picker-confirm",
        confirm_label,
        None,
        theme,
        ButtonKind::Primary,
        ControlSize::Normal,
        can_confirm,
    );
    if can_confirm {
        confirm_button = confirm_button
            .on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.picker_confirm(cx)));
    }
    card = card.child(
        div()
            .flex()
            .justify_end()
            .gap(px(8.))
            .px(px(20.))
            .py(px(14.))
            .border_t_1()
            .border_color(theme.border)
            .child(
                button(
                    app,
                    cx,
                    "picker-cancel",
                    s.cancel,
                    None,
                    theme,
                    ButtonKind::Secondary,
                    ControlSize::Normal,
                    true,
                )
                .on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.close_picker(cx))),
            )
            .child(confirm_button),
    );

    modal_backdrop(theme, "picker-backdrop")
        .on_click(cx.listener(|app, _: &ClickEvent, _, cx| app.close_picker(cx)))
        .child(card)
}

fn render_toasts(
    app: &RustyClamApp,
    theme: &Theme,
    layout: Layout,
    cx: &mut Context<RustyClamApp>,
) -> AnyElement {
    let compact = layout.is_compact();
    let mut stack = div()
        .absolute()
        .right(px(if compact { 12. } else { 24. }))
        .bottom(px(if compact { 78. } else { 24. }))
        .flex()
        .flex_col()
        .gap(px(8.))
        .items_end();
    for toast in &app.toasts {
        let id = toast.id;
        stack = stack.child(
            toast_view(
                SharedString::from(format!("toast-{id}")),
                toast.text.clone(),
                toast.kind,
                theme,
            )
            .cursor_pointer()
            .on_click(cx.listener(move |app, _: &ClickEvent, _, cx| app.dismiss_toast(id, cx)))
            .with_animation(
                SharedString::from(format!("toast-in-{id}")),
                Animation::new(StdDuration::from_millis(180)).with_easing(ease_out_quint()),
                |element, delta| element.opacity(delta),
            ),
        );
    }
    deferred(stack).priority(120).into_any_element()
}

pub fn empty_state(
    icon_name: Icon,
    title: &'static str,
    body: &'static str,
    theme: &Theme,
    action: Option<AnyElement>,
) -> Div {
    panel(theme)
        .flex()
        .flex_col()
        .items_center()
        .gap(px(10.))
        .px(px(24.))
        .py(px(40.))
        .child(icon_badge(
            icon_name,
            52.0,
            24.0,
            16.0,
            theme.accent,
            theme.accent_soft,
        ))
        .child(
            div()
                .text_size(px(TEXT_SECTION))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(px(20.))
                .text_color(theme.text)
                .child(title),
        )
        .child(
            div()
                .max_w(px(400.))
                .text_center()
                .text_size(px(TEXT_SMALL))
                .text_color(theme.text_muted)
                .line_height(px(19.))
                .child(body),
        )
        .when_some(action, |this, action| {
            this.child(div().pt(px(6.)).child(action))
        })
}

pub fn event_presentation(
    item: &EventItem,
    s: &Strings,
    theme: &Theme,
) -> (&'static str, String, Rgba, Rgba) {
    match &item.kind {
        EventKind::ScanClean => (
            s.event_type_scan,
            s.event_clean.to_string(),
            theme.accent,
            theme.accent_soft,
        ),
        EventKind::ScanThreats { count } => (
            s.event_type_scan,
            fmt(s.event_threats, &[("n", &count.to_string())]),
            theme.danger,
            theme.danger_soft,
        ),
        EventKind::ScanCompletedWithErrors => (
            s.event_type_scan,
            s.event_scan_completed_with_errors.to_string(),
            theme.warning,
            theme.warning_soft,
        ),
        EventKind::ScanCancelled => (
            s.event_type_scan,
            s.event_cancelled.to_string(),
            theme.warning,
            theme.warning_soft,
        ),
        EventKind::ScanFailed => (
            s.event_type_scan,
            s.event_failed.to_string(),
            theme.danger,
            theme.danger_soft,
        ),
        EventKind::UpdateUpdated => (
            s.event_type_update,
            s.event_updated.to_string(),
            theme.accent,
            theme.accent_soft,
        ),
        EventKind::UpdateUpToDate => (
            s.event_type_update,
            s.event_up_to_date.to_string(),
            theme.accent,
            theme.accent_soft,
        ),
        EventKind::UpdateFailed => (
            s.event_type_update,
            s.event_update_failed.to_string(),
            theme.danger,
            theme.danger_soft,
        ),
        EventKind::Quarantined { name } => (
            s.event_type_quarantine,
            fmt(s.event_quarantined, &[("name", name)]),
            theme.accent,
            theme.accent_soft,
        ),
        EventKind::Restored { name } => (
            s.event_type_quarantine,
            fmt(s.event_restored, &[("name", name)]),
            theme.accent,
            theme.accent_soft,
        ),
        EventKind::Deleted { name } => (
            s.event_type_quarantine,
            fmt(s.event_deleted, &[("name", name)]),
            theme.warning,
            theme.warning_soft,
        ),
        EventKind::RealtimeQuarantined { name } => (
            s.event_type_realtime,
            fmt(s.event_realtime_quarantined, &[("name", name)]),
            theme.danger,
            theme.danger_soft,
        ),
        EventKind::RealtimeFailed { name } => (
            s.event_type_realtime,
            fmt(s.event_realtime_failed, &[("name", name)]),
            theme.danger,
            theme.danger_soft,
        ),
    }
}

pub fn event_time(item: &EventItem) -> String {
    format_short_datetime(&item.at)
}

pub fn screen_title_row<T: IntoElement>(
    title: &'static str,
    subtitle: &'static str,
    theme: &Theme,
    trailing: Option<T>,
) -> Div {
    let mut row = div()
        .flex()
        .items_start()
        .justify_between()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(screen_header(title, subtitle, theme)),
        );
    if let Some(trailing) = trailing {
        row = row.child(div().flex_none().pt(px(2.)).child(trailing));
    }
    row
}
