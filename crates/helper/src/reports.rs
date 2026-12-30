use rustyclam_protocol::ScanReport;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const MAX_REPORTS: usize = 200;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn open_tmp(dir: &Path, file_name: &str) -> io::Result<(PathBuf, File)> {
    for _ in 0..16 {
        let counter = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0);
        let tmp_path = dir.join(format!(
            ".{file_name}.tmp-{}-{}",
            std::process::id(),
            nanos ^ counter
        ));
        let mut options = OpenOptions::new();
        options
            .write(true)
            .create_new(true)
            .mode(0o644)
            .custom_flags(libc::O_NOFOLLOW);
        match options.open(&tmp_path) {
            Ok(file) => return Ok((tmp_path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "не удалось создать временный файл отчёта",
    ))
}

pub fn save_report(dir: &Path, report: &ScanReport) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    set_mode(dir, 0o755)?;
    let file_name = format!("{}.json", sanitize_id(&report.id));
    let final_path = dir.join(&file_name);
    let data = serde_json::to_vec_pretty(report).map_err(io::Error::other)?;
    let (tmp_path, mut file) = open_tmp(dir, &file_name)?;
    let write_result = (|| -> io::Result<()> {
        file.write_all(&data)?;
        file.sync_all()?;
        file.set_permissions(std::fs::Permissions::from_mode(0o644))?;
        Ok(())
    })();
    drop(file);
    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(error);
    }
    if let Err(error) = std::fs::rename(&tmp_path, &final_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(error);
    }
    set_mode(&final_path, 0o644)?;
    if let Ok(dir_file) = File::open(dir) {
        let _ = dir_file.sync_all();
    }
    prune_reports(dir, MAX_REPORTS)?;
    Ok(final_path)
}

pub fn prune_reports(dir: &Path, max_count: usize) -> io::Result<usize> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy().into_owned();
        if name.starts_with('.') || !name.ends_with(".json") {
            continue;
        }
        if entry
            .file_type()
            .map(|kind| kind.is_file())
            .unwrap_or(false)
        {
            names.push(name);
        }
    }
    names.sort();
    if names.len() <= max_count {
        return Ok(0);
    }
    let remove_count = names.len() - max_count;
    let mut removed = 0;
    for name in names.iter().take(remove_count) {
        if std::fs::remove_file(dir.join(name)).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

fn sanitize_id(id: &str) -> String {
    let cleaned: String = id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        String::from("report")
    } else {
        cleaned
    }
}

fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustyclam_protocol::ScanStatus;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "rustyclam-helper-reports-{}-{}-{}",
            name,
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ))
    }

    fn report(id: &str) -> ScanReport {
        let now = chrono::Utc::now();
        ScanReport {
            id: id.to_string(),
            started_at: now,
            finished_at: now,
            duration_ms: 1,
            targets: vec![PathBuf::from("/")],
            files_scanned: 3,
            bytes_scanned: 10,
            detections: Vec::new(),
            errors: 0,
            status: ScanStatus::Clean,
            engine_version: "1".to_string(),
            database_version: "1".to_string(),
            signatures: 1,
        }
    }

    #[test]
    fn saves_report_with_permissions_and_content() {
        let dir = temp_dir("save");
        let path = save_report(&dir, &report("scan-1")).unwrap();
        assert_eq!(path, dir.join("scan-1.json"));
        let data = std::fs::read_to_string(&path).unwrap();
        let parsed: ScanReport = serde_json::from_str(&data).unwrap();
        assert_eq!(parsed.files_scanned, 3);
        let dir_mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o755);
        let file_mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(file_mode, 0o644);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_keeps_newest_reports() {
        let dir = temp_dir("prune");
        std::fs::create_dir_all(&dir).unwrap();
        for index in 0..5 {
            let path = dir.join(format!("2026010100000{index}.json"));
            std::fs::write(&path, b"{}").unwrap();
        }
        std::fs::write(dir.join("ignore.txt"), b"x").unwrap();
        let removed = prune_reports(&dir, 2).unwrap();
        assert_eq!(removed, 3);
        let remaining: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".json"))
            .collect();
        assert_eq!(remaining.len(), 2);
        assert!(dir.join("20260101000003.json").exists());
        assert!(dir.join("20260101000004.json").exists());
        assert!(!dir.join("20260101000000.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_dir_prune_is_noop() {
        let dir = temp_dir("missing");
        assert_eq!(prune_reports(&dir, 200).unwrap(), 0);
    }

    #[test]
    fn save_report_does_not_follow_existing_symlink() {
        let dir = temp_dir("symlink");
        std::fs::create_dir_all(&dir).unwrap();
        let victim = dir.join("victim.txt");
        std::fs::write(&victim, b"keep").unwrap();
        std::os::unix::fs::symlink(&victim, dir.join("scan-1.json")).unwrap();
        let path = save_report(&dir, &report("scan-1")).unwrap();
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep");
        let metadata = std::fs::symlink_metadata(&path).unwrap();
        assert!(metadata.file_type().is_file());
        let leftovers = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with('.'))
            .count();
        assert_eq!(leftovers, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
