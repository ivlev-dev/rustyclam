mod app;
mod format;
mod gauge;
mod i18n;
mod icons;
mod picker;
mod platform;
mod theme;
mod views;
mod widgets;

use app::{RustyClamApp, acquire_ui_lock};
use gpui::{
    App, AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use gpui_platform::application;
use rustyclam_protocol::ipc::{Listener, Stream};
use rustyclam_protocol::paths::AppPaths;
use std::borrow::Cow;
use std::io::{ErrorKind, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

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
        if let (Some(width), Some(height)) = (parts.next(), parts.next())
            && let (Ok(width), Ok(height)) =
                (width.trim().parse::<f32>(), height.trim().parse::<f32>())
            && width >= 420.0
            && height >= 420.0
        {
            return size(px(width), px(height));
        }
    }
    size(px(1180.), px(800.))
}

fn resolve_paths() -> AppPaths {
    AppPaths::discover()
        .unwrap_or_else(|| AppPaths::with_root(crate::picker::home_dir().join(".rustyclam")))
}

fn signal_existing_instance(socket: &Path) -> bool {
    let quick = std::env::var("RUSTYCLAM_AUTO_SCAN").ok().as_deref() == Some("quick");
    let command = if quick { "scan-quick\n" } else { "activate\n" };
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Ok(mut stream) = Stream::connect(socket)
            && stream.write_all(command.as_bytes()).is_ok()
        {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        eprintln!(
            "RustyClam работает только в Wayland-сессии: переменная WAYLAND_DISPLAY не задана."
        );
        std::process::exit(1);
    }
    rustyclam_protocol::notifications::prepare();
    let paths = resolve_paths();
    let _ = paths.ensure_dirs();
    let socket_path = paths.ui_socket_path();
    let ui_lock = match acquire_ui_lock(&paths) {
        Ok(lock) => lock,
        Err(error) if error.kind() == ErrorKind::WouldBlock => {
            let _ = signal_existing_instance(&socket_path);
            return;
        }
        Err(error) => {
            eprintln!("rustyclam: не удалось получить блокировку UI: {error}");
            std::process::exit(1);
        }
    };
    let _ = std::fs::remove_file(&socket_path);
    let listener = match Listener::bind(&socket_path) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("rustyclam: не удалось открыть ui.sock: {error}");
            std::process::exit(1);
        }
    };
    #[cfg(unix)]
    let _ = std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(0o600));
    let _ui_lock = ui_lock;
    application().run(move |cx: &mut App| {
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
        cx.open_window(options, move |window, cx| {
            let app = cx.new(RustyClamApp::new);
            let allow_close = app.read(cx).allow_close.clone();
            window.on_window_should_close(cx, move |window, cx| {
                if crate::platform::should_close(&allow_close) {
                    return true;
                }
                crate::platform::hide_window(window, cx);
                false
            });
            app.update(cx, |app, cx| {
                app.start_single_instance(window, cx, listener);
            });
            app
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
