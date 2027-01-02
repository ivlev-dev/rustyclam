use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const MAX_CONFIG_BYTES: u64 = 64 * 1024;
pub const DEFAULT_WATCH_PATHS: [&str; 3] = ["/home", "/tmp", "/var/tmp"];
pub const DEFAULT_EXCLUDE_PATHS: [&str; 9] = [
    "/proc",
    "/sys",
    "/dev",
    "/run",
    "/var/lib/rustyclam",
    "/etc/ssl",
    "/usr/lib",
    "/usr/share",
    "/var/cache",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HelperConfig {
    pub watch_paths: Vec<PathBuf>,
    pub exclude_paths: Vec<PathBuf>,
    pub database_path: Option<PathBuf>,
    pub quarantine_dir: PathBuf,
    pub reports_dir: PathBuf,
    pub scan_interval_hours: u32,
    /// Разрешает плановый полный скан в фоне. По умолчанию выключен:
    /// полная проверка запускается по запросу из UI через helper.sock.
    pub scheduled_scan_enabled: bool,
    pub scan_on_start: bool,
    pub max_scan_file_size_mb: u64,
    pub worker_threads: u32,
    pub clean_cache_ttl_secs: u64,
    pub fanotify_enabled: bool,
}

impl Default for HelperConfig {
    fn default() -> Self {
        HelperConfig {
            watch_paths: DEFAULT_WATCH_PATHS.iter().map(PathBuf::from).collect(),
            exclude_paths: DEFAULT_EXCLUDE_PATHS.iter().map(PathBuf::from).collect(),
            database_path: None,
            quarantine_dir: PathBuf::from("/var/lib/rustyclam/quarantine"),
            reports_dir: PathBuf::from("/var/lib/rustyclam/reports"),
            scan_interval_hours: 24,
            scheduled_scan_enabled: false,
            scan_on_start: false,
            max_scan_file_size_mb: 4096,
            worker_threads: 2,
            clean_cache_ttl_secs: 600,
            fanotify_enabled: true,
        }
    }
}

#[derive(Debug)]
pub enum ConfigError {
    Io {
        path: PathBuf,
        error: std::io::Error,
    },
    Parse {
        path: PathBuf,
        error: serde_json::Error,
    },
    Invalid {
        path: PathBuf,
        message: String,
    },
    Unsafe {
        path: PathBuf,
        message: String,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Io { path, error } => {
                write!(f, "не удалось прочитать конфиг {}: {error}", path.display())
            }
            ConfigError::Parse { path, error } => {
                write!(f, "не удалось разобрать конфиг {}: {error}", path.display())
            }
            ConfigError::Invalid { path, message } => {
                write!(f, "некорректный конфиг {}: {message}", path.display())
            }
            ConfigError::Unsafe { path, message } => {
                write!(f, "небезопасный конфиг {}: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for ConfigError {}

impl HelperConfig {
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        match read_config_text(path)? {
            Some(text) => Self::from_json(path, &text),
            None => Ok(Self::default()),
        }
    }

    pub fn from_json(path: &Path, text: &str) -> Result<Self, ConfigError> {
        let mut config: HelperConfig =
            serde_json::from_str(text).map_err(|error| ConfigError::Parse {
                path: path.to_path_buf(),
                error,
            })?;
        config.normalize();
        config.validate().map_err(|message| ConfigError::Invalid {
            path: path.to_path_buf(),
            message,
        })?;
        Ok(config)
    }

    pub fn normalize(&mut self) {
        self.scan_interval_hours = self.scan_interval_hours.clamp(1, 168);
        self.worker_threads = self.worker_threads.clamp(1, 8);
        self.max_scan_file_size_mb = self.max_scan_file_size_mb.clamp(1, 4096);
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.watch_paths.is_empty() {
            return Err(String::from("watch_paths не может быть пустым"));
        }
        for path in &self.watch_paths {
            validate_safe_absolute(path, "watch_paths", true)?;
        }
        for path in &self.exclude_paths {
            validate_safe_absolute(path, "exclude_paths", true)?;
        }
        validate_safe_absolute(&self.quarantine_dir, "quarantine_dir", false)?;
        validate_safe_absolute(&self.reports_dir, "reports_dir", false)?;
        if let Some(path) = &self.database_path {
            validate_safe_absolute(path, "database_path", false)?;
        }
        Ok(())
    }

    pub fn resolve_database_path(&self) -> PathBuf {
        self.database_path
            .clone()
            .unwrap_or_else(rustyclam_core::default_database_path)
    }

    pub fn max_scan_bytes(&self) -> u64 {
        self.max_scan_file_size_mb.saturating_mul(1024 * 1024)
    }
}

pub fn verify_config_permissions(uid: u32, mode: u32) -> Result<(), String> {
    if uid != 0 {
        return Err(format!(
            "файл конфига должен принадлежать root (владелец uid {uid})"
        ));
    }
    if mode & 0o022 != 0 {
        return Err(format!(
            "файл конфига доступен для записи группе или другим (режим {:o})",
            mode & 0o777
        ));
    }
    Ok(())
}

fn read_config_text(path: &Path) -> Result<Option<String>, ConfigError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        use std::os::unix::fs::OpenOptionsExt;
        let file = match std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
            .open(path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) if error.raw_os_error() == Some(libc::ELOOP) => {
                return Err(ConfigError::Unsafe {
                    path: path.to_path_buf(),
                    message: String::from("символические ссылки запрещены"),
                });
            }
            Err(error) => {
                return Err(ConfigError::Io {
                    path: path.to_path_buf(),
                    error,
                });
            }
        };
        let metadata = file.metadata().map_err(|error| ConfigError::Io {
            path: path.to_path_buf(),
            error,
        })?;
        if !metadata.file_type().is_file() {
            return Err(ConfigError::Unsafe {
                path: path.to_path_buf(),
                message: String::from("конфиг должен быть регулярным файлом"),
            });
        }
        if metadata.len() > MAX_CONFIG_BYTES {
            return Err(ConfigError::Unsafe {
                path: path.to_path_buf(),
                message: format!("размер конфига превышает {MAX_CONFIG_BYTES} байт"),
            });
        }
        let euid = unsafe { libc::geteuid() };
        if euid == 0 {
            verify_config_permissions(metadata.uid(), metadata.mode()).map_err(|message| {
                ConfigError::Unsafe {
                    path: path.to_path_buf(),
                    message,
                }
            })?;
        }
        let mut bytes = Vec::new();
        file.take(MAX_CONFIG_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| ConfigError::Io {
                path: path.to_path_buf(),
                error,
            })?;
        if bytes.len() as u64 > MAX_CONFIG_BYTES {
            return Err(ConfigError::Unsafe {
                path: path.to_path_buf(),
                message: format!("размер конфига превышает {MAX_CONFIG_BYTES} байт"),
            });
        }
        let text = String::from_utf8(bytes).map_err(|_| ConfigError::Invalid {
            path: path.to_path_buf(),
            message: String::from("конфиг не является корректным UTF-8"),
        })?;
        Ok(Some(text))
    }
    #[cfg(not(unix))]
    {
        let metadata = match std::fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(ConfigError::Io {
                    path: path.to_path_buf(),
                    error,
                });
            }
        };
        if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
            return Err(ConfigError::Unsafe {
                path: path.to_path_buf(),
                message: String::from("конфиг должен быть регулярным файлом"),
            });
        }
        if metadata.len() > MAX_CONFIG_BYTES {
            return Err(ConfigError::Unsafe {
                path: path.to_path_buf(),
                message: format!("размер конфига превышает {MAX_CONFIG_BYTES} байт"),
            });
        }
        let bytes = std::fs::read(path).map_err(|error| ConfigError::Io {
            path: path.to_path_buf(),
            error,
        })?;
        let text = String::from_utf8(bytes).map_err(|_| ConfigError::Invalid {
            path: path.to_path_buf(),
            message: String::from("конфиг не является корректным UTF-8"),
        })?;
        Ok(Some(text))
    }
}

fn validate_safe_absolute(path: &Path, label: &str, allow_root: bool) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!(
            "{label}: путь {} должен быть абсолютным",
            path.display()
        ));
    }
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(format!(
            "{label}: путь {} не должен содержать '..'",
            path.display()
        ));
    }
    if !allow_root && path == Path::new("/") {
        return Err(format!("{label}: путь не может быть корнем /"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-helper-config-{}-{}-{}",
            name,
            std::process::id(),
            rand_suffix()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("helper.json")
    }

    fn rand_suffix() -> u64 {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos() as u64)
            .unwrap_or(0)
            ^ ((std::process::id() as u64) << 32)
    }

    #[test]
    fn defaults_are_expected() {
        let config = HelperConfig::default();
        assert_eq!(
            config.watch_paths,
            vec![
                PathBuf::from("/home"),
                PathBuf::from("/tmp"),
                PathBuf::from("/var/tmp")
            ]
        );
        assert!(config.exclude_paths.contains(&PathBuf::from("/proc")));
        assert!(config.exclude_paths.contains(&PathBuf::from("/sys")));
        assert!(config.exclude_paths.contains(&PathBuf::from("/run")));
        assert_eq!(config.scan_interval_hours, 24);
        assert!(!config.scheduled_scan_enabled);
        assert!(!config.scan_on_start);
        assert_eq!(config.max_scan_file_size_mb, 4096);
        assert_eq!(config.worker_threads, 2);
        assert_eq!(config.clean_cache_ttl_secs, 600);
        assert!(config.fanotify_enabled);
        assert!(config.database_path.is_none());
        assert_eq!(
            config.quarantine_dir,
            PathBuf::from("/var/lib/rustyclam/quarantine")
        );
        assert_eq!(
            config.reports_dir,
            PathBuf::from("/var/lib/rustyclam/reports")
        );
    }

    #[test]
    fn missing_file_returns_defaults() {
        let path = temp_path("missing");
        let loaded = HelperConfig::load(&path).unwrap();
        assert_eq!(loaded, HelperConfig::default());
    }

    #[test]
    fn partial_json_uses_defaults_and_clamps() {
        let path = temp_path("partial");
        let text = r#"{
  "watch_paths": ["/tmp/watch"],
  "scan_interval_hours": 9999,
  "worker_threads": 0,
  "fanotify_enabled": false
}"#;
        let config = HelperConfig::from_json(&path, text).unwrap();
        assert_eq!(config.watch_paths, vec![PathBuf::from("/tmp/watch")]);
        assert_eq!(config.scan_interval_hours, 168);
        assert_eq!(config.worker_threads, 1);
        assert!(!config.fanotify_enabled);
        assert_eq!(config.max_scan_file_size_mb, 4096);

        let low =
            HelperConfig::from_json(&path, r#"{"scan_interval_hours":0,"worker_threads":99}"#)
                .unwrap();
        assert_eq!(low.scan_interval_hours, 1);
        assert_eq!(low.worker_threads, 8);
    }

    #[test]
    fn full_json_roundtrip() {
        let path = temp_path("full");
        let original = HelperConfig {
            watch_paths: vec![PathBuf::from("/home/a")],
            exclude_paths: vec![PathBuf::from("/home/a/skip")],
            database_path: Some(PathBuf::from("/opt/clamav")),
            quarantine_dir: PathBuf::from("/opt/quarantine"),
            reports_dir: PathBuf::from("/opt/reports"),
            scan_interval_hours: 6,
            scheduled_scan_enabled: true,
            scan_on_start: false,
            max_scan_file_size_mb: 42,
            worker_threads: 4,
            clean_cache_ttl_secs: 30,
            fanotify_enabled: false,
        };
        let text = serde_json::to_string(&original).unwrap();
        let parsed = HelperConfig::from_json(&path, &text).unwrap();
        assert_eq!(parsed, original);
        assert_eq!(parsed.resolve_database_path(), PathBuf::from("/opt/clamav"));
        assert_eq!(parsed.max_scan_bytes(), 42 * 1024 * 1024);
    }

    #[test]
    fn broken_json_returns_error() {
        let path = temp_path("broken");
        std::fs::write(&path, b"{ not json").unwrap();
        let error = HelperConfig::load(&path).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("не удалось разобрать конфиг"));
        assert!(message.contains("helper.json"));
    }

    #[test]
    fn wrong_types_return_error() {
        let path = temp_path("wrong");
        std::fs::write(&path, br#"{"worker_threads":"many"}"#).unwrap();
        assert!(matches!(
            HelperConfig::load(&path).unwrap_err(),
            ConfigError::Parse { .. }
        ));
    }

    #[test]
    fn max_scan_size_is_clamped() {
        let path = temp_path("clamp");
        let zero = HelperConfig::from_json(&path, r#"{"max_scan_file_size_mb":0}"#).unwrap();
        assert_eq!(zero.max_scan_file_size_mb, 1);
        let huge = HelperConfig::from_json(&path, r#"{"max_scan_file_size_mb":999999}"#).unwrap();
        assert_eq!(huge.max_scan_file_size_mb, 4096);
    }

    fn invalid_message(text: &str) -> String {
        let path = temp_path("invalid");
        match HelperConfig::from_json(&path, text).unwrap_err() {
            ConfigError::Invalid { message, .. } => message,
            other => panic!("expected Invalid, got {other:?}"),
        }
    }

    #[test]
    fn rejects_invalid_paths() {
        assert!(invalid_message(r#"{"watch_paths":[]}"#).contains("watch_paths"));
        assert!(invalid_message(r#"{"watch_paths":["relative/path"]}"#).contains("абсолютным"));
        assert!(invalid_message(r#"{"watch_paths":["/home/../etc"]}"#).contains(".."));
        assert!(invalid_message(r#"{"exclude_paths":["tmp"]}"#).contains("абсолютным"));
        assert!(invalid_message(r#"{"quarantine_dir":"/"}"#).contains("корнем"));
        assert!(invalid_message(r#"{"reports_dir":"/var/lib/../reports"}"#).contains(".."));
        assert!(invalid_message(r#"{"quarantine_dir":"var/quarantine"}"#).contains("абсолютным"));
        assert!(invalid_message(r#"{"database_path":"relative.db"}"#).contains("абсолютным"));
    }

    #[test]
    fn invalid_display_mentions_config_path() {
        let path = temp_path("display");
        let error = HelperConfig::from_json(&path, r#"{"quarantine_dir":"/"}"#).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("некорректный конфиг"));
        assert!(message.contains("helper.json"));
    }

    #[cfg(unix)]
    #[test]
    fn symlink_config_is_rejected() {
        use std::os::unix::fs::symlink;
        let path = temp_path("symlink");
        let target = path.with_file_name("real.json");
        std::fs::write(&target, b"{}").unwrap();
        symlink(&target, &path).unwrap();
        let error = HelperConfig::load(&path).unwrap_err();
        assert!(matches!(error, ConfigError::Unsafe { .. }));
        assert!(error.to_string().contains("символические ссылки"));
    }

    #[test]
    fn oversized_config_is_rejected() {
        let path = temp_path("oversized");
        let mut data = vec![b' '; MAX_CONFIG_BYTES as usize + 1];
        data.extend_from_slice(b"{}");
        std::fs::write(&path, data).unwrap();
        let error = HelperConfig::load(&path).unwrap_err();
        assert!(matches!(error, ConfigError::Unsafe { .. }));
        assert!(error.to_string().contains("превышает"));
    }

    #[test]
    fn non_regular_config_is_rejected() {
        let path = temp_path("directory");
        std::fs::create_dir_all(&path).unwrap();
        let error = HelperConfig::load(&path).unwrap_err();
        assert!(matches!(error, ConfigError::Unsafe { .. }));
        assert!(error.to_string().contains("регулярным файлом"));
    }

    #[test]
    fn config_at_size_limit_is_accepted() {
        let path = temp_path("limit");
        let mut data = b"{}".to_vec();
        data.resize(MAX_CONFIG_BYTES as usize, b' ');
        std::fs::write(&path, data).unwrap();
        assert!(HelperConfig::load(&path).is_ok());
    }
}
