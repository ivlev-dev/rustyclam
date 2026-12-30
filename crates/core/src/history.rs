use crate::error::{CoreError, Result};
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
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let data = std::fs::read_to_string(&self.path)?;
        if data.trim().is_empty() {
            return Ok(Vec::new());
        }
        let mut reports: Vec<ScanReport> = serde_json::from_str(&data)?;
        reports.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        Ok(reports)
    }

    pub fn append(&self, report: &ScanReport) -> Result<()> {
        let mut reports = match self.load() {
            Ok(reports) => reports,
            Err(_) => Vec::new(),
        };
        if let Some(existing) = reports.iter_mut().find(|item| item.id == report.id) {
            *existing = report.clone();
        } else {
            reports.insert(0, report.clone());
        }
        reports.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        reports.truncate(MAX_HISTORY_ENTRIES);
        self.write(&reports)
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let mut reports = self.load()?;
        let before = reports.len();
        reports.retain(|item| item.id != id);
        if before == reports.len() {
            return Err(CoreError::NotFound(id.to_string()));
        }
        self.write(&reports)
    }

    pub fn clear(&self) -> Result<()> {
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
        assert!(matches!(store.remove("missing"), Err(CoreError::NotFound(_))));
        store.clear().unwrap();
        assert!(store.load().unwrap().is_empty());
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
