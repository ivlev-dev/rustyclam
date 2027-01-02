use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ru,
    En,
}

impl Language {
    pub fn detect_from_env() -> Self {
        let raw = std::env::var("LC_ALL")
            .or_else(|_| std::env::var("LC_MESSAGES"))
            .or_else(|_| std::env::var("LANG"))
            .unwrap_or_default()
            .to_lowercase();
        if raw.starts_with("ru") {
            Language::Ru
        } else {
            Language::En
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Detection {
    #[serde(with = "crate::path_serde")]
    pub path: PathBuf,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveScanInfo {
    pub id: String,
    #[serde(with = "crate::path_serde::vec")]
    pub targets: Vec<PathBuf>,
    pub total_files: Option<u64>,
    pub done: u64,
    pub bytes: u64,
    #[serde(with = "crate::path_serde")]
    pub current: PathBuf,
    pub detections: Vec<Detection>,
    pub errors: u64,
}

pub const QUICK_SCAN_EXCLUDE_PREFIXES: [&str; 3] = [
    "/tmp/systemd-private-",
    "/tmp/snap-private-tmp",
    "/tmp/clamav-",
];

/// Служебные каталоги, которые всегда исключаются при полной проверке
/// системы (псевдофайловые системы и внутренние данные RustyClam).
pub const FULL_SCAN_EXCLUDE_PATHS: [&str; 5] =
    ["/proc", "/sys", "/dev", "/run", "/var/lib/rustyclam"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanConfig {
    pub max_file_size_mb: u64,
    pub max_file_count: u64,
    pub max_recursion: u64,
    pub scan_archives: bool,
    pub heuristic: bool,
    pub follow_symlinks: bool,
    #[serde(with = "crate::path_serde::vec")]
    pub exclude_paths: Vec<PathBuf>,
}

impl Default for ScanConfig {
    fn default() -> Self {
        ScanConfig {
            max_file_size_mb: 100,
            // 0 — без ограничения количества файлов (полная проверка).
            max_file_count: 0,
            max_recursion: 16,
            scan_archives: true,
            heuristic: true,
            follow_symlinks: false,
            exclude_paths: Vec::new(),
        }
    }
}

impl ScanConfig {
    pub fn sanitized(&self) -> Self {
        ScanConfig {
            max_file_size_mb: self.max_file_size_mb.clamp(1, 4096),
            max_file_count: if self.max_file_count == 0 {
                0
            } else {
                self.max_file_count.clamp(1, 100_000_000)
            },
            max_recursion: self.max_recursion.clamp(1, 128),
            scan_archives: self.scan_archives,
            heuristic: self.heuristic,
            follow_symlinks: self.follow_symlinks,
            exclude_paths: self.exclude_paths.clone(),
        }
    }

    /// Добавляет встроенные исключения быстрой проверки, сохраняя
    /// пользовательские исключения из настроек.
    pub fn with_quick_scan_excludes(mut self) -> Self {
        for prefix in QUICK_SCAN_EXCLUDE_PREFIXES {
            let excluded = PathBuf::from(prefix);
            if !self.exclude_paths.contains(&excluded) {
                self.exclude_paths.push(excluded);
            }
        }
        self
    }

    /// Добавляет обязательные исключения полной проверки системы
    /// (псевдофайловые системы и внутренние каталоги RustyClam).
    pub fn with_full_scan_excludes(mut self) -> Self {
        for path in FULL_SCAN_EXCLUDE_PATHS {
            let excluded = PathBuf::from(path);
            if !self.exclude_paths.contains(&excluded) {
                self.exclude_paths.push(excluded);
            }
        }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanStatus {
    Clean,
    ThreatsFound,
    CompletedWithErrors,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanReport {
    pub id: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    pub duration_ms: u64,
    #[serde(with = "crate::path_serde::vec")]
    pub targets: Vec<PathBuf>,
    pub files_scanned: u64,
    pub bytes_scanned: u64,
    pub detections: Vec<Detection>,
    pub errors: u64,
    pub status: ScanStatus,
    pub engine_version: String,
    pub database_version: String,
    pub signatures: u64,
}

impl ScanReport {
    pub fn is_clean(&self) -> bool {
        self.status == ScanStatus::Clean
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ScanEvent {
    Preparing {
        #[serde(with = "crate::path_serde::vec")]
        targets: Vec<PathBuf>,
    },
    Started {
        total_files: u64,
        #[serde(with = "crate::path_serde::vec")]
        targets: Vec<PathBuf>,
    },
    Progress {
        done: u64,
        total: u64,
        #[serde(with = "crate::path_serde")]
        current: PathBuf,
        bytes: u64,
    },
    Detected {
        detection: Detection,
    },
    Warning {
        #[serde(with = "crate::path_serde::option")]
        path: Option<PathBuf>,
        message: String,
    },
    Finished {
        report: ScanReport,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuarantineEntry {
    pub id: String,
    #[serde(with = "crate::path_serde")]
    pub original_path: PathBuf,
    pub file_name: String,
    pub signature: String,
    pub quarantined_at: DateTime<Utc>,
    pub size_bytes: u64,
    pub sha256: String,
    #[serde(default)]
    pub original_mode: Option<u32>,
    #[serde(default)]
    pub original_mtime: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanSettings {
    pub max_file_size_mb: u64,
    pub scan_archives: bool,
    pub heuristic: bool,
    pub follow_symlinks: bool,
    #[serde(with = "crate::path_serde::vec")]
    pub exclude_paths: Vec<PathBuf>,
}

impl Default for ScanSettings {
    fn default() -> Self {
        let config = ScanConfig::default();
        ScanSettings {
            max_file_size_mb: config.max_file_size_mb,
            scan_archives: config.scan_archives,
            heuristic: config.heuristic,
            follow_symlinks: config.follow_symlinks,
            exclude_paths: config.exclude_paths,
        }
    }
}

impl From<&ScanSettings> for ScanConfig {
    fn from(value: &ScanSettings) -> Self {
        let defaults = ScanConfig::default();
        ScanConfig {
            max_file_size_mb: value.max_file_size_mb.max(1),
            max_file_count: 0,
            max_recursion: defaults.max_recursion,
            scan_archives: value.scan_archives,
            heuristic: value.heuristic,
            follow_symlinks: value.follow_symlinks,
            exclude_paths: value.exclude_paths.clone(),
        }
        .sanitized()
    }
}

pub fn max_threads() -> u32 {
    std::thread::available_parallelism()
        .map(|value| value.get() as u32)
        .unwrap_or(1)
        .clamp(1, 16)
}

pub fn default_scan_threads() -> u32 {
    max_threads().clamp(1, 8)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: Language,
    pub theme: ThemeMode,
    pub notifications: bool,
    pub realtime_protection: bool,
    pub autostart: bool,
    pub scan_threads: u32,
    pub realtime_threads: u32,
    pub auto_update: bool,
    pub update_interval_hours: u32,
    pub scan: ScanSettings,
    #[serde(with = "crate::path_serde::option")]
    pub database_path: Option<PathBuf>,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            language: Language::detect_from_env(),
            theme: ThemeMode::System,
            notifications: true,
            realtime_protection: true,
            autostart: true,
            scan_threads: default_scan_threads(),
            realtime_threads: 2,
            auto_update: false,
            update_interval_hours: 24,
            scan: ScanSettings::default(),
            database_path: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInfo {
    pub clamav_version: String,
    pub database_version: String,
    pub signatures: u64,
    #[serde(with = "crate::path_serde")]
    pub database_path: PathBuf,
    pub databases_loaded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateStage {
    Checking,
    Downloading,
    Loading,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateProgress {
    pub stage: UpdateStage,
    pub percent: Option<u8>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateOutcome {
    pub updated: bool,
    pub database_version: Option<String>,
    pub signatures: Option<u64>,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanTargetKind {
    Quick,
    Custom,
}

pub fn new_scan_id() -> String {
    let now = Utc::now();
    format!(
        "{}-{:08x}{:08x}",
        now.format("%Y%m%d%H%M%S"),
        rand::random::<u32>(),
        rand::random::<u32>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_config_is_sanitized() {
        let config = ScanConfig {
            max_file_size_mb: 0,
            max_file_count: 0,
            max_recursion: 9999,
            ..ScanConfig::default()
        }
        .sanitized();
        assert_eq!(config.max_file_size_mb, 1);
        assert_eq!(config.max_file_count, 0);
        assert_eq!(config.max_recursion, 128);

        let capped = ScanConfig {
            max_file_count: 999_999_999,
            ..ScanConfig::default()
        }
        .sanitized();
        assert_eq!(capped.max_file_count, 100_000_000);
    }

    #[test]
    fn settings_deserialize_with_missing_new_fields() {
        let raw = r#"{"language":"en","theme":"dark"}"#;
        let settings: AppSettings = serde_json::from_str(raw).unwrap();
        assert_eq!(settings.language, Language::En);
        assert_eq!(settings.theme, ThemeMode::Dark);
        assert!(!settings.auto_update);
        assert_eq!(settings.update_interval_hours, 24);
    }

    #[test]
    fn quick_scan_config_adds_builtin_excludes_and_keeps_user_excludes() {
        let settings = ScanSettings {
            exclude_paths: vec![PathBuf::from("/home/user/secret")],
            ..ScanSettings::default()
        };
        let config = ScanConfig::from(&settings).with_quick_scan_excludes();
        for prefix in QUICK_SCAN_EXCLUDE_PREFIXES {
            assert!(
                config.exclude_paths.contains(&PathBuf::from(prefix)),
                "missing builtin exclude {prefix}"
            );
        }
        assert!(
            config
                .exclude_paths
                .contains(&PathBuf::from("/home/user/secret"))
        );
        let repeated = config.clone().with_quick_scan_excludes();
        assert_eq!(repeated.exclude_paths.len(), config.exclude_paths.len());

        let empty = ScanConfig::from(&ScanSettings::default()).with_quick_scan_excludes();
        for prefix in QUICK_SCAN_EXCLUDE_PREFIXES {
            assert!(empty.exclude_paths.contains(&PathBuf::from(prefix)));
        }
    }

    #[test]
    fn quick_targets_are_unique_and_existing() {
        let targets = crate::paths::quick_scan_targets();
        assert!(!targets.is_empty());
        let mut unique = targets.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), targets.len());
        assert!(targets.iter().all(|path| path.is_dir()));
    }
}
