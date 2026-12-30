use crate::app::RustyClamApp;
use crate::icons::{Icon, icon};
use crate::theme::*;
use gpui::{
    AnimationExt as _, ClickEvent, Context, Div, ElementId, FontWeight, Rgba, SharedString,
    SpringAnimation, SpringConfig, Stateful, Window, div, prelude::*, px,
};

const HOVER_STIFFNESS: f32 = 420.0;
const HOVER_DAMPING: f32 = 40.0;

pub fn hover_spring(hovered: bool) -> SpringAnimation<bool> {
    SpringAnimation::new(SpringConfig::new(HOVER_STIFFNESS, HOVER_DAMPING, 1.0))
        .to(hovered)
        .with_epsilon(0.004)
}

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
    border_hover: Rgba,
}

fn palette(theme: &Theme, kind: ButtonKind) -> ButtonPalette {
    let transparent = gpui::rgba(0x00000000);
    match kind {
        ButtonKind::Primary => ButtonPalette {
            bg: theme.accent,
            bg_hover: theme.accent_hover,
            fg: theme.on_accent,
            fg_hover: theme.on_accent,
            border: theme.accent,
            border_hover: theme.accent_hover,
        },
        ButtonKind::Secondary => ButtonPalette {
            bg: theme.surface_raised,
            bg_hover: theme.bg_alt,
            fg: theme.text,
            fg_hover: theme.text,
            border: theme.border_strong,
            border_hover: theme.border_strong,
        },
        ButtonKind::Ghost => ButtonPalette {
            bg: transparent,
            bg_hover: theme.accent_soft,
            fg: theme.text_muted,
            fg_hover: theme.text,
            border: transparent,
            border_hover: transparent,
        },
        ButtonKind::Danger => ButtonPalette {
            bg: theme.danger,
            bg_hover: theme.danger_hover,
            fg: theme.on_accent,
            fg_hover: theme.on_accent,
            border: theme.danger,
            border_hover: theme.danger_hover,
        },
        ButtonKind::DangerGhost => ButtonPalette {
            bg: transparent,
            bg_hover: theme.danger_soft,
            fg: theme.danger,
            fg_hover: theme.danger_hover,
            border: transparent,
            border_hover: transparent,
        },
    }
}

pub fn button(
    app: &RustyClamApp,
    cx: &mut Context<RustyClamApp>,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon_name: Option<Icon>,
    theme: &Theme,
    kind: ButtonKind,
    size: ControlSize,
    enabled: bool,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    let colors = palette(theme, kind);
    let hovered = enabled && app.is_hovered(&id);
    let (height, padding, font_size, icon_size) = match size {
        ControlSize::Normal => (38.0, 16.0, TEXT_BODY, 16.0),
        ControlSize::Small => (32.0, 12.0, TEXT_SMALL, 14.0),
    };
    let layer = div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .right(px(0.))
        .bottom(px(0.))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .with_spring(
            SharedString::from(format!("bg-{id}")),
            hover_spring(hovered),
            move |layer, phase| {
                let t = phase.0.clamp(0.0, 1.0);
                layer
                    .bg(lerp_color(colors.bg, colors.bg_hover, t))
                    .border_color(lerp_color(colors.border, colors.border_hover, t))
            },
        );
    let id_hover = id.clone();
    let mut element = div()
        .id(id.clone())
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .h(px(height))
        .px(px(padding))
        .rounded(px(RADIUS_CONTROL))
        .font_family(FONT_SANS)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(font_size))
        .on_hover(cx.listener(move |app, is_hovered: &bool, _, cx| {
            app.set_hovered(id_hover.clone(), *is_hovered, cx);
        }))
        .when(enabled, |this| this.cursor_pointer())
        .when(!enabled, |this| this.opacity(0.45))
        .child(layer);
    if let Some(icon_name) = icon_name {
        let icon_element = icon(icon_name, icon_size, colors.fg).with_spring(
            SharedString::from(format!("icon-{id}")),
            hover_spring(hovered),
            move |svg, phase| {
                svg.text_color(lerp_color(colors.fg, colors.fg_hover, phase.0))
            },
        );
        element = element.child(icon_element);
    }
    element.child(
        div()
            .with_spring(
                SharedString::from(format!("fg-{id}")),
                hover_spring(hovered),
                move |text, phase| {
                    text.text_color(lerp_color(colors.fg, colors.fg_hover, phase.0))
                },
            )
            .child(label),
    )
}

pub fn icon_button(
    app: &RustyClamApp,
    cx: &mut Context<RustyClamApp>,
    id: impl Into<SharedString>,
    icon_name: Icon,
    theme: &Theme,
    kind: ButtonKind,
    size: ControlSize,
    enabled: bool,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let colors = palette(theme, kind);
    let hovered = enabled && app.is_hovered(&id);
    let side = match size {
        ControlSize::Normal => 38.0,
        ControlSize::Small => 32.0,
    };
    let icon_size = match size {
        ControlSize::Normal => 17.0,
        ControlSize::Small => 15.0,
    };
    let layer = div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .right(px(0.))
        .bottom(px(0.))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .with_spring(
            SharedString::from(format!("bg-{id}")),
            hover_spring(hovered),
            move |layer, phase| {
                let t = phase.0.clamp(0.0, 1.0);
                layer
                    .bg(lerp_color(colors.bg, colors.bg_hover, t))
                    .border_color(lerp_color(colors.border, colors.border_hover, t))
            },
        );
    let icon_element = icon(icon_name, icon_size, colors.fg).with_spring(
        SharedString::from(format!("icon-{id}")),
        hover_spring(hovered),
        move |svg, phase| {
            svg.text_color(lerp_color(colors.fg, colors.fg_hover, phase.0))
        },
    );
    let id_hover = id.clone();
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(side))
        .rounded(px(RADIUS_CONTROL))
        .on_hover(cx.listener(move |app, is_hovered: &bool, _, cx| {
            app.set_hovered(id_hover.clone(), *is_hovered, cx);
        }))
        .when(enabled, |this| this.cursor_pointer())
        .when(!enabled, |this| this.opacity(0.45))
        .child(layer)
        .child(icon_element)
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

pub fn toggle(id: impl Into<SharedString>, checked: bool, theme: &Theme, enabled: bool) -> Stateful<Div> {
    let id: SharedString = id.into();
    let theme = *theme;
    let track = div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .right(px(0.))
        .bottom(px(0.))
        .rounded_full()
        .border_1()
        .with_spring(
            SharedString::from(format!("track-{id}")),
            SpringAnimation::new(SpringConfig::new(360.0, 38.0, 1.0))
                .to(checked)
                .with_epsilon(0.004),
            move |layer, phase| {
                let t = phase.0.clamp(0.0, 1.0);
                layer
                    .bg(lerp_color(theme.track, theme.accent, t))
                    .border_color(lerp_color(theme.border_strong, theme.accent, t))
            },
        );
    let knob_left = if checked { px(23.) } else { px(3.) };
    let knob = div()
        .absolute()
        .top(px(3.))
        .size(px(14.))
        .rounded_full()
        .with_spring(
            SharedString::from(format!("knob-{id}")),
            SpringAnimation::new(SpringConfig::new(420.0, 38.0, 1.0))
                .to(knob_left)
                .with_epsilon(0.4),
            move |el, left| {
                let t = ((left.as_f32() - 3.0) / 20.0).clamp(0.0, 1.0);
                el.left(left)
                    .bg(lerp_color(theme.surface_raised, theme.on_accent, t))
            },
        );
    div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(40.))
        .h(px(22.))
        .when(enabled, |this| this.cursor_pointer())
        .when(!enabled, |this| this.opacity(0.45))
        .child(track)
        .child(knob)
}

#[derive(Clone, Copy)]
pub struct Segment<T> {
    pub value: T,
    pub label: &'static str,
    pub icon: Option<Icon>,
}

pub fn segmented<T: Copy + PartialEq + 'static>(
    app: &RustyClamApp,
    cx: &mut Context<RustyClamApp>,
    id_prefix: &'static str,
    segments: &[Segment<T>],
    selected: T,
    theme: &Theme,
    on_select: fn(&mut RustyClamApp, T, &mut Window, &mut Context<RustyClamApp>),
) -> Div {
    let theme = *theme;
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
        let id = SharedString::from(format!("{id_prefix}-{index}"));
        let hovered = !is_active && app.is_hovered(&id);
        let fg = if is_active { theme.text } else { theme.text_muted };
        let fg_hover = theme.text;
        let background = div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .right(px(0.))
            .bottom(px(0.))
            .rounded(px(7.))
            .with_spring(
                SharedString::from(format!("seg-bg-{id}")),
                hover_spring(hovered),
                move |layer, phase| {
                    let t = phase.0.clamp(0.0, 1.0);
                    layer.bg(lerp_color(gpui::rgba(0x00000000), theme.accent_soft, t))
                },
            );
        let id_hover = id.clone();
        let mut item = div()
            .id(id.clone())
            .relative()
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
            .text_color(fg)
            .when(is_active, |this| this.bg(theme.surface_raised).shadow_xs())
            .when(!is_active, |this| this.cursor_pointer())
            .on_hover(cx.listener(move |app, is_hovered: &bool, _, cx| {
                app.set_hovered(id_hover.clone(), *is_hovered, cx);
            }))
            .on_click(cx.listener(move |app, _: &ClickEvent, window, cx| {
                on_select(app, value, window, cx);
            }))
            .child(background);
        if let Some(icon_name) = segment.icon {
            item = item.child(icon(icon_name, 14.0, fg).with_spring(
                SharedString::from(format!("seg-icon-{id}")),
                hover_spring(hovered),
                move |svg, phase| {
                    svg.text_color(lerp_color(fg, fg_hover, phase.0))
                },
            ));
        }
        item = item.child(
            div()
                .with_spring(
                    SharedString::from(format!("seg-fg-{id}")),
                    hover_spring(hovered),
                    move |text, phase| {
                        text.text_color(lerp_color(fg, fg_hover, phase.0))
                    },
                )
                .child(segment.label),
        );
        container = container.child(item);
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
