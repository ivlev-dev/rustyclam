use rustyclam_core::Language;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const TRAY_TITLE: &str = "RustyClam";
const AUTO_SCAN_ENV: &str = "RUSTYCLAM_AUTO_SCAN";
const QUICK_SCAN_VALUE: &str = "quick";

pub(crate) struct TrayLabels {
    pub(crate) open: String,
    pub(crate) scan: String,
    pub(crate) quit: String,
    pub(crate) description: String,
}

impl TrayLabels {
    #[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
    pub(crate) fn tooltip(&self) -> String {
        format!("{TRAY_TITLE} — {}", self.description)
    }
}

pub(crate) fn localized(language: Language, ru: &str, en: &str) -> String {
    match language {
        Language::Ru => ru.to_string(),
        Language::En => en.to_string(),
    }
}

pub(crate) fn tray_labels(language: Language) -> TrayLabels {
    TrayLabels {
        open: localized(language, "Открыть RustyClam", "Open RustyClam"),
        scan: localized(language, "Проверить компьютер", "Scan computer"),
        quit: localized(language, "Выход", "Quit"),
        description: localized(
            language,
            "фоновая защита активна",
            "real-time protection is active",
        ),
    }
}

#[cfg_attr(not(any(target_os = "linux", target_os = "windows")), allow(dead_code))]
pub(crate) fn icon_pixels() -> (i32, i32, Vec<u8>) {
    const SIZE: i32 = 64;
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let center_x = 32.0f32;
    let center_y = 32.0f32;
    let shell_center_x = 32.0f32;
    let shell_center_y = 42.0f32;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = fx - center_x;
            let dy = fy - center_y;
            let radius = (dx * dx + dy * dy).sqrt();
            let alpha = if radius <= 29.0 {
                255u8
            } else if radius < 31.0 {
                (((31.0 - radius) / 2.0) * 255.0) as u8
            } else {
                0u8
            };
            if alpha == 0 {
                data.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let sx = fx - shell_center_x;
            let sy = fy - shell_center_y;
            let shell_radius = (sx * sx + sy * sy).sqrt();
            let angle = sy.atan2(sx);
            let within_arc = sy <= 2.0 && (-std::f32::consts::PI + 0.15..=-0.15).contains(&angle);
            let on_shell = within_arc
                && [9.0f32, 16.0, 23.0, 29.0]
                    .iter()
                    .any(|ring| (shell_radius - ring).abs() <= 1.5);
            if on_shell {
                data.extend_from_slice(&[0x7F, 0xD1, 0xCB, alpha]);
            } else {
                data.extend_from_slice(&[0x0F, 0x3F, 0x45, alpha]);
            }
        }
    }
    (SIZE, SIZE, data)
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn icon_template_pixels() -> (i32, i32, Vec<u8>) {
    const SIZE: i32 = 64;
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let center_x = 32.0f32;
    let center_y = 32.0f32;
    let shell_center_x = 32.0f32;
    let shell_center_y = 42.0f32;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = fx - center_x;
            let dy = fy - center_y;
            let radius = (dx * dx + dy * dy).sqrt();
            let on_ring = (26.0..=31.0).contains(&radius);
            let sx = fx - shell_center_x;
            let sy = fy - shell_center_y;
            let shell_radius = (sx * sx + sy * sy).sqrt();
            let angle = sy.atan2(sx);
            let within_arc = sy <= 2.0 && (-std::f32::consts::PI + 0.15..=-0.15).contains(&angle);
            let on_shell = within_arc
                && [9.0f32, 16.0, 23.0, 29.0]
                    .iter()
                    .any(|ring| (shell_radius - ring).abs() <= 1.5);
            let alpha = if on_ring || on_shell { 255u8 } else { 0u8 };
            data.extend_from_slice(&[0, 0, 0, alpha]);
        }
    }
    (SIZE, SIZE, data)
}

#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows", target_os = "macos")),
    allow(dead_code)
)]
pub(crate) fn notify_ui_quit(socket_path: &Path) {
    use std::io::Write;
    let ui_socket = socket_path.with_file_name("ui.sock");
    if let Ok(mut stream) = crate::client::connect(&ui_socket) {
        let _ = stream.write_all(b"quit\n");
    }
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

fn ui_binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "rustyclam.exe"
    } else {
        "rustyclam"
    }
}

fn find_in_path(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    let path = path?;
    for dir in std::env::split_paths(path) {
        let candidate = dir.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn ui_program_with(current: &Path, path: Option<&OsStr>) -> Option<PathBuf> {
    let name = ui_binary_name();
    if current.file_name().and_then(|value| value.to_str()) == Some(name) {
        return Some(current.to_path_buf());
    }
    if let Some(parent) = current.parent() {
        let candidate = parent.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    find_in_path(name, path)
}

fn ui_program() -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let path = std::env::var_os("PATH");
    ui_program_with(&current, path.as_deref())
}

fn build_ui_command(program: &Path, quick_scan: bool) -> Command {
    let mut command = Command::new(program);
    if quick_scan {
        command.env(AUTO_SCAN_ENV, QUICK_SCAN_VALUE);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            command.pre_exec(|| {
                let _ = libc::setsid();
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    command
}

fn spawn_ui(program: &Path, quick_scan: bool) -> std::io::Result<()> {
    let mut child = build_ui_command(program, quick_scan).spawn()?;
    let _ = std::thread::Builder::new()
        .name(String::from("rustyclam-ui-wait"))
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(())
}

pub(crate) fn launch_ui(quick_scan: bool) -> std::io::Result<()> {
    let program = ui_program().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "rustyclam UI executable not found",
        )
    })?;
    spawn_ui(&program, quick_scan)
}

#[cfg(target_os = "linux")]
mod linux {
    use rustyclam_core::Language;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};

    struct RustyClamTray {
        socket_path: PathBuf,
        language: Language,
        stop: Arc<AtomicBool>,
    }

    fn icon_pixmap() -> Vec<ksni::Icon> {
        static ICON: OnceLock<ksni::Icon> = OnceLock::new();
        let icon = ICON.get_or_init(build_icon);
        vec![icon.clone()]
    }

    fn build_icon() -> ksni::Icon {
        let (width, height, data) = super::icon_pixels();
        let mut argb = Vec::with_capacity(data.len());
        for pixel in data.as_chunks::<4>().0 {
            argb.extend_from_slice(&[pixel[3], pixel[0], pixel[1], pixel[2]]);
        }
        ksni::Icon {
            width,
            height,
            data: argb,
        }
    }

    fn open_ui() {
        let _ = super::launch_ui(false);
    }

    fn open_ui_quick_scan() {
        let _ = super::launch_ui(true);
    }

    impl ksni::Tray for RustyClamTray {
        fn id(&self) -> String {
            String::from("rustyclam")
        }

        fn title(&self) -> String {
            String::from(super::TRAY_TITLE)
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            icon_pixmap()
        }

        fn tool_tip(&self) -> ksni::ToolTip {
            let labels = super::tray_labels(self.language);
            ksni::ToolTip {
                title: String::from(super::TRAY_TITLE),
                description: labels.description,
                ..Default::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32, _xdg_token: Option<String>) {
            open_ui();
        }

        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::StandardItem;
            let labels = super::tray_labels(self.language);
            vec![
                StandardItem {
                    label: labels.open,
                    activate: Box::new(|_tray: &mut Self, _token| open_ui()),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: labels.scan,
                    activate: Box::new(|_tray: &mut Self, _token| open_ui_quick_scan()),
                    ..Default::default()
                }
                .into(),
                ksni::MenuItem::Separator,
                StandardItem {
                    label: labels.quit,
                    activate: Box::new(|tray: &mut Self, _token| {
                        tray.stop.store(true, Ordering::SeqCst);
                        super::notify_ui_quit(&tray.socket_path);
                        let _ = std::fs::remove_file(&tray.socket_path);
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    pub fn spawn(socket_path: PathBuf, language: Language, stop: Arc<AtomicBool>) -> Option<()> {
        let thread = std::thread::Builder::new()
            .name(String::from("rustyclam-tray"))
            .spawn(move || {
                use ksni::blocking::TrayMethods;
                // systemd user unit может стартовать раньше StatusNotifierWatcher/Host
                // (Plasma панель поднимается позже). assume_sni_available позволяет
                // сервису трея дождаться хоста, а цикл повторов — D-Bus сессии.
                while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                    let tray = RustyClamTray {
                        socket_path: socket_path.clone(),
                        language,
                        stop: stop.clone(),
                    };
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        tray.assume_sni_available(true).spawn()
                    }));
                    match result {
                        Ok(Ok(handle)) => {
                            crate::logging::info("tray: StatusNotifierItem зарегистрирован");
                            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                                std::thread::sleep(std::time::Duration::from_millis(250));
                            }
                            drop(handle);
                            return;
                        }
                        Ok(Err(error)) => {
                            crate::logging::warn(format!(
                                "tray: не удалось запустить трей: {error}; повтор через 3 с"
                            ));
                        }
                        Err(_) => {
                            crate::logging::warn("tray: паника при запуске трея; повтор через 3 с");
                        }
                    }
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
                    while std::time::Instant::now() < deadline {
                        if stop.load(std::sync::atomic::Ordering::SeqCst) {
                            return;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            });
        match thread {
            Ok(_) => Some(()),
            Err(_) => None,
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod desktop {
    use rustyclam_core::Language;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use tao::event::{Event, StartCause};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    enum UserEvent {
        Menu(MenuEvent),
        Tray(TrayIconEvent),
        Exit,
    }

    struct MenuIds {
        open: MenuId,
        scan: MenuId,
        quit: MenuId,
    }

    struct TrayState {
        _tray: TrayIcon,
        ids: MenuIds,
    }

    fn create_tray(language: Language) -> Result<TrayState, String> {
        let labels = super::tray_labels(language);
        let tooltip = labels.tooltip();
        let open = MenuItem::new(labels.open, true, None);
        let scan = MenuItem::new(labels.scan, true, None);
        let quit = MenuItem::new(labels.quit, true, None);
        let separator = PredefinedMenuItem::separator();
        let menu = Menu::new();
        menu.append(&open).map_err(|error| error.to_string())?;
        menu.append(&scan).map_err(|error| error.to_string())?;
        menu.append(&separator).map_err(|error| error.to_string())?;
        menu.append(&quit).map_err(|error| error.to_string())?;
        let ids = MenuIds {
            open: open.id().clone(),
            scan: scan.id().clone(),
            quit: quit.id().clone(),
        };
        let builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(tooltip)
            .with_menu_on_left_click(false);
        #[cfg(target_os = "macos")]
        let builder = {
            let (width, height, data) = super::icon_template_pixels();
            let icon = tray_icon::Icon::from_rgba(data, width as u32, height as u32)
                .map_err(|error| error.to_string())?;
            builder.with_icon_templated(icon)
        };
        #[cfg(target_os = "windows")]
        let builder = {
            let (width, height, data) = super::icon_pixels();
            let icon = tray_icon::Icon::from_rgba(data, width as u32, height as u32)
                .map_err(|error| error.to_string())?;
            builder.with_icon(icon)
        };
        let tray = builder.build().map_err(|error| error.to_string())?;
        Ok(TrayState { _tray: tray, ids })
    }

    pub fn run(socket_path: PathBuf, language: Language, stop: Arc<AtomicBool>) {
        let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
        #[cfg(target_os = "macos")]
        {
            use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
            event_loop.set_activation_policy(ActivationPolicy::Accessory);
        }
        let proxy = event_loop.create_proxy();
        let menu_proxy = proxy.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            let _ = menu_proxy.send_event(UserEvent::Menu(event));
        })));
        let tray_proxy = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            let _ = tray_proxy.send_event(UserEvent::Tray(event));
        }));
        let stop_proxy = proxy.clone();
        let stop_watch = stop.clone();
        let watcher = std::thread::Builder::new()
            .name(String::from("rustyclam-tray-watch"))
            .spawn(move || {
                while !stop_watch.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(200));
                }
                let _ = stop_proxy.send_event(UserEvent::Exit);
            });
        if let Err(error) = watcher {
            crate::logging::warn(format!("tray stop watcher failed: {error}"));
        }
        let mut tray_state: Option<TrayState> = None;
        let mut initialized = false;
        use tao::platform::run_return::EventLoopExtRunReturn;
        let _ = event_loop.run_return(move |event, _target, control_flow| {
            *control_flow = ControlFlow::Wait;
            match event {
                Event::NewEvents(StartCause::Init) => {
                    if !initialized {
                        initialized = true;
                        match create_tray(language) {
                            Ok(state) => tray_state = Some(state),
                            Err(error) => {
                                crate::logging::warn(format!(
                                    "tray initialization failed: {error}"
                                ));
                            }
                        }
                    }
                }
                Event::UserEvent(UserEvent::Menu(event)) => {
                    let Some(state) = tray_state.as_ref() else {
                        return;
                    };
                    if event.id == state.ids.open {
                        if let Err(error) = super::launch_ui(false) {
                            crate::logging::warn(format!("failed to open RustyClam: {error}"));
                        }
                    } else if event.id == state.ids.scan {
                        if let Err(error) = super::launch_ui(true) {
                            crate::logging::warn(format!("failed to start quick scan: {error}"));
                        }
                    } else if event.id == state.ids.quit {
                        stop.store(true, Ordering::SeqCst);
                        super::notify_ui_quit(&socket_path);
                        let _ = std::fs::remove_file(&socket_path);
                        *control_flow = ControlFlow::Exit;
                    }
                }
                Event::UserEvent(UserEvent::Tray(event)) => {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                        && let Err(error) = super::launch_ui(false)
                    {
                        crate::logging::warn(format!("failed to open RustyClam: {error}"));
                    }
                }
                Event::UserEvent(UserEvent::Exit) => {
                    stop.store(true, Ordering::SeqCst);
                    super::notify_ui_quit(&socket_path);
                    let _ = std::fs::remove_file(&socket_path);
                    *control_flow = ControlFlow::Exit;
                }
                _ => {}
            }
        });
    }
}

#[cfg(target_os = "linux")]
pub fn spawn(socket_path: PathBuf, language: Language, stop: Arc<AtomicBool>) -> Option<()> {
    linux::spawn(socket_path, language, stop)
}

#[cfg(not(target_os = "linux"))]
pub fn spawn(_socket_path: PathBuf, _language: Language, _stop: Arc<AtomicBool>) -> Option<()> {
    None
}

#[cfg(target_os = "linux")]
pub fn run(socket_path: PathBuf, language: Language, stop: Arc<AtomicBool>) {
    let _ = spawn(socket_path, language, stop);
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub fn run(socket_path: PathBuf, language: Language, stop: Arc<AtomicBool>) {
    desktop::run(socket_path, language, stop);
}

#[cfg(all(
    not(target_os = "linux"),
    not(any(target_os = "windows", target_os = "macos"))
))]
pub fn run(_socket_path: PathBuf, _language: Language, _stop: Arc<AtomicBool>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-tray-{name}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    fn make_executable(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        fs::write(path, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(not(unix))]
    fn make_executable(path: &Path) {
        fs::write(path, b"").unwrap();
    }

    #[test]
    fn icon_pixels_has_expected_size_and_alpha() {
        let (width, height, data) = icon_pixels();
        assert_eq!(width, 64);
        assert_eq!(height, 64);
        assert_eq!(data.len(), 64 * 64 * 4);
        let mut opaque = false;
        let mut transparent = false;
        for pixel in data.as_chunks::<4>().0 {
            if pixel[3] == 255 {
                opaque = true;
            }
            if pixel[3] == 0 {
                transparent = true;
            }
        }
        assert!(opaque);
        assert!(transparent);
        assert!(data.iter().any(|byte| *byte != 0));
    }

    #[test]
    fn icon_template_pixels_has_monochrome_alpha_mask() {
        let (width, height, data) = icon_template_pixels();
        assert_eq!(width, 64);
        assert_eq!(height, 64);
        assert_eq!(data.len(), 64 * 64 * 4);
        let mut opaque = false;
        let mut transparent = false;
        for pixel in data.as_chunks::<4>().0 {
            assert_eq!([pixel[0], pixel[1], pixel[2]], [0, 0, 0]);
            if pixel[3] == 255 {
                opaque = true;
            }
            if pixel[3] == 0 {
                transparent = true;
            }
        }
        assert!(opaque);
        assert!(transparent);
        let (_, _, colored) = icon_pixels();
        assert_ne!(data, colored);
    }

    #[test]
    fn labels_are_localized() {
        let ru = tray_labels(Language::Ru);
        assert_eq!(ru.open, "Открыть RustyClam");
        assert_eq!(ru.scan, "Проверить компьютер");
        assert_eq!(ru.quit, "Выход");
        assert_eq!(ru.description, "фоновая защита активна");
        assert_eq!(ru.tooltip(), "RustyClam — фоновая защита активна");

        let en = tray_labels(Language::En);
        assert_eq!(en.open, "Open RustyClam");
        assert_eq!(en.scan, "Scan computer");
        assert_eq!(en.quit, "Quit");
        assert_eq!(en.description, "real-time protection is active");
        assert_eq!(en.tooltip(), "RustyClam — real-time protection is active");
    }

    #[test]
    fn ui_program_prefers_sibling_executable() {
        let dir = unique_temp_dir("sibling");
        let daemon = dir.join("rustyclamd");
        fs::write(&daemon, b"").unwrap();
        let ui = dir.join(ui_binary_name());
        make_executable(&ui);
        assert_eq!(ui_program_with(&daemon, None), Some(ui));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ui_program_returns_current_when_named_ui() {
        let dir = unique_temp_dir("current");
        let current = dir.join(ui_binary_name());
        make_executable(&current);
        assert_eq!(ui_program_with(&current, None), Some(current.clone()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ui_program_falls_back_to_path() {
        let dir = unique_temp_dir("path");
        let bin_dir = dir.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        let ui = bin_dir.join(ui_binary_name());
        make_executable(&ui);
        let current = dir.join("rustyclamd");
        let path = std::env::join_paths([&bin_dir]).unwrap();
        assert_eq!(ui_program_with(&current, Some(path.as_os_str())), Some(ui));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ui_command_sets_quick_scan_env_only_when_requested() {
        let program = Path::new("/opt/rustyclam/rustyclam");
        let plain = build_ui_command(program, false);
        assert_eq!(plain.get_program(), program.as_os_str());
        assert!(
            !plain
                .get_envs()
                .any(|(key, _)| key == OsStr::new(AUTO_SCAN_ENV))
        );
        let quick = build_ui_command(program, true);
        assert!(quick.get_envs().any(|(key, value)| {
            key == OsStr::new(AUTO_SCAN_ENV) && value == Some(OsStr::new(QUICK_SCAN_VALUE))
        }));
    }
}
