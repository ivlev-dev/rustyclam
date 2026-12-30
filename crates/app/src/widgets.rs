use crate::app::RustyClamApp;
use crate::icons::{Icon, icon};
use crate::theme::*;
use gpui::{
    ClickEvent, Context, Div, ElementId, FontWeight, Rgba, SharedString, Stateful, Window, div,
    prelude::*, px,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerGhost,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ControlSize {
    Normal,
    Small,
}

struct ButtonPalette {
    bg: Rgba,
    bg_hover: Rgba,
    fg: Rgba,
    fg_hover: Rgba,
    border: Rgba,
}

fn palette(theme: &Theme, kind: ButtonKind) -> ButtonPalette {
    match kind {
        ButtonKind::Primary => ButtonPalette {
            bg: theme.accent,
            bg_hover: theme.accent_hover,
            fg: theme.on_accent,
            fg_hover: theme.on_accent,
            border: theme.accent,
        },
        ButtonKind::Secondary => ButtonPalette {
            bg: theme.surface_raised,
            bg_hover: theme.bg_alt,
            fg: theme.text,
            fg_hover: theme.text,
            border: theme.border_strong,
        },
        ButtonKind::Ghost => ButtonPalette {
            bg: gpui::rgba(0x00000000),
            bg_hover: theme.accent_soft,
            fg: theme.text_muted,
            fg_hover: theme.text,
            border: gpui::rgba(0x00000000),
        },
        ButtonKind::Danger => ButtonPalette {
            bg: theme.danger,
            bg_hover: theme.danger_hover,
            fg: theme.on_accent,
            fg_hover: theme.on_accent,
            border: theme.danger,
        },
        ButtonKind::DangerGhost => ButtonPalette {
            bg: gpui::rgba(0x00000000),
            bg_hover: theme.danger_soft,
            fg: theme.danger,
            fg_hover: theme.danger_hover,
            border: gpui::rgba(0x00000000),
        },
    }
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon_name: Option<Icon>,
    theme: &Theme,
    kind: ButtonKind,
    size: ControlSize,
    enabled: bool,
) -> Stateful<Div> {
    let colors = palette(theme, kind);
    let label: SharedString = label.into();
    let (height, padding, font_size, icon_size) = match size {
        ControlSize::Normal => (38.0, 16.0, TEXT_BODY, 16.0),
        ControlSize::Small => (32.0, 12.0, TEXT_SMALL, 14.0),
    };
    let mut element = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .h(px(height))
        .px(px(padding))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .font_family(FONT_SANS)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(font_size))
        .text_color(colors.fg)
        .when(enabled, |this| {
            this.cursor_pointer().hover(move |style| {
                style
                    .bg(colors.bg_hover)
                    .border_color(colors.bg_hover)
                    .text_color(colors.fg_hover)
            })
        })
        .when(!enabled, |this| this.opacity(0.45));
    if let Some(icon_name) = icon_name {
        element = element.child(icon(icon_name, icon_size, colors.fg));
    }
    element.child(label)
}

pub fn icon_button(
    id: impl Into<ElementId>,
    icon_name: Icon,
    theme: &Theme,
    kind: ButtonKind,
    size: ControlSize,
    enabled: bool,
) -> Stateful<Div> {
    let colors = palette(theme, kind);
    let side = match size {
        ControlSize::Normal => 38.0,
        ControlSize::Small => 32.0,
    };
    let icon_size = match size {
        ControlSize::Normal => 17.0,
        ControlSize::Small => 15.0,
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(side))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(colors.border)
        .bg(colors.bg)
        .text_color(colors.fg)
        .when(enabled, |this| {
            this.cursor_pointer().hover(move |style| {
                style
                    .bg(colors.bg_hover)
                    .border_color(colors.bg_hover)
                    .text_color(colors.fg_hover)
            })
        })
        .when(!enabled, |this| this.opacity(0.45))
        .child(icon(icon_name, icon_size, colors.fg))
}

pub fn pill(label: impl Into<SharedString>, fg: Rgba, bg: Rgba, dot: bool) -> Div {
    let label: SharedString = label.into();
    let mut element = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(22.))
        .px(px(8.))
        .rounded_full()
        .bg(bg)
        .text_color(fg)
        .font_family(FONT_SANS)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(TEXT_TINY));
    if dot {
        element = element.child(div().size(px(6.)).rounded_full().bg(fg));
    }
    element.child(label)
}

pub fn dot(color: Rgba, size: f32) -> Div {
    div().size(px(size)).rounded_full().bg(color).flex_none()
}

pub fn toggle(id: impl Into<ElementId>, checked: bool, theme: &Theme, enabled: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .flex_none()
        .w(px(40.))
        .h(px(22.))
        .px(px(3.))
        .rounded_full()
        .bg(if checked { theme.accent } else { theme.track })
        .border_1()
        .border_color(if checked { theme.accent } else { theme.border_strong })
        .justify_start()
        .when(checked, |this| this.justify_end())
        .when(enabled, |this| this.cursor_pointer())
        .when(!enabled, |this| this.opacity(0.45))
        .child(
            div()
                .size(px(14.))
                .rounded_full()
                .bg(if checked { theme.on_accent } else { theme.surface_raised }),
        )
}

#[derive(Clone, Copy)]
pub struct Segment<T> {
    pub value: T,
    pub label: &'static str,
    pub icon: Option<Icon>,
}

pub fn segmented<T: Copy + PartialEq + 'static>(
    id_prefix: &'static str,
    segments: &[Segment<T>],
    selected: T,
    theme: &Theme,
    cx: &mut Context<RustyClamApp>,
    on_select: fn(&mut RustyClamApp, T, &mut Window, &mut Context<RustyClamApp>),
) -> Div {
    let mut container = div()
        .flex()
        .items_center()
        .gap(px(2.))
        .p(px(3.))
        .rounded(px(10.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.bg_alt);
    for (index, segment) in segments.iter().enumerate() {
        let value = segment.value;
        let is_active = value == selected;
        let mut item = div()
            .id(SharedString::from(format!("{id_prefix}-{index}")))
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(30.))
            .px(px(12.))
            .rounded(px(7.))
            .font_family(FONT_SANS)
            .font_weight(if is_active {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .text_size(px(TEXT_SMALL))
            .text_color(if is_active { theme.text } else { theme.text_muted })
            .when(is_active, |this| this.bg(theme.surface_raised).shadow_xs())
            .when(!is_active, |this| {
                this.cursor_pointer().hover(|style| style.bg(theme.accent_soft).text_color(theme.text))
            })
            .on_click(cx.listener(move |app, _: &ClickEvent, window, cx| {
                on_select(app, value, window, cx);
            }));
        if let Some(icon_name) = segment.icon {
            item = item.child(icon(icon_name, 14.0, if is_active { theme.text } else { theme.text_muted }));
        }
        container = container.child(item.child(segment.label));
    }
    container
}

pub fn screen_header(title: impl Into<SharedString>, subtitle: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_size(px(TEXT_TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .line_height(px(30.))
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(680.))
                .text_size(px(TEXT_BODY))
                .text_color(theme.text_muted)
                .line_height(px(20.))
                .child(subtitle.into()),
        )
}

pub fn section_label(title: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_size(px(TEXT_SECTION))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
        .child(title.into())
}

pub fn divider(theme: &Theme) -> Div {
    div().w_full().h(px(1.)).bg(theme.border)
}

pub fn panel(theme: &Theme) -> Div {
    div()
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .rounded(px(RADIUS_PANEL))
}

pub fn modal_backdrop(theme: &Theme, id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .right(px(0.))
        .bottom(px(0.))
        .occlude()
        .bg(theme.overlay)
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
}

pub fn modal_card(theme: &Theme, width: f32) -> Stateful<Div> {
    div()
        .id("modal-card")
        .w(px(width))
        .max_w_full()
        .max_h_full()
        .flex()
        .flex_col()
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.border)
        .rounded(px(RADIUS_DIALOG))
        .shadow_lg()
        .overflow_hidden()
        .on_click(|_, _, cx| cx.stop_propagation())
}

pub fn stat_block(label: impl Into<SharedString>, value: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_w(px(96.))
        .child(
            div()
                .font_family(FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(20.))
                .text_color(theme.text)
                .line_height(px(24.))
                .child(value.into()),
        )
        .child(
            div()
                .text_size(px(TEXT_TINY))
                .text_color(theme.text_faint)
                .child(label.into()),
        )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
}

pub fn toast_view(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    kind: ToastKind,
    theme: &Theme,
) -> Stateful<Div> {
    let (accent, icon_name) = match kind {
        ToastKind::Success => (theme.success, Icon::Check),
        ToastKind::Error => (theme.danger, Icon::Alert),
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.))
        .max_w(px(420.))
        .px(px(14.))
        .py(px(10.))
        .rounded(px(10.))
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.border)
        .shadow_lg()
        .child(icon(icon_name, 16.0, accent))
        .child(
            div()
                .min_w(px(0.))
                .text_size(px(TEXT_SMALL))
                .text_color(theme.text)
                .line_height(px(18.))
                .child(text.into()),
        )
}
