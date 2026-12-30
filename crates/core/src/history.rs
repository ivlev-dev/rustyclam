use crate::error::{CoreError, Result};
use crate::fsutil::set_mode;
use crate::types::ScanReport;
use std::path::{Path, PathBuf};

pub const MAX_HISTORY_ENTRIES: usize = 200;

#[derive(Debug, Clone)]
pub struct HistoryStore {
    path: PathBuf,
}

impl HistoryStore {
    pub fn new(path: PathBuf) -> Self {
        HistoryStore { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<Vec<ScanReport>> {
        match std::fs::symlink_metadata(&self.path) {
            Ok(metadata) => {
                if !metadata.file_type().is_file() {
                    return Err(CoreError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "history path is not a regular file",
                    )));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(CoreError::Io(error)),
        }
        let data = std::fs::read(&self.path)?;
        if data.iter().all(|byte| byte.is_ascii_whitespace()) {
            return Ok(Vec::new());
        }
        let mut reports: Vec<ScanReport> = serde_json::from_slice(&data)?;
        reports.sort_by_key(|report| std::cmp::Reverse(report.started_at));
        Ok(reports)
    }

    fn corrupt_backup_path(&self) -> PathBuf {
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        let file_name = self
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| String::from("history.json"));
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

    fn lock_exclusive(&self) -> Result<std::fs::File> {
        let parent = self
            .path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(parent)?;
        let mut lock_name = self.path.as_os_str().to_os_string();
        lock_name.push(".lock");
        let lock_path = PathBuf::from(lock_name);
        let mut options = std::fs::OpenOptions::new();
        options.create(true).read(true).write(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let file = options.open(&lock_path)?;
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            let ret = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
            if ret != 0 {
                return Err(CoreError::Io(std::io::Error::last_os_error()));
            }
        }
        #[cfg(not(unix))]
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock) => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(std::fs::TryLockError::Error(error)) => return Err(CoreError::Io(error)),
            }
        }
        set_mode(&lock_path, 0o600);
        Ok(file)
    }

    pub fn append(&self, report: &ScanReport) -> Result<()> {
        let _lock = self.lock_exclusive()?;
        let mut reports = match self.load() {
            Ok(reports) => reports,
            Err(CoreError::Serde(_)) => {
                let backup = self.corrupt_backup_path();
                std::fs::rename(&self.path, &backup)?;
                Vec::new()
            }
            Err(error) => return Err(error),
        };
        if let Some(existing) = reports.iter_mut().find(|item| item.id == report.id) {
            *existing = report.clone();
        } else {
            reports.insert(0, report.clone());
        }
        reports.sort_by_key(|item| std::cmp::Reverse(item.started_at));
        reports.truncate(MAX_HISTORY_ENTRIES);
        self.write(&reports)
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let _lock = self.lock_exclusive()?;
        let mut reports = self.load()?;
        let before = reports.len();
        reports.retain(|item| item.id != id);
        if before == reports.len() {
            return Err(CoreError::NotFound(id.to_string()));
        }
        self.write(&reports)
    }

    pub fn clear(&self) -> Result<()> {
        let _lock = self.lock_exclusive()?;
        self.write(&[])
    }

    fn write(&self, reports: &[ScanReport]) -> Result<()> {
        let payload = serde_json::to_vec_pretty(reports)?;
        crate::fsutil::write_private_atomic(&self.path, &payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Detection, ScanStatus};
    use chrono::{TimeZone, Utc};

    fn report(id: &str, seconds: i64) -> ScanReport {
        let started_at = Utc.timestamp_opt(seconds, 0).unwrap();
        ScanReport {
            id: id.to_string(),
            started_at,
            finished_at: started_at,
            duration_ms: 42,
            targets: vec![PathBuf::from("/tmp")],
            files_scanned: 1,
            bytes_scanned: 10,
            detections: vec![Detection {
                path: PathBuf::from("/tmp/eicar.com"),
                signature: "Eicar-Test-Signature".to_string(),
            }],
            errors: 0,
            status: ScanStatus::ThreatsFound,
            engine_version: "1.5.5".to_string(),
            database_version: "28215".to_string(),
            signatures: 1,
        }
    }

    fn temp_store(name: &str) -> HistoryStore {
        let base = std::env::temp_dir().join(format!(
            "rustyclam-history-test-{}-{}-{}",
            name,
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&base).unwrap();
        HistoryStore::new(base.join("history.json"))
    }

    #[test]
    fn empty_history_lists_nothing() {
        let store = temp_store("empty");
        assert!(store.load().unwrap().is_empty());
    }

    #[test]
    fn append_sorts_newest_first() {
        let store = temp_store("sorted");
        store.append(&report("old", 100)).unwrap();
        store.append(&report("new", 200)).unwrap();
        store.append(&report("mid", 150)).unwrap();
        let items = store.load().unwrap();
        let ids: Vec<&str> = items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, vec!["new", "mid", "old"]);
    }

    #[test]
    fn append_same_id_updates_in_place() {
        let store = temp_store("update");
        store.append(&report("scan-1", 100)).unwrap();
        let mut updated = report("scan-1", 100);
        updated.files_scanned = 99;
        store.append(&updated).unwrap();
        let items = store.load().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].files_scanned, 99);
    }

    #[test]
    fn remove_and_clear() {
        let store = temp_store("remove");
        store.append(&report("a", 1)).unwrap();
        store.append(&report("b", 2)).unwrap();
        store.remove("a").unwrap();
        assert_eq!(store.load().unwrap().len(), 1);
        assert!(matches!(
            store.remove("missing"),
            Err(CoreError::NotFound(_))
        ));
        store.clear().unwrap();
        assert!(store.load().unwrap().is_empty());
    }

    #[test]
    fn concurrent_appends_keep_all_entries() {
        let store = temp_store("concurrent");
        let mut handles = Vec::new();
        for index in 0..8 {
            let store = store.clone();
            handles.push(std::thread::spawn(move || {
                store
                    .append(&report(&format!("scan-{index}"), 100 + index))
                    .unwrap();
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        let items = store.load().unwrap();
        assert_eq!(items.len(), 8);
    }

    #[test]
    fn append_preserves_corrupted_history_as_backup() {
        let store = temp_store("corrupt");
        let corrupt = b"{ broken json";
        std::fs::write(store.path(), corrupt).unwrap();
        store.append(&report("fresh", 300)).unwrap();
        let items = store.load().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "fresh");
        let parent = store.path().parent().unwrap();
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
        assert_eq!(std::fs::read(&backups[0]).unwrap(), corrupt);
    }

    #[cfg(unix)]
    #[test]
    fn load_rejects_symlink_history() {
        use std::os::unix::fs::symlink;
        let store = temp_store("symlink");
        let target = store.path().parent().unwrap().join("target.json");
        std::fs::write(&target, b"[]").unwrap();
        symlink(&target, store.path()).unwrap();
        assert!(store.load().is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"[]");
    }

    #[test]
    fn history_is_truncated_to_limit() {
        let store = temp_store("limit");
        let mut reports = Vec::new();
        for index in 0..(MAX_HISTORY_ENTRIES as i64 + 5) {
            reports.push(report(&format!("scan-{index}"), index));
        }
        let payload = serde_json::to_vec(&reports).unwrap();
        std::fs::write(store.path(), payload).unwrap();
        store.append(&report("latest", 10_000)).unwrap();
        let items = store.load().unwrap();
        assert_eq!(items.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(items[0].id, "latest");
    }
}
