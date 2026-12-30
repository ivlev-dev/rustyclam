mod app;
mod format;
mod gauge;
mod i18n;
mod icons;
mod picker;
mod theme;
mod views;
mod widgets;

use app::RustyClamApp;
use gpui::{
    App, AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use gpui_platform::application;
use std::borrow::Cow;

fn load_fonts(cx: &mut App) {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Bold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf").as_slice()),
    ];
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("не удалось загрузить шрифты: {error}");
    }
}

fn window_size() -> gpui::Size<gpui::Pixels> {
    if let Ok(raw) = std::env::var("RUSTYCLAM_WINDOW_SIZE") {
        let lower = raw.to_lowercase();
        let mut parts = lower.split('x');
        if let (Some(width), Some(height)) = (parts.next(), parts.next()) {
            if let (Ok(width), Ok(height)) = (width.trim().parse::<f32>(), height.trim().parse::<f32>()) {
                if width >= 420.0 && height >= 420.0 {
                    return size(px(width), px(height));
                }
            }
        }
    }
    size(px(1180.), px(800.))
}

fn main() {
    if std::env::args().skip(1).any(|arg| arg == "--daemon") {
        if let Err(error) = rustyclam_daemon::run_daemon() {
            eprintln!("rustyclamd: {error}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        eprintln!("RustyClam работает только в Wayland-сессии: переменная WAYLAND_DISPLAY не задана.");
        std::process::exit(1);
    }
    application().run(|cx: &mut App| {
        load_fonts(cx);
        let bounds = Bounds::centered(None, window_size(), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("RustyClam".into()),
                ..Default::default()
            }),
            app_id: Some(String::from("rustyclam")),
            window_min_size: Some(size(px(520.), px(520.))),
            ..Default::default()
        };
        cx.open_window(options, |_window, cx| cx.new(RustyClamApp::new))
            .detach_and_log_err(cx);
        cx.activate(true);
    });
}
