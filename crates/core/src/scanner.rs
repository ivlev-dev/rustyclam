use crate::clamav::ClamEngine;
use crate::error::Result;
use crate::types::{Detection, ScanConfig, ScanEvent, ScanReport, ScanStatus};
use chrono::Utc;
use rustyclam_protocol::max_threads;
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
    config.exclude_paths.iter().any(|excluded| {
        if excluded.as_os_str().is_empty() {
            return false;
        }
        if path.starts_with(excluded) {
            return true;
        }
        // Префиксные исключения вида "/tmp/systemd-private-" сопоставляются
        // как сырой префикс пути: Path::starts_with сравнивает только целые
        // компоненты и для динамических имён каталогов не подходит.
        let prefix_name = excluded.file_name().and_then(|name| name.to_str());
        if !prefix_name.is_some_and(|name| name.ends_with('-')) {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            path.as_os_str()
                .as_bytes()
                .starts_with(excluded.as_os_str().as_bytes())
        }
        #[cfg(not(unix))]
        {
            path.to_string_lossy()
                .starts_with(excluded.to_string_lossy().as_ref())
        }
    })
}

fn is_not_found_error(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
}

fn is_vanished_file(path: &Path) -> bool {
    matches!(
        std::fs::symlink_metadata(path),
        Err(ref error) if error.kind() == std::io::ErrorKind::NotFound
    )
}

pub fn collect_files(targets: &[PathBuf], config: &ScanConfig) -> Vec<PathBuf> {
    collect_files_cancellable(targets, config, None)
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

struct CollectionResult {
    files: Vec<PathBuf>,
    errors: u64,
    truncated: bool,
}

fn collect_files_detailed(
    targets: &[PathBuf],
    config: &ScanConfig,
    cancel: Option<&AtomicBool>,
) -> CollectionResult {
    let max_bytes = config.max_file_size_mb.saturating_mul(1024 * 1024);
    let max_count = if config.max_file_count == 0 {
        usize::MAX
    } else {
        usize::try_from(config.max_file_count).unwrap_or(usize::MAX)
    };
    let mut result = CollectionResult {
        files: Vec::new(),
        errors: 0,
        truncated: false,
    };
    let mut seen: HashSet<PathBuf> = HashSet::new();
    'targets: for target in targets {
        if is_cancelled(cancel) {
            break;
        }
        if is_excluded(target, config) {
            continue;
        }
        let metadata = match std::fs::symlink_metadata(target) {
            Ok(metadata) => metadata,
            Err(_) => {
                result.errors += 1;
                continue;
            }
        };
        if metadata.file_type().is_file() {
            if metadata.len() <= max_bytes && seen.insert(target.clone()) {
                if result.files.len() >= max_count {
                    result.truncated = true;
                    break 'targets;
                }
                result.files.push(target.clone());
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
        for entry in walker {
            if is_cancelled(cancel) {
                break 'targets;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    if !error.io_error().is_some_and(is_not_found_error) {
                        result.errors += 1;
                    }
                    continue;
                }
            };
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path().to_path_buf();
            if is_excluded(&path, config) {
                continue;
            }
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(error) if error.io_error().is_some_and(is_not_found_error) => continue,
                Err(_) => {
                    result.errors += 1;
                    continue;
                }
            };
            if metadata.len() > max_bytes {
                continue;
            }
            if seen.insert(path.clone()) {
                if result.files.len() >= max_count {
                    result.truncated = true;
                    break 'targets;
                }
                result.files.push(path);
            }
        }
    }
    result
}

pub fn collect_files_cancellable(
    targets: &[PathBuf],
    config: &ScanConfig,
    cancel: Option<&AtomicBool>,
) -> Vec<PathBuf> {
    collect_files_detailed(targets, config, cancel).files
}

pub fn scan<F>(request: &ScanRequest, cancel: &AtomicBool, on_event: &mut F) -> Result<ScanReport>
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

fn classify_status(
    cancelled: bool,
    detections: &[Detection],
    files_scanned: u64,
    errors: u64,
) -> ScanStatus {
    if cancelled {
        ScanStatus::Cancelled
    } else if !detections.is_empty() {
        ScanStatus::ThreatsFound
    } else if errors > 0 && files_scanned == 0 {
        ScanStatus::Failed
    } else if errors > 0 {
        ScanStatus::CompletedWithErrors
    } else {
        ScanStatus::Clean
    }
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
    let config = config.sanitized();
    let started_at = Utc::now();
    let timer = Instant::now();
    on_event(ScanEvent::Preparing {
        targets: targets.to_vec(),
    });
    let info = engine.info().clone();

    let CollectionResult {
        files,
        errors: collection_errors,
        truncated,
    } = collect_files_detailed(targets, &config, Some(cancel));
    let total = files.len() as u64;
    on_event(ScanEvent::Started {
        total_files: total,
        targets: targets.to_vec(),
    });
    let mut errors: u64 = collection_errors;
    if collection_errors > 0 {
        on_event(ScanEvent::Warning {
            path: None,
            message: format!(
                "ошибки при обходе целей: {collection_errors} (часть путей недоступна)"
            ),
        });
    }
    if truncated {
        errors += 1;
        on_event(ScanEvent::Warning {
            path: None,
            message: format!(
                "достигнут лимит количества файлов ({}), часть файлов пропущена",
                config.max_file_count
            ),
        });
    }

    let mut files_scanned: u64 = 0;
    let mut bytes_scanned: u64 = 0;
    let mut detections: Vec<Detection> = Vec::new();
    let mut cancelled = false;
    let prepared = engine.prepare_scan(&config);

    for path in &files {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let result = engine.scan_file_prepared_cancellable(path, &prepared, Some(cancel));
        let stopped = cancel.load(Ordering::Relaxed);
        match result {
            Ok(result) => {
                if !stopped {
                    files_scanned += 1;
                    bytes_scanned = bytes_scanned.saturating_add(result.scanned_bytes);
                }
                if result.infected {
                    let detection = Detection {
                        path: path.clone(),
                        signature: result.signature.unwrap_or_else(|| String::from("Unknown")),
                    };
                    detections.push(detection.clone());
                    on_event(ScanEvent::Detected { detection });
                }
            }
            Err(error) => {
                if !stopped && !is_vanished_file(path) {
                    errors += 1;
                    on_event(ScanEvent::Warning {
                        path: Some(path.clone()),
                        message: error.to_string(),
                    });
                }
            }
        }
        if stopped {
            cancelled = true;
            break;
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
    let status = classify_status(cancelled, &detections, files_scanned, errors);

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

fn clamp_workers(workers: usize) -> usize {
    workers.clamp(1, max_threads() as usize)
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
    let config = config.sanitized();
    let workers = clamp_workers(workers);
    if workers == 1 {
        return scan_with_engine(engine, targets, &config, cancel, on_event);
    }
    let started_at = Utc::now();
    let timer = Instant::now();
    on_event(ScanEvent::Preparing {
        targets: targets.to_vec(),
    });
    let info = engine.info().clone();
    let CollectionResult {
        files,
        errors: collection_errors,
        truncated,
    } = collect_files_detailed(targets, &config, Some(cancel));
    let total = files.len() as u64;
    on_event(ScanEvent::Started {
        total_files: total,
        targets: targets.to_vec(),
    });
    let mut errors_count: u64 = collection_errors;
    if collection_errors > 0 {
        on_event(ScanEvent::Warning {
            path: None,
            message: format!(
                "ошибки при обходе целей: {collection_errors} (часть путей недоступна)"
            ),
        });
    }
    if truncated {
        errors_count += 1;
        on_event(ScanEvent::Warning {
            path: None,
            message: format!(
                "достигнут лимит количества файлов ({}), часть файлов пропущена",
                config.max_file_count
            ),
        });
    }

    let mut files_scanned_count: u64 = 0;
    let mut bytes_count: u64 = 0;
    let mut detections: Vec<Detection> = Vec::new();
    let mut cancelled = false;

    if total > 0 {
        let next_index = AtomicUsize::new(0);
        let files_scanned = AtomicU64::new(0);
        let bytes_scanned = AtomicU64::new(0);
        let errors = AtomicU64::new(0);
        let ref_failures = AtomicU64::new(0);
        let detections_shared: Mutex<Vec<Detection>> = Mutex::new(Vec::new());
        let active_workers = (workers as u64).min(total).max(1) as usize;
        let prepared = engine.prepare_scan(&config);
        {
            let sink: Mutex<&mut F> = Mutex::new(on_event);
            std::thread::scope(|scope| {
                for _ in 0..active_workers {
                    scope.spawn(|| {
                        let Ok(_thread_ref) = engine.thread_ref() else {
                            ref_failures.fetch_add(1, Ordering::Relaxed);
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
                            let result = engine.scan_file_prepared_cancellable(
                                path,
                                &prepared,
                                Some(cancel),
                            );
                            let stopped = cancel.load(Ordering::Relaxed);
                            match result {
                                Ok(result) => {
                                    if !stopped {
                                        files_scanned.fetch_add(1, Ordering::Relaxed);
                                        bytes_scanned
                                            .fetch_add(result.scanned_bytes, Ordering::Relaxed);
                                    }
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
                                    if !stopped && !is_vanished_file(path) {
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
                            }
                            if stopped {
                                break;
                            }
                            let done = files_scanned.load(Ordering::Relaxed)
                                + errors.load(Ordering::Relaxed);
                            let mut sink =
                                sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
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
        let mut scan_errors = errors.load(Ordering::Relaxed);
        let ref_failure_count = ref_failures.load(Ordering::Relaxed);
        if ref_failure_count > 0 {
            let missing = total.saturating_sub(files_scanned_count + scan_errors);
            scan_errors += missing.max(1);
        }
        detections = detections_shared
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        detections.sort_by(|a, b| a.path.cmp(&b.path));
        let processed = files_scanned_count + scan_errors;
        cancelled = cancel.load(Ordering::Relaxed) && processed < total;
        errors_count += scan_errors;
    } else if cancel.load(Ordering::Relaxed) {
        cancelled = true;
    }

    let finished_at = Utc::now();
    let status = classify_status(cancelled, &detections, files_scanned_count, errors_count);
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

        let config = ScanConfig {
            max_file_size_mb: 1,
            exclude_paths: vec![nested_dir.clone()],
            ..ScanConfig::default()
        };

        let files = collect_files(std::slice::from_ref(&dir), &config);
        assert!(files.contains(&keep));
        assert!(files.contains(&big));
        assert!(!files.iter().any(|path| path.starts_with(&nested_dir)));

        let small_config = ScanConfig {
            max_file_size_mb: 0,
            ..ScanConfig::default()
        };
        let files = collect_files(std::slice::from_ref(&keep), &small_config);
        assert!(files.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quick_scan_excludes_match_dynamic_tmp_names() {
        let config = ScanConfig::default().with_quick_scan_excludes();
        assert!(is_excluded(
            Path::new("/tmp/systemd-private-0123-ssh.service/file"),
            &config
        ));
        assert!(is_excluded(Path::new("/tmp/snap-private-tmp"), &config));
        assert!(is_excluded(Path::new("/tmp/snap-private-tmp/x"), &config));
        assert!(is_excluded(Path::new("/tmp/clamav-abc.tmp"), &config));
        assert!(!is_excluded(Path::new("/tmp/regular.txt"), &config));

        let custom = ScanConfig {
            exclude_paths: vec![PathBuf::from("/home/user/.cache")],
            ..ScanConfig::default()
        };
        assert!(!is_excluded(Path::new("/home/user/.cache2/file"), &custom));
    }

    #[test]
    fn vanished_file_predicate_ignores_only_not_found() {
        let dir = work_dir("vanished");
        let file = dir.join("gone.txt");
        std::fs::write(&file, b"data").unwrap();
        assert!(!is_vanished_file(&file));
        std::fs::remove_file(&file).unwrap();
        assert!(is_vanished_file(&file));
        assert!(is_not_found_error(&std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "gone"
        )));
        assert!(!is_not_found_error(&std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "denied"
        )));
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
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ScanEvent::Detected { .. }))
        );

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
            std::slice::from_ref(&dir),
            &ScanConfig::default(),
            &cancel,
            4,
            &mut |event| events.push(event),
        );
        assert_eq!(report.status, ScanStatus::ThreatsFound);
        assert_eq!(report.files_scanned, 10);
        assert_eq!(report.detections.len(), 1);
        assert_eq!(report.detections[0].signature, "Eicar-Test-Signature");
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ScanEvent::Detected { .. }))
        );
        assert!(matches!(events.last(), Some(ScanEvent::Finished { .. })));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn collect_files_respects_max_file_count() {
        let dir = work_dir("max-count");
        for index in 0..6 {
            std::fs::write(dir.join(format!("file-{index}.txt")), b"data").unwrap();
        }
        let config = ScanConfig {
            max_file_count: 3,
            ..ScanConfig::default()
        };
        let files = collect_files(std::slice::from_ref(&dir), &config);
        assert_eq!(files.len(), 3);
        let mut unique = files.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 3);

        let zero = ScanConfig {
            max_file_count: 0,
            ..ScanConfig::default()
        };
        assert_eq!(collect_files(std::slice::from_ref(&dir), &zero).len(), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    fn is_root() -> bool {
        unsafe { libc::geteuid() == 0 }
    }

    #[cfg(unix)]
    fn set_permissions(path: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_file_yields_failed_status() {
        if is_root() {
            eprintln!("пропуск: тест не запускается от root");
            return;
        }
        let Some(db) = test_db() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let dir = work_dir("failed");
        let denied = dir.join("denied.txt");
        std::fs::write(&denied, b"secret").unwrap();
        set_permissions(&denied, 0o000);
        let engine = ClamEngine::load(&db, &ScanConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);

        let sequential = scan_with_engine(
            &engine,
            std::slice::from_ref(&dir),
            &ScanConfig::default(),
            &cancel,
            &mut |_| {},
        );
        assert_eq!(sequential.status, ScanStatus::Failed);
        assert_eq!(sequential.files_scanned, 0);
        assert_eq!(sequential.errors, 1);
        assert!(sequential.detections.is_empty());

        let parallel = scan_with_engine_parallel(
            &engine,
            std::slice::from_ref(&dir),
            &ScanConfig::default(),
            &cancel,
            4,
            &mut |_| {},
        );
        assert_eq!(parallel.status, ScanStatus::Failed);
        assert_eq!(parallel.files_scanned, 0);
        assert_eq!(parallel.errors, 1);
        assert!(parallel.detections.is_empty());

        set_permissions(&denied, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn partial_errors_yield_completed_with_errors() {
        if is_root() {
            eprintln!("пропуск: тест не запускается от root");
            return;
        }
        let Some(db) = test_db() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let dir = work_dir("partial");
        std::fs::write(dir.join("clean.txt"), b"harmless").unwrap();
        let denied = dir.join("denied.txt");
        std::fs::write(&denied, b"secret").unwrap();
        set_permissions(&denied, 0o000);
        let engine = ClamEngine::load(&db, &ScanConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);

        let sequential = scan_with_engine(
            &engine,
            std::slice::from_ref(&dir),
            &ScanConfig::default(),
            &cancel,
            &mut |_| {},
        );
        assert_eq!(sequential.status, ScanStatus::CompletedWithErrors);
        assert_eq!(sequential.files_scanned, 1);
        assert_eq!(sequential.errors, 1);

        let parallel = scan_with_engine_parallel(
            &engine,
            std::slice::from_ref(&dir),
            &ScanConfig::default(),
            &cancel,
            4,
            &mut |_| {},
        );
        assert_eq!(parallel.status, ScanStatus::CompletedWithErrors);
        assert_eq!(parallel.files_scanned, 1);
        assert_eq!(parallel.errors, 1);

        set_permissions(&denied, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parallel_and_sequential_scans_agree() {
        let Some(db) = test_db() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let dir = work_dir("parity");
        std::fs::write(dir.join("clean.txt"), b"harmless text").unwrap();
        std::fs::write(dir.join("eicar.com"), EICAR_SIGNATURE).unwrap();
        for index in 0..6 {
            std::fs::write(dir.join(format!("note-{index}.txt")), b"plain text").unwrap();
        }
        let engine = ClamEngine::load(&db, &ScanConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);
        let mut sequential = scan_with_engine(
            &engine,
            std::slice::from_ref(&dir),
            &ScanConfig::default(),
            &cancel,
            &mut |_| {},
        );
        let mut parallel = scan_with_engine_parallel(
            &engine,
            std::slice::from_ref(&dir),
            &ScanConfig::default(),
            &cancel,
            4,
            &mut |_| {},
        );
        sequential.detections.sort_by(|a, b| a.path.cmp(&b.path));
        parallel.detections.sort_by(|a, b| a.path.cmp(&b.path));
        assert_eq!(sequential.status, parallel.status);
        assert_eq!(sequential.files_scanned, parallel.files_scanned);
        assert_eq!(sequential.errors, parallel.errors);
        assert_eq!(sequential.detections, parallel.detections);
        assert_eq!(sequential.status, ScanStatus::ThreatsFound);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_target_reports_failure_not_clean() {
        let Some(db) = test_db() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let engine = ClamEngine::load(&db, &ScanConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);
        let missing = std::env::temp_dir().join(format!(
            "rustyclam-missing-target-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        let sequential = scan_with_engine(
            &engine,
            std::slice::from_ref(&missing),
            &ScanConfig::default(),
            &cancel,
            &mut |_| {},
        );
        assert_eq!(sequential.status, ScanStatus::Failed);
        assert!(sequential.errors > 0);
        assert_eq!(sequential.files_scanned, 0);
        let parallel = scan_with_engine_parallel(
            &engine,
            std::slice::from_ref(&missing),
            &ScanConfig::default(),
            &cancel,
            4,
            &mut |_| {},
        );
        assert_eq!(parallel.status, ScanStatus::Failed);
        assert!(parallel.errors > 0);
        assert_eq!(parallel.files_scanned, 0);
    }

    #[test]
    fn empty_directory_reports_clean() {
        let Some(db) = test_db() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let engine = ClamEngine::load(&db, &ScanConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);
        let dir = work_dir("empty");
        let sequential = scan_with_engine(
            &engine,
            std::slice::from_ref(&dir),
            &ScanConfig::default(),
            &cancel,
            &mut |_| {},
        );
        assert_eq!(sequential.status, ScanStatus::Clean);
        assert_eq!(sequential.files_scanned, 0);
        assert_eq!(sequential.errors, 0);
        let parallel = scan_with_engine_parallel(
            &engine,
            std::slice::from_ref(&dir),
            &ScanConfig::default(),
            &cancel,
            4,
            &mut |_| {},
        );
        assert_eq!(parallel.status, ScanStatus::Clean);
        assert_eq!(parallel.files_scanned, 0);
        assert_eq!(parallel.errors, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn max_file_count_truncation_is_not_clean() {
        let Some(db) = test_db() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let engine = ClamEngine::load(&db, &ScanConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);
        let dir = work_dir("truncated");
        for index in 0..6 {
            std::fs::write(dir.join(format!("file-{index}.txt")), b"data").unwrap();
        }
        let config = ScanConfig {
            max_file_count: 3,
            ..ScanConfig::default()
        };
        let mut events = Vec::new();
        let sequential = scan_with_engine(
            &engine,
            std::slice::from_ref(&dir),
            &config,
            &cancel,
            &mut |event| events.push(event),
        );
        assert_eq!(sequential.status, ScanStatus::CompletedWithErrors);
        assert_eq!(sequential.files_scanned, 3);
        assert!(sequential.errors >= 1);
        assert!(events.iter().any(|event| matches!(
            event,
            ScanEvent::Warning { message, .. } if message.contains("лимит")
        )));

        let mut parallel_events = Vec::new();
        let parallel = scan_with_engine_parallel(
            &engine,
            std::slice::from_ref(&dir),
            &config,
            &cancel,
            4,
            &mut |event| parallel_events.push(event),
        );
        assert_eq!(parallel.status, ScanStatus::CompletedWithErrors);
        assert_eq!(parallel.files_scanned, 3);
        assert!(parallel.errors >= 1);
        assert!(parallel_events.iter().any(|event| matches!(
            event,
            ScanEvent::Warning { message, .. } if message.contains("лимит")
        )));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_subdirectory_counts_as_error() {
        if is_root() {
            eprintln!("пропуск: тест не запускается от root");
            return;
        }
        let Some(db) = test_db() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let engine = ClamEngine::load(&db, &ScanConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);
        let dir = work_dir("unreadable-subdir");
        std::fs::write(dir.join("ok.txt"), b"harmless").unwrap();
        let denied = dir.join("denied");
        std::fs::create_dir_all(&denied).unwrap();
        std::fs::write(denied.join("hidden.txt"), b"secret").unwrap();
        set_permissions(&denied, 0o000);

        let sequential = scan_with_engine(
            &engine,
            std::slice::from_ref(&dir),
            &ScanConfig::default(),
            &cancel,
            &mut |_| {},
        );
        assert_eq!(sequential.status, ScanStatus::CompletedWithErrors);
        assert_eq!(sequential.files_scanned, 1);
        assert!(sequential.errors >= 1);

        let parallel = scan_with_engine_parallel(
            &engine,
            std::slice::from_ref(&dir),
            &ScanConfig::default(),
            &cancel,
            4,
            &mut |_| {},
        );
        assert_eq!(parallel.status, ScanStatus::CompletedWithErrors);
        assert_eq!(parallel.files_scanned, 1);
        assert!(parallel.errors >= 1);

        set_permissions(&denied, 0o700);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_sanitizes_zero_limits() {
        let Some(db) = test_db() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let engine = ClamEngine::load(&db, &ScanConfig::default()).unwrap();
        let cancel = AtomicBool::new(false);
        let dir = work_dir("sanitize");
        std::fs::write(dir.join("file.txt"), b"harmless").unwrap();
        let config = ScanConfig {
            max_file_size_mb: 0,
            max_file_count: 0,
            ..ScanConfig::default()
        };
        let sequential = scan_with_engine(
            &engine,
            std::slice::from_ref(&dir),
            &config,
            &cancel,
            &mut |_| {},
        );
        assert_eq!(sequential.status, ScanStatus::Clean);
        assert_eq!(sequential.files_scanned, 1);
        let parallel = scan_with_engine_parallel(
            &engine,
            std::slice::from_ref(&dir),
            &config,
            &cancel,
            4,
            &mut |_| {},
        );
        assert_eq!(parallel.status, ScanStatus::Clean);
        assert_eq!(parallel.files_scanned, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn workers_are_clamped_to_thread_limit() {
        assert_eq!(clamp_workers(0), 1);
        assert_eq!(clamp_workers(usize::MAX), max_threads() as usize);
        assert!(clamp_workers(100_000) <= max_threads() as usize);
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
