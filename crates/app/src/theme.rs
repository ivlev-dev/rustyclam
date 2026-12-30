use gpui::{Rgba, Window, WindowAppearance, rgb, rgba};
use rustyclam_protocol::types::ThemeMode;

pub const FONT_SANS: &str = "IBM Plex Sans";
pub const FONT_MONO: &str = "IBM Plex Mono";

pub const TEXT_DISPLAY: f32 = 30.0;
pub const TEXT_TITLE: f32 = 24.0;
pub const TEXT_SECTION: f32 = 16.0;
pub const TEXT_BODY: f32 = 14.0;
pub const TEXT_SMALL: f32 = 12.5;
pub const TEXT_TINY: f32 = 11.0;

pub const RADIUS_CONTROL: f32 = 8.0;
pub const RADIUS_PANEL: f32 = 14.0;
pub const RADIUS_DIALOG: f32 = 16.0;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub bg: Rgba,
    pub bg_alt: Rgba,
    pub surface: Rgba,
    pub surface_raised: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub text_faint: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub accent_soft: Rgba,
    pub on_accent: Rgba,
    pub danger: Rgba,
    pub danger_hover: Rgba,
    pub danger_soft: Rgba,
    pub warning: Rgba,
    pub warning_soft: Rgba,
    pub success: Rgba,
    pub sidebar_bg: Rgba,
    pub sidebar_text: Rgba,
    pub sidebar_muted: Rgba,
    pub sidebar_active: Rgba,
    pub sidebar_accent: Rgba,
    pub sidebar_danger: Rgba,
    pub sidebar_border: Rgba,
    pub overlay: Rgba,
    pub track: Rgba,
}

pub fn light() -> &'static Theme {
    static THEME: std::sync::OnceLock<Theme> = std::sync::OnceLock::new();
    THEME.get_or_init(|| Theme {
        bg: rgb(0xEDF1EE),
        bg_alt: rgb(0xE6ECE8),
        surface: rgb(0xF8FAF9),
        surface_raised: rgb(0xFFFFFF),
        border: rgb(0xD6DFDB),
        border_strong: rgb(0xBFCBC6),
        text: rgb(0x14211F),
        text_muted: rgb(0x52625E),
        text_faint: rgb(0x7C8B87),
        accent: rgb(0x0F5C63),
        accent_hover: rgb(0x0B4A50),
        accent_soft: rgba(0x0F5C631A),
        on_accent: rgb(0xF5FAF8),
        danger: rgb(0xC63D24),
        danger_hover: rgb(0xA8321C),
        danger_soft: rgba(0xC63D241A),
        warning: rgb(0x9A6710),
        warning_soft: rgba(0xB07A1E24),
        success: rgb(0x2A7F62),
        sidebar_bg: rgb(0x0F3F45),
        sidebar_text: rgb(0xE8F0EE),
        sidebar_muted: rgb(0x9FB8B4),
        sidebar_active: rgba(0xFFFFFF1A),
        sidebar_accent: rgb(0x7FD1CB),
        sidebar_danger: rgb(0xFF9A82),
        sidebar_border: rgba(0xFFFFFF14),
        overlay: rgba(0x0A1414A6),
        track: rgb(0xDCE4E0),
    })
}

pub fn dark() -> &'static Theme {
    static THEME: std::sync::OnceLock<Theme> = std::sync::OnceLock::new();
    THEME.get_or_init(|| Theme {
        bg: rgb(0x0F191B),
        bg_alt: rgb(0x0C1517),
        surface: rgb(0x152428),
        surface_raised: rgb(0x1A2C31),
        border: rgb(0x22383D),
        border_strong: rgb(0x2F4B52),
        text: rgb(0xE4ECE9),
        text_muted: rgb(0x93A8A4),
        text_faint: rgb(0x6C827E),
        accent: rgb(0x4FA8A3),
        accent_hover: rgb(0x63BAB5),
        accent_soft: rgba(0x4FA8A324),
        on_accent: rgb(0x08191B),
        danger: rgb(0xE4694F),
        danger_hover: rgb(0xF07C63),
        danger_soft: rgba(0xE4694F29),
        warning: rgb(0xD3A44A),
        warning_soft: rgba(0xD3A44A29),
        success: rgb(0x4FA88A),
        sidebar_bg: rgb(0x0A2B30),
        sidebar_text: rgb(0xE4F0EE),
        sidebar_muted: rgb(0x8FAFAB),
        sidebar_active: rgba(0xFFFFFF14),
        sidebar_accent: rgb(0x7FD1CB),
        sidebar_danger: rgb(0xF0927B),
        sidebar_border: rgba(0xFFFFFF0F),
        overlay: rgba(0x00000080),
        track: rgb(0x1F3439),
    })
}

pub fn lerp_color(from: Rgba, to: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba {
        r: from.r + (to.r - from.r) * t,
        g: from.g + (to.g - from.g) * t,
        b: from.b + (to.b - from.b) * t,
        a: from.a + (to.a - from.a) * t,
    }
}

pub fn resolve(mode: ThemeMode, window: Option<&Window>) -> &'static Theme {
    match mode {
        ThemeMode::Light => light(),
        ThemeMode::Dark => dark(),
        ThemeMode::System => {
            let is_dark = matches!(
                window.map(Window::appearance),
                Some(WindowAppearance::Dark) | Some(WindowAppearance::VibrantDark)
            );
            if is_dark { dark() } else { light() }
        }
    }
}
