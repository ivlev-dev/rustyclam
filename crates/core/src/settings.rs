use crate::error::{CoreError, Result};
use crate::types::AppSettings;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: PathBuf) -> Self {
        SettingsStore { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<AppSettings> {
        match std::fs::symlink_metadata(&self.path) {
            Ok(metadata) => {
                if !metadata.file_type().is_file() {
                    return Err(CoreError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "settings path is not a regular file",
                    )));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(AppSettings::default());
            }
            Err(error) => return Err(CoreError::Io(error)),
        }
        let data = std::fs::read_to_string(&self.path)?;
        match serde_json::from_str(&data) {
            Ok(settings) => Ok(settings),
            Err(_) => {
                let backup = self.corrupt_backup_path();
                std::fs::rename(&self.path, &backup)?;
                Err(CoreError::CorruptedSettings(backup))
            }
        }
    }

    fn corrupt_backup_path(&self) -> PathBuf {
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        let file_name = self
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| String::from("settings.json"));
        let timestamp = chrono::Utc::now().timestamp();
        let candidate = parent.join(format!("{file_name}.corrupt-{timestamp}"));
        if !candidate.exists() {
            return candidate;
        }
        parent.join(format!(
            "{file_name}.corrupt-{timestamp}-{:08x}",
            rand::random::<u32>()
        ))
    }

    pub fn save(&self, settings: &AppSettings) -> Result<()> {
        let payload = serde_json::to_vec_pretty(settings)?;
        crate::fsutil::write_private_atomic(&self.path, &payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Language, ThemeMode};

    fn temp_path(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "rustyclam-settings-test-{}-{}-{}",
            name,
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&base).unwrap();
        base.join("settings.json")
    }

    #[test]
    fn load_missing_file_returns_defaults() {
        let path = temp_path("missing");
        let store = SettingsStore::new(path);
        let loaded = store.load().unwrap();
        assert_eq!(loaded.scan.max_file_size_mb, 100);
        assert_eq!(loaded.theme, ThemeMode::System);
    }

    #[test]
    fn save_and_load_roundtrip() {
        let path = temp_path("roundtrip");
        let store = SettingsStore::new(path);
        let mut settings = AppSettings {
            language: Language::Ru,
            theme: ThemeMode::Dark,
            notifications: false,
            ..AppSettings::default()
        };
        settings.scan.scan_archives = false;
        settings.scan.exclude_paths = vec![PathBuf::from("/tmp/skip")];
        store.save(&settings).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded, settings);
    }

    #[cfg(unix)]
    #[test]
    fn load_rejects_symlink_settings() {
        use std::os::unix::fs::symlink;
        let path = temp_path("symlink");
        let target = path.parent().unwrap().join("target.json");
        std::fs::write(&target, b"{}").unwrap();
        symlink(&target, &path).unwrap();
        let store = SettingsStore::new(path);
        assert!(store.load().is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"{}");
    }

    #[test]
    fn corrupted_file_is_quarantined_and_returns_error() {
        let path = temp_path("corrupted");
        std::fs::write(&path, b"{ not json").unwrap();
        let store = SettingsStore::new(path.clone());
        let error = store.load().unwrap_err();
        assert!(matches!(error, CoreError::CorruptedSettings(_)));
        assert!(error.to_string().contains(".corrupt-"));
        assert!(!path.exists());

        let parent = path.parent().unwrap();
        let backups: Vec<PathBuf> = std::fs::read_dir(parent)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|entry| {
                entry
                    .file_name()
                    .map(|name| name.to_string_lossy().contains(".corrupt-"))
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(std::fs::read(&backups[0]).unwrap(), b"{ not json");
        assert_eq!(store.load().unwrap(), AppSettings::default());
    }
}
