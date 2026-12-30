pub mod autostart;
pub mod client;
pub mod protocol;
pub mod server;
pub mod tray;

pub use protocol::*;

pub mod logging {
    use chrono::{SecondsFormat, Utc};
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    const MAX_LOG_BYTES: u64 = 1024 * 1024;

    static LOG_LOCK: Mutex<()> = Mutex::new(());

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        LOG_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn rotated_path(path: &Path) -> PathBuf {
        let mut name = path.as_os_str().to_os_string();
        name.push(".1");
        PathBuf::from(name)
    }

    fn append_file(path: &Path, line: &str) {
        if let Ok(metadata) = std::fs::metadata(path)
            && metadata.len() >= MAX_LOG_BYTES
        {
            let _ = std::fs::rename(path, rotated_path(path));
        }
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        if let Ok(mut file) = options.open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }

    pub fn log(level: &str, message: &str) {
        let timestamp = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
        let line = format!("{timestamp} {level} {message}\n");
        let _guard = lock();
        let _ = std::io::stderr().write_all(line.as_bytes());
        if let Some(path) = std::env::var_os("RUSTYCLAM_LOG_FILE")
            && !path.is_empty()
        {
            append_file(Path::new(&path), &line);
        }
    }

    pub fn info(message: impl AsRef<str>) {
        log("INFO", message.as_ref());
    }

    pub fn warn(message: impl AsRef<str>) {
        log("WARN", message.as_ref());
    }

    pub fn error(message: impl AsRef<str>) {
        log("ERROR", message.as_ref());
    }
}

pub fn run_daemon() -> std::io::Result<()> {
    server::run_daemon()
}
