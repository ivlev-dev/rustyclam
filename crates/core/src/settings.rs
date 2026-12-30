use crate::error::Result;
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
        if !self.path.exists() {
            return Ok(AppSettings::default());
        }
        let data = std::fs::read_to_string(&self.path)?;
        match serde_json::from_str(&data) {
            Ok(settings) => Ok(settings),
            Err(_) => Ok(AppSettings::default()),
        }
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
        let mut settings = AppSettings::default();
        settings.language = Language::Ru;
        settings.theme = ThemeMode::Dark;
        settings.notifications = false;
        settings.scan.scan_archives = false;
        settings.scan.exclude_paths = vec![PathBuf::from("/tmp/skip")];
        store.save(&settings).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded, settings);
    }

    #[test]
    fn corrupted_file_falls_back_to_defaults() {
        let path = temp_path("corrupted");
        std::fs::write(&path, b"{ not json").unwrap();
        let store = SettingsStore::new(path);
        let loaded = store.load().unwrap();
        assert_eq!(loaded.scan, crate::types::ScanSettings::default());
    }
}
