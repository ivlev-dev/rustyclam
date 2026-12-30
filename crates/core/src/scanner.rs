use crate::clamav::ClamEngine;
use crate::error::Result;
use crate::types::{Detection, ScanConfig, ScanEvent, ScanReport, ScanStatus};
use chrono::Utc;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct ScanRequest {
    pub targets: Vec<PathBuf>,
    pub config: ScanConfig,
    pub database_path: PathBuf,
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

fn is_excluded(path: &Path, config: &ScanConfig) -> bool {
    config
        .exclude_paths
        .iter()
        .any(|excluded| !excluded.as_os_str().is_empty() && path.starts_with(excluded))
}

pub fn collect_files(targets: &[PathBuf], config: &ScanConfig) -> Vec<PathBuf> {
    collect_files_cancellable(targets, config, None)
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

pub fn collect_files_cancellable(
    targets: &[PathBuf],
    config: &ScanConfig,
    cancel: Option<&AtomicBool>,
) -> Vec<PathBuf> {
    let max_bytes = config.max_file_size_mb.saturating_mul(1024 * 1024);
    let mut files = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for target in targets {
        if is_cancelled(cancel) {
            break;
        }
        if is_excluded(target, config) {
            continue;
        }
        let metadata = match std::fs::symlink_metadata(target) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if metadata.file_type().is_file() {
            if metadata.len() <= max_bytes {
                files.push(target.clone());
            }
            continue;
        }
        if metadata.file_type().is_symlink() && !config.follow_symlinks {
            continue;
        }
        if !metadata.is_dir() && !metadata.file_type().is_symlink() {
            continue;
        }
        let walker = WalkDir::new(target)
            .follow_links(config.follow_symlinks)
            .into_iter()
            .filter_entry(|entry| {
                if entry.depth() == 0 {
                    return true;
                }
                let path = entry.path();
                if is_excluded(path, config) {
                    return false;
                }
                if entry.file_type().is_symlink() && !config.follow_symlinks {
                    return false;
                }
                true
            });
        for entry in walker.flatten() {
            if is_cancelled(cancel) {
                return files;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path().to_path_buf();
            if is_excluded(&path, config) {
                continue;
            }
            if let Ok(metadata) = entry.metadata() {
                if metadata.len() > max_bytes {
                    continue;
                }
            }
            if seen.insert(path.clone()) {
                files.push(path);
            }
        }
    }
    files
}

pub fn scan<F>(
    request: &ScanRequest,
    cancel: &AtomicBool,
    on_event: &mut F,
) -> Result<ScanReport>
where
    F: FnMut(ScanEvent),
{
    let engine = ClamEngine::load(&request.database_path, &request.config)?;
    Ok(scan_with_engine(
        &engine,
        &request.targets,
        &request.config,
        cancel,
        on_event,
    ))
}

pub fn scan_with_engine<F>(
    engine: &ClamEngine,
    targets: &[PathBuf],
    config: &ScanConfig,
    cancel: &AtomicBool,
    on_event: &mut F,
) -> ScanReport
where
    F: FnMut(ScanEvent),
{
    let started_at = Utc::now();
    let timer = Instant::now();
    on_event(ScanEvent::Preparing {
        targets: targets.to_vec(),
    });
    let info = engine.info().clone();

    let files = collect_files_cancellable(targets, config, Some(cancel));
    let total = files.len() as u64;
    on_event(ScanEvent::Started {
        total_files: total,
        targets: targets.to_vec(),
    });

    let mut files_scanned: u64 = 0;
    let mut bytes_scanned: u64 = 0;
    let mut detections: Vec<Detection> = Vec::new();
    let mut errors: u64 = 0;
    let mut cancelled = false;

    for path in &files {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        match engine.scan_file_with_config(path, config) {
            Ok(result) => {
                files_scanned += 1;
                bytes_scanned = bytes_scanned.saturating_add(result.scanned_bytes);
                if result.infected {
                    let detection = Detection {
                        path: path.clone(),
                        signature: result
                            .signature
                            .unwrap_or_else(|| String::from("Unknown")),
                    };
                    detections.push(detection.clone());
                    on_event(ScanEvent::Detected { detection });
                }
            }
            Err(error) => {
                errors += 1;
                on_event(ScanEvent::Warning {
                    path: Some(path.clone()),
                    message: error.to_string(),
                });
            }
        }
        on_event(ScanEvent::Progress {
            done: files_scanned + errors,
            total,
            current: path.clone(),
            bytes: bytes_scanned,
        });
    }

    if !cancelled
        && cancel.load(Ordering::Relaxed)
        && (total == 0 || files_scanned + errors < total)
    {
        cancelled = true;
    }
    let finished_at = Utc::now();
    let status = if cancelled {
        ScanStatus::Cancelled
    } else if !detections.is_empty() {
        ScanStatus::ThreatsFound
    } else {
        ScanStatus::Clean
    };

    let report = ScanReport {
        id: new_scan_id(),
        started_at,
        finished_at,
        duration_ms: timer.elapsed().as_millis() as u64,
        targets: targets.to_vec(),
        files_scanned,
        bytes_scanned,
        detections,
        errors,
        status,
        engine_version: info.clamav_version,
        database_version: info.database_version,
        signatures: info.signatures,
    };
    on_event(ScanEvent::Finished {
        report: report.clone(),
    });
    report
}

pub fn scan_with_engine_parallel<F>(
    engine: &ClamEngine,
    targets: &[PathBuf],
    config: &ScanConfig,
    cancel: &AtomicBool,
    workers: usize,
    on_event: &mut F,
) -> ScanReport
where
    F: FnMut(ScanEvent) + Send,
{
    let workers = workers.max(1);
    if workers == 1 {
        return scan_with_engine(engine, targets, config, cancel, on_event);
    }
    let started_at = Utc::now();
    let timer = Instant::now();
    on_event(ScanEvent::Preparing {
        targets: targets.to_vec(),
    });
    let info = engine.info().clone();
    let files = collect_files_cancellable(targets, config, Some(cancel));
    let total = files.len() as u64;
    on_event(ScanEvent::Started {
        total_files: total,
        targets: targets.to_vec(),
    });

    let mut files_scanned_count: u64 = 0;
    let mut bytes_count: u64 = 0;
    let mut errors_count: u64 = 0;
    let mut detections: Vec<Detection> = Vec::new();
    let mut cancelled = false;

    if total > 0 {
        let next_index = AtomicUsize::new(0);
        let files_scanned = AtomicU64::new(0);
        let bytes_scanned = AtomicU64::new(0);
        let errors = AtomicU64::new(0);
        let ref_failed = AtomicBool::new(false);
        let detections_shared: Mutex<Vec<Detection>> = Mutex::new(Vec::new());
        let active_workers = (workers as u64).min(total).max(1) as usize;
        {
            let sink: Mutex<&mut F> = Mutex::new(on_event);
            std::thread::scope(|scope| {
                for _ in 0..active_workers {
                    scope.spawn(|| {
                        let Ok(_thread_ref) = engine.thread_ref() else {
                            ref_failed.store(true, Ordering::Relaxed);
                            return;
                        };
                        loop {
                            if cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            let index = next_index.fetch_add(1, Ordering::Relaxed);
                            let Some(path) = files.get(index) else {
                                break;
                            };
                            match engine.scan_file_with_config(path, config) {
                                Ok(result) => {
                                    files_scanned.fetch_add(1, Ordering::Relaxed);
                                    bytes_scanned.fetch_add(result.scanned_bytes, Ordering::Relaxed);
                                    if result.infected {
                                        let detection = Detection {
                                            path: path.clone(),
                                            signature: result
                                                .signature
                                                .unwrap_or_else(|| String::from("Unknown")),
                                        };
                                        detections_shared
                                            .lock()
                                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                                            .push(detection.clone());
                                        let mut sink = sink
                                            .lock()
                                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                                        (*sink)(ScanEvent::Detected { detection });
                                    }
                                }
                                Err(error) => {
                                    errors.fetch_add(1, Ordering::Relaxed);
                                    let mut sink = sink
                                        .lock()
                                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                                    (*sink)(ScanEvent::Warning {
                                        path: Some(path.clone()),
                                        message: error.to_string(),
                                    });
                                }
                            }
                            let done =
                                files_scanned.load(Ordering::Relaxed) + errors.load(Ordering::Relaxed);
                            let mut sink = sink
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            (*sink)(ScanEvent::Progress {
                                done,
                                total,
                                current: path.clone(),
                                bytes: bytes_scanned.load(Ordering::Relaxed),
                            });
                        }
                    });
                }
            });
        }
        files_scanned_count = files_scanned.load(Ordering::Relaxed);
        bytes_count = bytes_scanned.load(Ordering::Relaxed);
        errors_count = errors.load(Ordering::Relaxed);
        if ref_failed.load(Ordering::Relaxed) {
            let missing = total.saturating_sub(files_scanned_count + errors_count);
            errors_count += missing;
        }
        detections = detections_shared
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        detections.sort_by(|a, b| a.path.cmp(&b.path));
        let processed = files_scanned_count + errors_count;
        cancelled = cancel.load(Ordering::Relaxed) && processed < total;
    } else if cancel.load(Ordering::Relaxed) {
        cancelled = true;
    }

    let finished_at = Utc::now();
    let status = if cancelled {
        ScanStatus::Cancelled
    } else if !detections.is_empty() {
        ScanStatus::ThreatsFound
    } else {
        ScanStatus::Clean
    };
    let report = ScanReport {
        id: new_scan_id(),
        started_at,
        finished_at,
        duration_ms: timer.elapsed().as_millis() as u64,
        targets: targets.to_vec(),
        files_scanned: files_scanned_count,
        bytes_scanned: bytes_count,
        detections,
        errors: errors_count,
        status,
        engine_version: info.clamav_version,
        database_version: info.database_version,
        signatures: info.signatures,
    };
    on_event(ScanEvent::Finished {
        report: report.clone(),
    });
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clamav::EICAR_SIGNATURE;
    use crate::paths::database_path_candidates;
    use std::sync::atomic::AtomicBool;

    fn test_db() -> Option<PathBuf> {
        database_path_candidates().into_iter().find(|candidate| {
            candidate.is_dir()
                && std::fs::read_dir(candidate)
                    .map(|entries| {
                        entries.flatten().any(|entry| {
                            let name = entry.file_name().to_string_lossy().to_lowercase();
                            name.ends_with(".cvd") || name.ends_with(".cld")
                        })
                    })
                    .unwrap_or(false)
        })
    }

    fn work_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-scanner-{}-{}-{}",
            name,
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn collect_files_respects_excludes_and_size_limits() {
        let dir = work_dir("collect");
        let keep = dir.join("keep.txt");
        let big = dir.join("big.bin");
        let nested_dir = dir.join("skipme");
        std::fs::create_dir_all(&nested_dir).unwrap();
        std::fs::write(&keep, b"ok").unwrap();
        std::fs::write(&big, vec![0u8; 2048]).unwrap();
        std::fs::write(nested_dir.join("hidden.txt"), b"no").unwrap();

        let mut config = ScanConfig::default();
        config.max_file_size_mb = 1;
        config.exclude_paths = vec![nested_dir.clone()];

        let files = collect_files(&[dir.clone()], &config);
        assert!(files.contains(&keep));
        assert!(files.contains(&big));
        assert!(!files.iter().any(|path| path.starts_with(&nested_dir)));

        let small_config = ScanConfig {
            max_file_size_mb: 0,
            ..ScanConfig::default()
        };
        let files = collect_files(&[keep.clone()], &small_config);
        assert!(files.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_reports_clean_and_infected_files() {
        let Some(db) = test_db() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let dir = work_dir("scan");
        let clean = dir.join("clean.txt");
        let eicar = dir.join("eicar.com");
        std::fs::write(&clean, b"just some harmless text").unwrap();
        std::fs::write(&eicar, EICAR_SIGNATURE).unwrap();

        let request = ScanRequest {
            targets: vec![dir.clone()],
            config: ScanConfig::default(),
            database_path: db.clone(),
        };
        let cancel = AtomicBool::new(false);
        let mut events = Vec::new();
        let report = scan(&request, &cancel, &mut |event| events.push(event)).unwrap();

        assert_eq!(report.status, ScanStatus::ThreatsFound);
        assert_eq!(report.files_scanned, 2);
        assert_eq!(report.detections.len(), 1);
        assert_eq!(report.detections[0].path, eicar);
        assert_eq!(report.detections[0].signature, "Eicar-Test-Signature");
        assert!(report.signatures > 0);
        assert!(matches!(events.first(), Some(ScanEvent::Preparing { .. })));
        assert!(matches!(events.last(), Some(ScanEvent::Finished { .. })));
        assert!(events
            .iter()
            .any(|event| matches!(event, ScanEvent::Detected { .. })));

        let clean_request = ScanRequest {
            targets: vec![clean.clone()],
            config: ScanConfig::default(),
            database_path: db,
        };
        let report = scan(&clean_request, &cancel, &mut |_| {}).unwrap();
        assert_eq!(report.status, ScanStatus::Clean);
        assert_eq!(report.files_scanned, 1);
        assert!(report.detections.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancelled_scan_stops_before_processing_files() {
        let Some(db) = test_db() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let dir = work_dir("cancel");
        std::fs::write(dir.join("one.txt"), b"one").unwrap();
        std::fs::write(dir.join("two.txt"), b"two").unwrap();
        let request = ScanRequest {
            targets: vec![dir.clone()],
            config: ScanConfig::default(),
            database_path: db,
        };
        let cancel = AtomicBool::new(true);
        let report = scan(&request, &cancel, &mut |_| {}).unwrap();
        assert_eq!(report.status, ScanStatus::Cancelled);
        assert_eq!(report.files_scanned, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parallel_scan_finds_eicar_and_clean_files() {
        let Some(db) = test_db() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let dir = work_dir("parallel");
        std::fs::write(dir.join("clean.txt"), b"harmless text").unwrap();
        std::fs::write(dir.join("eicar.com"), EICAR_SIGNATURE).unwrap();
        for index in 0..8 {
            std::fs::write(dir.join(format!("note-{index}.txt")), b"plain text").unwrap();
        }
        let engine = ClamEngine::load(&db, &ScanConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);
        let mut events = Vec::new();
        let report = scan_with_engine_parallel(
            &engine,
            &[dir.clone()],
            &ScanConfig::default(),
            &cancel,
            4,
            &mut |event| events.push(event),
        );
        assert_eq!(report.status, ScanStatus::ThreatsFound);
        assert_eq!(report.files_scanned, 10);
        assert_eq!(report.detections.len(), 1);
        assert_eq!(report.detections[0].signature, "Eicar-Test-Signature");
        assert!(events
            .iter()
            .any(|event| matches!(event, ScanEvent::Detected { .. })));
        assert!(matches!(events.last(), Some(ScanEvent::Finished { .. })));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_without_database_returns_error() {
        let dir = work_dir("nodb");
        let request = ScanRequest {
            targets: vec![dir.clone()],
            config: ScanConfig::default(),
            database_path: dir.join("no-db"),
        };
        let cancel = AtomicBool::new(false);
        assert!(scan(&request, &cancel, &mut |_| {}).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
