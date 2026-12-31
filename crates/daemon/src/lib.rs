pub mod autostart;
pub mod client;
pub mod protocol;
pub mod server;
pub mod tray;

pub use protocol::*;

pub mod logging {
    use chrono::{SecondsFormat, Utc};
    use std::ffi::OsStr;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, OnceLock};

    const MAX_LOG_BYTES: u64 = 1024 * 1024;

    static LOG_LOCK: Mutex<()> = Mutex::new(());
    static DEFAULT_LOG_FILE: OnceLock<PathBuf> = OnceLock::new();

    pub fn set_default_file(path: PathBuf) {
        let _ = DEFAULT_LOG_FILE.set(path);
    }

    fn resolve_log_path(env_path: Option<&OsStr>, default_path: Option<&Path>) -> Option<PathBuf> {
        env_path
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| default_path.map(Path::to_path_buf))
    }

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
        let env_path = std::env::var_os("RUSTYCLAM_LOG_FILE");
        let path = resolve_log_path(
            env_path.as_deref(),
            DEFAULT_LOG_FILE.get().map(PathBuf::as_path),
        );
        if let Some(path) = path {
            append_file(&path, &line);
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

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn resolve_log_path_prefers_env() {
            let env = Path::new("/tmp/rustyclam-env.log");
            let default = Path::new("/tmp/rustyclam-default.log");
            assert_eq!(
                resolve_log_path(Some(env.as_os_str()), Some(default)),
                Some(env.to_path_buf())
            );
        }

        #[test]
        fn resolve_log_path_falls_back_to_default_for_empty_env() {
            let default = Path::new("/tmp/rustyclam-default.log");
            assert_eq!(
                resolve_log_path(Some(OsStr::new("")), Some(default)),
                Some(default.to_path_buf())
            );
            assert_eq!(
                resolve_log_path(None, Some(default)),
                Some(default.to_path_buf())
            );
        }

        #[test]
        fn resolve_log_path_returns_none_without_sources() {
            assert_eq!(resolve_log_path(None, None), None);
            assert_eq!(resolve_log_path(Some(OsStr::new("")), None), None);
        }
    }
}

pub fn run_daemon() -> std::io::Result<()> {
    server::run_daemon()
}
