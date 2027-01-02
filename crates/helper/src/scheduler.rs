use crate::config::HelperConfig;
use crate::engine::EngineProvider;
use crate::reports;
use crate::signal;
use rustyclam_core::{Quarantine, ScanConfig, ScanEvent, scan_with_engine_parallel};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const STARTUP_DELAY: Duration = Duration::from_secs(60);
const ENGINE_RETRY_DELAY: Duration = Duration::from_secs(900);
const PROGRESS_LOG_INTERVAL: Duration = Duration::from_secs(60);

pub fn build_full_scan_excludes(config: &HelperConfig, runtime_dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut push_unique = |path: PathBuf| {
        if !path.as_os_str().is_empty() && !paths.contains(&path) {
            paths.push(path);
        }
    };
    for path in &config.exclude_paths {
        push_unique(path.clone());
    }
    for mandatory in ["/proc", "/sys", "/dev", "/run", "/var/lib/rustyclam"] {
        push_unique(PathBuf::from(mandatory));
    }
    push_unique(config.quarantine_dir.clone());
    push_unique(config.reports_dir.clone());
    push_unique(runtime_dir.to_path_buf());
    push_unique(config.resolve_database_path());
    push_unique(crate::engine::resolve_temp_dir(config, runtime_dir));
    paths
}

pub fn build_full_scan_config(config: &HelperConfig, runtime_dir: &Path) -> ScanConfig {
    ScanConfig {
        max_file_size_mb: config.max_scan_file_size_mb.max(1),
        max_file_count: 0,
        max_recursion: 64,
        scan_archives: true,
        heuristic: true,
        follow_symlinks: false,
        exclude_paths: build_full_scan_excludes(config, runtime_dir),
    }
}

pub fn spawn(
    config: HelperConfig,
    runtime_dir: PathBuf,
    engine: Arc<EngineProvider>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        if !config.scheduled_scan_enabled {
            crate::log::info(
                "плановый полный скан отключён (scheduled_scan_enabled=false); доступен запуск из UI",
            );
            return;
        }
        let interval = Duration::from_secs(u64::from(config.scan_interval_hours) * 3600);
        let mut delay = if config.scan_on_start {
            STARTUP_DELAY
        } else {
            interval
        };
        while signal::sleep_interruptible(delay) {
            match run_full_scan(&config, &runtime_dir, &engine) {
                Ok(()) => delay = interval,
                Err(error) => {
                    crate::log::error(&format!(
                        "плановый скан не выполнен: {error}; повтор через {} с",
                        ENGINE_RETRY_DELAY.as_secs()
                    ));
                    delay = ENGINE_RETRY_DELAY.min(interval);
                }
            }
        }
    })
}

fn run_full_scan(
    config: &HelperConfig,
    runtime_dir: &Path,
    engine_provider: &EngineProvider,
) -> Result<(), String> {
    let engine = engine_provider.get()?;
    let scan_config = build_full_scan_config(config, runtime_dir);
    let targets = vec![PathBuf::from("/")];
    crate::log::info(&format!(
        "запуск планового полного скана, потоков: {}",
        config.worker_threads
    ));
    let started = Instant::now();
    let mut last_progress_log = Instant::now();
    let mut last_bucket: i64 = -1;
    let mut callback = |event: ScanEvent| match event {
        ScanEvent::Preparing { .. } => {
            crate::log::info("плановый скан: подготовка");
        }
        ScanEvent::Started { total_files, .. } => {
            crate::log::info(&format!("плановый скан: файлов к проверке {total_files}"));
        }
        ScanEvent::Progress {
            done,
            total,
            current,
            bytes,
        } => {
            let percent = done.saturating_mul(100).checked_div(total).unwrap_or(100);
            let bucket = (percent / 10) as i64;
            if bucket > last_bucket || last_progress_log.elapsed() >= PROGRESS_LOG_INTERVAL {
                last_bucket = bucket;
                last_progress_log = Instant::now();
                crate::log::info(&format!(
                    "плановый скан: {done}/{total} ({bucket}%), байт {bytes}, текущий {}",
                    current.display()
                ));
            }
        }
        ScanEvent::Detected { detection } => {
            crate::log::warn(&format!(
                "плановый скан: угроза {} ({})",
                detection.path.display(),
                detection.signature
            ));
        }
        ScanEvent::Warning { .. } => {}
        ScanEvent::Finished { .. } => {}
    };
    let report = scan_with_engine_parallel(
        &engine,
        &targets,
        &scan_config,
        signal::stop_flag(),
        config.worker_threads as usize,
        &mut callback,
    );

    let mut quarantine_failed = 0u64;
    if !report.detections.is_empty() {
        let quarantine = Quarantine::new(config.quarantine_dir.clone());
        for detection in &report.detections {
            match quarantine.add(&detection.path, &detection.signature) {
                Ok(entry) => {
                    crate::log::info(&format!(
                        "плановый скан: {} перемещён в карантин ({}, id {})",
                        detection.path.display(),
                        detection.signature,
                        entry.id
                    ));
                }
                Err(error) => {
                    quarantine_failed += 1;
                    crate::log::error(&format!(
                        "плановый скан: карантин {} не удался: {error}",
                        detection.path.display()
                    ));
                }
            }
        }
    }

    match reports::save_report(&config.reports_dir, &report) {
        Ok(path) => {
            crate::log::info(&format!(
                "плановый скан: отчёт сохранён в {}",
                path.display()
            ));
        }
        Err(error) => {
            crate::log::error(&format!(
                "плановый скан: не удалось сохранить отчёт в {}: {error}",
                config.reports_dir.display()
            ));
        }
    }

    crate::log::info(&format!(
        "плановый скан завершён: статус {:?}, проверено {}, байт {}, угроз {}, ошибок {}, карантин не удался {}, за {:.1} с",
        report.status,
        report.files_scanned,
        report.bytes_scanned,
        report.detections.len(),
        report.errors,
        quarantine_failed,
        started.elapsed().as_secs_f64()
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_scan_config_has_required_limits_and_excludes() {
        let config = HelperConfig {
            watch_paths: vec![PathBuf::from("/tmp/only")],
            ..HelperConfig::default()
        };
        let excludes = build_full_scan_excludes(&config, Path::new("/run/rustyclam"));
        for required in [
            "/proc",
            "/sys",
            "/dev",
            "/run",
            "/var/lib/rustyclam",
            "/proc",
            "/var/lib/rustyclam/quarantine",
            "/var/lib/rustyclam/reports",
            "/var/lib/rustyclam/tmp",
            "/run/rustyclam",
        ] {
            assert!(
                excludes.contains(&PathBuf::from(required)),
                "missing exclude {required}"
            );
        }
        let scan = build_full_scan_config(&config, Path::new("/run/rustyclam"));
        assert_eq!(scan.max_file_size_mb, 4096);
        assert_eq!(scan.max_file_count, 0);
        assert_eq!(scan.max_recursion, 64);
        assert!(scan.scan_archives);
        assert!(scan.heuristic);
        assert!(!scan.follow_symlinks);
        assert!(!scan.exclude_paths.contains(&PathBuf::from("/home")));
    }

    #[test]
    fn excludes_are_deduplicated() {
        let config = HelperConfig {
            exclude_paths: vec![PathBuf::from("/proc")],
            ..HelperConfig::default()
        };
        let excludes = build_full_scan_excludes(&config, Path::new("/run/rustyclam"));
        let count = excludes
            .iter()
            .filter(|path| *path == &PathBuf::from("/proc"))
            .count();
        assert_eq!(count, 1);
    }
}
