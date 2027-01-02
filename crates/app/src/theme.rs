use gpui::{Rgba, Window, WindowAppearance, rgb, rgba};
use rustyclam_protocol::types::ThemeMode;

pub const FONT_SANS: &str = "IBM Plex Sans";
pub const FONT_MONO: &str = "IBM Plex Mono";

pub const TEXT_DISPLAY: f32 = 32.0;
pub const TEXT_TITLE: f32 = 24.0;
pub const TEXT_HEADING: f32 = 18.0;
pub const TEXT_SECTION: f32 = 15.0;
pub const TEXT_BODY: f32 = 14.0;
pub const TEXT_SMALL: f32 = 12.5;
pub const TEXT_TINY: f32 = 11.0;
pub const TEXT_STAT: f32 = 22.0;

pub const RADIUS_CONTROL: f32 = 9.0;
pub const RADIUS_ROW: f32 = 10.0;
pub const RADIUS_PANEL: f32 = 16.0;
pub const RADIUS_DIALOG: f32 = 16.0;

/// "Sea salt / night watch" palette.
///
/// Light mode reads like cool sea-salt paper with deep harbor-teal ink; dark
/// mode is the night watch: deep water surfaces with a brighter sea-glass
/// accent. The sidebar stays dark teal in both themes.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub bg: Rgba,
    pub surface: Rgba,
    pub surface_raised: Rgba,
    pub sunken: Rgba,
    pub hover: Rgba,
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
    pub success_soft: Rgba,
    pub sidebar_bg: Rgba,
    pub sidebar_text: Rgba,
    pub sidebar_muted: Rgba,
    pub sidebar_active: Rgba,
    pub sidebar_hover: Rgba,
    pub sidebar_accent: Rgba,
    pub sidebar_danger: Rgba,
    pub sidebar_border: Rgba,
    pub overlay: Rgba,
    pub track: Rgba,
    /// Off-state toggle knob.
    pub knob: Rgba,
}

pub fn light() -> &'static Theme {
    static THEME: std::sync::OnceLock<Theme> = std::sync::OnceLock::new();
    THEME.get_or_init(|| Theme {
        bg: rgb(0xEDF2EF),
        surface: rgb(0xF8FAF9),
        surface_raised: rgb(0xFFFFFF),
        sunken: rgb(0xE8EFEB),
        hover: rgba(0x0E5A6112),
        border: rgb(0xD5DFDA),
        border_strong: rgb(0xB9C8C2),
        text: rgb(0x12201E),
        text_muted: rgb(0x4F605C),
        text_faint: rgb(0x5F726D),
        accent: rgb(0x0E5A61),
        accent_hover: rgb(0x0A484E),
        accent_soft: rgba(0x0E5A611C),
        on_accent: rgb(0xF4FAF8),
        danger: rgb(0xBC3A22),
        danger_hover: rgb(0x9E2D18),
        danger_soft: rgba(0xBC3A221C),
        warning: rgb(0x8F5E0B),
        warning_soft: rgba(0xB07A1E24),
        success: rgb(0x236F55),
        success_soft: rgba(0x236F551A),
        sidebar_bg: rgb(0x0C363C),
        sidebar_text: rgb(0xEAF2F0),
        sidebar_muted: rgb(0x9DB7B3),
        sidebar_active: rgba(0xFFFFFF1C),
        sidebar_hover: rgba(0xFFFFFF0F),
        sidebar_accent: rgb(0x86D6CF),
        sidebar_danger: rgb(0xFF9B84),
        sidebar_border: rgba(0xFFFFFF14),
        overlay: rgba(0x081414A6),
        track: rgb(0xD7E1DC),
        knob: rgb(0xFFFFFF),
    })
}

pub fn dark() -> &'static Theme {
    static THEME: std::sync::OnceLock<Theme> = std::sync::OnceLock::new();
    THEME.get_or_init(|| Theme {
        bg: rgb(0x0C1719),
        surface: rgb(0x122226),
        surface_raised: rgb(0x172C31),
        sunken: rgb(0x0E1C1F),
        hover: rgba(0x7FD1CB12),
        border: rgb(0x20383E),
        border_strong: rgb(0x2E4C54),
        text: rgb(0xE6EFEC),
        text_muted: rgb(0x95ABA7),
        text_faint: rgb(0x7C938F),
        accent: rgb(0x55AEA9),
        accent_hover: rgb(0x6BC3BE),
        accent_soft: rgba(0x55AEA924),
        on_accent: rgb(0x06181A),
        danger: rgb(0xEC765C),
        danger_hover: rgb(0xF58C76),
        danger_soft: rgba(0xEC765C24),
        warning: rgb(0xD6A84F),
        warning_soft: rgba(0xD6A84F24),
        success: rgb(0x5FB597),
        success_soft: rgba(0x5FB59724),
        sidebar_bg: rgb(0x08272C),
        sidebar_text: rgb(0xE6F1EF),
        sidebar_muted: rgb(0x8EACA8),
        sidebar_active: rgba(0xFFFFFF17),
        sidebar_hover: rgba(0xFFFFFF0D),
        sidebar_accent: rgb(0x86D6CF),
        sidebar_danger: rgb(0xF59A84),
        sidebar_border: rgba(0xFFFFFF10),
        overlay: rgba(0x00000099),
        track: rgb(0x1D3338),
        knob: rgb(0xD7E4E1),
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
