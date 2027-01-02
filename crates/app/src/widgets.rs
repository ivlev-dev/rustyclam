use crate::app::RustyClamApp;
use crate::icons::{Icon, icon};
use crate::theme::*;
use gpui::{
    AnimationExt as _, ClickEvent, Context, Div, ElementId, FontWeight, Rgba, SharedString,
    SpringAnimation, SpringConfig, Stateful, Window, div, prelude::*, px,
};

const HOVER_STIFFNESS: f32 = 460.0;
const HOVER_DAMPING: f32 = 46.0;

/// Toggle geometry. Track is 44×24, knob is 18×18 and sits exactly centered
/// vertically (3px above and below); horizontally it travels from 3px to 23px.
pub const TOGGLE_WIDTH: f32 = 44.0;
pub const TOGGLE_HEIGHT: f32 = 24.0;
pub const TOGGLE_KNOB: f32 = 18.0;
pub const TOGGLE_PAD: f32 = 3.0;
pub const TOGGLE_KNOB_TOP: f32 = (TOGGLE_HEIGHT - TOGGLE_KNOB) / 2.0;
pub const TOGGLE_KNOB_OFF_LEFT: f32 = TOGGLE_PAD;
pub const TOGGLE_KNOB_ON_LEFT: f32 = TOGGLE_WIDTH - TOGGLE_KNOB - TOGGLE_PAD;
pub const TOGGLE_TRAVEL: f32 = TOGGLE_KNOB_ON_LEFT - TOGGLE_KNOB_OFF_LEFT;

/// Slightly overdamped (ζ ≈ 1.1) so the track color settles without overshoot.
pub const TOGGLE_TRACK_SPRING: SpringConfig = SpringConfig::new(480.0, 48.0, 1.0);
/// Slightly overdamped (ζ ≈ 1.14) so the knob slides without bouncing.
pub const TOGGLE_KNOB_SPRING: SpringConfig = SpringConfig::new(520.0, 52.0, 1.0);

pub fn hover_spring(hovered: bool) -> SpringAnimation<bool> {
    SpringAnimation::new(SpringConfig::new(HOVER_STIFFNESS, HOVER_DAMPING, 1.0))
        .to(hovered)
        .with_epsilon(0.004)
}

/// Absolute full-size tint layer animated with the shared hover spring.
pub fn tint_layer(
    id: impl Into<SharedString>,
    active: bool,
    radius: f32,
    color: Rgba,
) -> impl IntoElement {
    let id: SharedString = id.into();
    let base = gpui::rgba(0x00000000);
    div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .right(px(0.))
        .bottom(px(0.))
        .rounded(px(radius))
        .with_spring(
            SharedString::from(format!("tint-{id}")),
            hover_spring(active),
            move |layer, phase| {
                let t = phase.0.clamp(0.0, 1.0);
                layer.bg(lerp_color(base, color, t))
            },
        )
}

pub fn icon_badge(
    icon_name: Icon,
    tile: f32,
    icon_size: f32,
    radius: f32,
    fg: Rgba,
    bg: Rgba,
) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(tile))
        .rounded(px(radius))
        .bg(bg)
        .child(icon(icon_name, icon_size, fg))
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
            bg_hover: theme.hover,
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

#[allow(clippy::too_many_arguments)]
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
            move |svg, phase| svg.text_color(lerp_color(colors.fg, colors.fg_hover, phase.0)),
        );
        element = element.child(icon_element);
    }
    element.child(
        div()
            .with_spring(
                SharedString::from(format!("fg-{id}")),
                hover_spring(hovered),
                move |text, phase| text.text_color(lerp_color(colors.fg, colors.fg_hover, phase.0)),
            )
            .child(label),
    )
}

#[allow(clippy::too_many_arguments)]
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
        move |svg, phase| svg.text_color(lerp_color(colors.fg, colors.fg_hover, phase.0)),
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
        .text_size(px(TEXT_TINY))
        .line_height(px(15.));
    if dot {
        element = element.child(div().size(px(6.)).rounded_full().bg(fg));
    }
    element.child(label)
}

pub fn dot(color: Rgba, size: f32) -> Div {
    div().size(px(size)).rounded_full().bg(color).flex_none()
}

pub fn toggle(
    id: impl Into<SharedString>,
    checked: bool,
    theme: &Theme,
    enabled: bool,
) -> Stateful<Div> {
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
            SpringAnimation::new(TOGGLE_TRACK_SPRING)
                .to(checked)
                .with_epsilon(0.004),
            move |layer, phase| {
                let t = phase.0.clamp(0.0, 1.0);
                layer
                    .bg(lerp_color(theme.track, theme.accent, t))
                    .border_color(lerp_color(theme.border_strong, theme.accent, t))
            },
        );
    let knob_left = if checked {
        px(TOGGLE_KNOB_ON_LEFT)
    } else {
        px(TOGGLE_KNOB_OFF_LEFT)
    };
    let knob = div()
        .absolute()
        .top(px(TOGGLE_KNOB_TOP))
        .size(px(TOGGLE_KNOB))
        .rounded_full()
        .border_1()
        .shadow_xs()
        .with_spring(
            SharedString::from(format!("knob-{id}")),
            SpringAnimation::new(TOGGLE_KNOB_SPRING)
                .to(knob_left)
                .with_epsilon(0.1),
            move |el, left| {
                let t = ((left.as_f32() - TOGGLE_KNOB_OFF_LEFT) / TOGGLE_TRAVEL).clamp(0.0, 1.0);
                el.left(left)
                    .bg(lerp_color(theme.knob, theme.on_accent, t))
                    .border_color(lerp_color(theme.border_strong, theme.accent, t))
            },
        );
    div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(TOGGLE_WIDTH))
        .h(px(TOGGLE_HEIGHT))
        .rounded_full()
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
        .bg(theme.sunken);
    for (index, segment) in segments.iter().enumerate() {
        let value = segment.value;
        let is_active = value == selected;
        let id = SharedString::from(format!("{id_prefix}-{index}"));
        let hovered = !is_active && app.is_hovered(&id);
        let fg = if is_active {
            theme.text
        } else {
            theme.text_muted
        };
        let icon_fg = if is_active {
            theme.accent
        } else {
            theme.text_muted
        };
        let fg_hover = theme.text;
        let background = div()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .right(px(0.))
            .bottom(px(0.))
            .rounded(px(8.))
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
            .rounded(px(8.))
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
            item = item.child(icon(icon_name, 14.0, icon_fg).with_spring(
                SharedString::from(format!("seg-icon-{id}")),
                hover_spring(hovered),
                move |svg, phase| svg.text_color(lerp_color(icon_fg, fg_hover, phase.0)),
            ));
        }
        item = item.child(
            div()
                .with_spring(
                    SharedString::from(format!("seg-fg-{id}")),
                    hover_spring(hovered),
                    move |text, phase| text.text_color(lerp_color(fg, fg_hover, phase.0)),
                )
                .child(segment.label),
        );
        container = container.child(item);
    }
    container
}

pub fn screen_header(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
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
                .max_w(px(700.))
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
        .line_height(px(20.))
        .child(title.into())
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
    let (accent, soft, icon_name) = match kind {
        ToastKind::Success => (theme.success, theme.success_soft, Icon::Check),
        ToastKind::Error => (theme.danger, theme.danger_soft, Icon::Alert),
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.))
        .max_w(px(420.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(12.))
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.border)
        .shadow_lg()
        .child(icon_badge(icon_name, 28.0, 15.0, 8.0, accent, soft))
        .child(
            div()
                .min_w(px(0.))
                .text_size(px(TEXT_SMALL))
                .text_color(theme.text)
                .line_height(px(18.))
                .child(text.into()),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_overdamped(config: SpringConfig) {
        let (_, damping_ratio) = config.canonical();
        assert!(
            damping_ratio >= 1.0,
            "spring must not overshoot, damping ratio was {damping_ratio}"
        );
        assert!(
            damping_ratio <= 1.35,
            "spring should stay responsive, damping ratio was {damping_ratio}"
        );
    }

    #[test]
    fn toggle_geometry_is_centered_and_inside_track() {
        assert_eq!((TOGGLE_WIDTH, TOGGLE_HEIGHT), (44.0, 24.0));
        assert_eq!((TOGGLE_KNOB, TOGGLE_PAD), (18.0, 3.0));
        assert_eq!(TOGGLE_KNOB_TOP, 3.0);
        assert_eq!(TOGGLE_HEIGHT - TOGGLE_KNOB - TOGGLE_KNOB_TOP, 3.0);
        assert_eq!(TOGGLE_KNOB_OFF_LEFT, 3.0);
        assert_eq!(TOGGLE_KNOB_ON_LEFT, 23.0);
        assert_eq!(TOGGLE_KNOB_ON_LEFT + TOGGLE_KNOB + TOGGLE_PAD, TOGGLE_WIDTH);
        assert_eq!(TOGGLE_TRAVEL, 20.0);
        assert_eq!(
            TOGGLE_KNOB_OFF_LEFT,
            TOGGLE_WIDTH - TOGGLE_KNOB - TOGGLE_KNOB_ON_LEFT
        );
    }

    #[test]
    fn toggle_springs_are_slightly_overdamped() {
        assert_overdamped(TOGGLE_TRACK_SPRING);
        assert_overdamped(TOGGLE_KNOB_SPRING);
        assert_overdamped(SpringConfig::new(HOVER_STIFFNESS, HOVER_DAMPING, 1.0));
    }

    #[test]
    fn toggle_knob_never_leaves_track_at_spring_extremes() {
        for left in [TOGGLE_KNOB_OFF_LEFT, TOGGLE_KNOB_ON_LEFT] {
            assert!(left >= TOGGLE_PAD);
            assert!(left + TOGGLE_KNOB <= TOGGLE_WIDTH - TOGGLE_PAD);
        }
    }
}
