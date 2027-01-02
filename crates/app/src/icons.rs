use gpui::{
    Animation, AnimationExt as _, AnyElement, IntoElement, Rgba, Svg, Transformation, percentage,
    prelude::*, px, svg,
};
use std::time::Duration as StdDuration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Logo,
    Overview,
    Scan,
    Quarantine,
    History,
    Settings,
    Refresh,
    Folder,
    FolderPlus,
    File,
    Plus,
    Minus,
    Close,
    Check,
    Alert,
    ShieldCheck,
    ArrowUp,
    Home,
    Trash,
    Restore,
    Info,
    Sun,
    Moon,
    Monitor,
    Globe,
    Stop,
    Bell,
    ChevronRight,
}

impl Icon {
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Icon::Logo => include_bytes!("../assets/icons/logo.svg").as_slice(),
            Icon::Overview => include_bytes!("../assets/icons/overview.svg").as_slice(),
            Icon::Scan => include_bytes!("../assets/icons/scan.svg").as_slice(),
            Icon::Quarantine => include_bytes!("../assets/icons/quarantine.svg").as_slice(),
            Icon::History => include_bytes!("../assets/icons/history.svg").as_slice(),
            Icon::Settings => include_bytes!("../assets/icons/settings.svg").as_slice(),
            Icon::Refresh => include_bytes!("../assets/icons/refresh.svg").as_slice(),
            Icon::Folder => include_bytes!("../assets/icons/folder.svg").as_slice(),
            Icon::FolderPlus => include_bytes!("../assets/icons/folder-plus.svg").as_slice(),
            Icon::File => include_bytes!("../assets/icons/file.svg").as_slice(),
            Icon::Plus => include_bytes!("../assets/icons/plus.svg").as_slice(),
            Icon::Minus => include_bytes!("../assets/icons/minus.svg").as_slice(),
            Icon::Close => include_bytes!("../assets/icons/x.svg").as_slice(),
            Icon::Check => include_bytes!("../assets/icons/check.svg").as_slice(),
            Icon::Alert => include_bytes!("../assets/icons/alert.svg").as_slice(),
            Icon::ShieldCheck => include_bytes!("../assets/icons/shield-check.svg").as_slice(),
            Icon::ArrowUp => include_bytes!("../assets/icons/arrow-up.svg").as_slice(),
            Icon::Home => include_bytes!("../assets/icons/home.svg").as_slice(),
            Icon::Trash => include_bytes!("../assets/icons/trash.svg").as_slice(),
            Icon::Restore => include_bytes!("../assets/icons/restore.svg").as_slice(),
            Icon::Info => include_bytes!("../assets/icons/info.svg").as_slice(),
            Icon::Sun => include_bytes!("../assets/icons/sun.svg").as_slice(),
            Icon::Moon => include_bytes!("../assets/icons/moon.svg").as_slice(),
            Icon::Monitor => include_bytes!("../assets/icons/monitor.svg").as_slice(),
            Icon::Globe => include_bytes!("../assets/icons/globe.svg").as_slice(),
            Icon::Stop => include_bytes!("../assets/icons/stop.svg").as_slice(),
            Icon::Bell => include_bytes!("../assets/icons/bell.svg").as_slice(),
            Icon::ChevronRight => include_bytes!("../assets/icons/chevron-right.svg").as_slice(),
        }
    }
}

pub fn icon(icon: Icon, size: f32, color: Rgba) -> Svg {
    svg()
        .data(icon.bytes())
        .size(px(size))
        .flex_none()
        .text_color(color)
}

pub fn spinning(id: &'static str, icon_name: Icon, size: f32, color: Rgba) -> AnyElement {
    icon(icon_name, size, color)
        .with_animation(
            id,
            Animation::new(StdDuration::from_millis(1100)).repeat(),
            |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
        )
        .into_any_element()
}
