use rustyclam_core::Language;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[cfg(target_os = "linux")]
mod linux {
    use rustyclam_core::Language;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};

    struct RustyClamTray {
        socket_path: PathBuf,
        language: Language,
        stop: Arc<AtomicBool>,
    }

    fn localized(language: Language, ru: &str, en: &str) -> String {
        match language {
            Language::Ru => ru.to_string(),
            Language::En => en.to_string(),
        }
    }

    fn icon_pixmap() -> Vec<ksni::Icon> {
        static ICON: OnceLock<ksni::Icon> = OnceLock::new();
        let icon = ICON.get_or_init(build_icon);
        vec![icon.clone()]
    }

    fn build_icon() -> ksni::Icon {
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
                let within_arc =
                    sy <= 2.0 && (-std::f32::consts::PI + 0.15..=-0.15).contains(&angle);
                let on_shell = within_arc
                    && [9.0f32, 16.0, 23.0, 29.0]
                        .iter()
                        .any(|ring| (shell_radius - ring).abs() <= 1.5);
                if on_shell {
                    data.extend_from_slice(&[alpha, 0x7F, 0xD1, 0xCB]);
                } else {
                    data.extend_from_slice(&[alpha, 0x0F, 0x3F, 0x45]);
                }
            }
        }
        ksni::Icon {
            width: SIZE,
            height: SIZE,
            data,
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

    fn find_in_path(name: &str) -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(name);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
        None
    }

    fn ui_program() -> Option<PathBuf> {
        let current = std::env::current_exe().ok()?;
        if current.file_name().and_then(|name| name.to_str()) == Some("rustyclam") {
            return Some(current);
        }
        if let Some(parent) = current.parent() {
            let candidate = parent.join("rustyclam");
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
        find_in_path("rustyclam")
    }

    fn open_ui() {
        let Some(program) = ui_program() else {
            return;
        };
        let _ = crate::client::spawn_detached(&program, None);
    }

    fn spawn_quick_scan(program: &Path) -> std::io::Result<()> {
        use std::os::unix::process::CommandExt;
        let mut command = std::process::Command::new(program);
        command.env("RUSTYCLAM_AUTO_SCAN", "quick");
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        command.spawn().map(|_| ())
    }

    fn open_ui_quick_scan() {
        let Some(program) = ui_program() else {
            return;
        };
        let _ = spawn_quick_scan(&program);
    }

    impl ksni::Tray for RustyClamTray {
        fn id(&self) -> String {
            String::from("rustyclam")
        }

        fn title(&self) -> String {
            String::from("RustyClam")
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            icon_pixmap()
        }

        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip {
                title: String::from("RustyClam"),
                description: localized(
                    self.language,
                    "фоновая защита активна",
                    "real-time protection is active",
                ),
                ..Default::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32, _xdg_token: Option<String>) {
            open_ui();
        }

        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::StandardItem;
            let open_label = localized(self.language, "Открыть RustyClam", "Open RustyClam");
            let scan_label = localized(self.language, "Проверить компьютер", "Scan computer");
            let quit_label = localized(self.language, "Выход", "Quit");
            vec![
                StandardItem {
                    label: open_label,
                    activate: Box::new(|_tray: &mut Self, _token| open_ui()),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: scan_label,
                    activate: Box::new(|_tray: &mut Self, _token| open_ui_quick_scan()),
                    ..Default::default()
                }
                .into(),
                ksni::MenuItem::Separator,
                StandardItem {
                    label: quit_label,
                    activate: Box::new(|tray: &mut Self, _token| {
                        tray.stop.store(true, Ordering::SeqCst);
                        let _ = std::fs::remove_file(&tray.socket_path);
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    pub fn spawn(socket_path: PathBuf, language: Language, stop: Arc<AtomicBool>) -> Option<()> {
        let tray = RustyClamTray {
            socket_path,
            language,
            stop,
        };
        let thread = std::thread::Builder::new()
            .name(String::from("rustyclam-tray"))
            .spawn(move || {
                use ksni::blocking::TrayMethods;
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tray.spawn()));
                if let Ok(Ok(handle)) = result {
                    std::mem::forget(handle);
                }
            });
        match thread {
            Ok(_) => Some(()),
            Err(_) => None,
        }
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
