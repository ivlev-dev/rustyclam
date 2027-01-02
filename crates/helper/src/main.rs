#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("rustyclam-helper доступен только в Linux");
}

#[cfg(target_os = "linux")]
mod cache;
#[cfg(target_os = "linux")]
mod config;
#[cfg(target_os = "linux")]
mod engine;
#[cfg(target_os = "linux")]
mod fanotify;
#[cfg(target_os = "linux")]
mod filter;
#[cfg(target_os = "linux")]
mod inotify;
#[cfg(target_os = "linux")]
mod log;
#[cfg(target_os = "linux")]
mod marker;
#[cfg(target_os = "linux")]
mod realtime;
#[cfg(target_os = "linux")]
mod reports;
#[cfg(target_os = "linux")]
mod scheduler;
#[cfg(target_os = "linux")]
mod service;
#[cfg(target_os = "linux")]
mod signal;

#[cfg(target_os = "linux")]
use config::HelperConfig;
#[cfg(all(test, target_os = "linux"))]
use config::verify_config_permissions;
#[cfg(target_os = "linux")]
use engine::EngineProvider;
#[cfg(target_os = "linux")]
use fanotify::{FanotifyFd, mark_watch_paths};
#[cfg(target_os = "linux")]
use filter::PathFilters;
#[cfg(target_os = "linux")]
use realtime::RealtimeContext;
#[cfg(target_os = "linux")]
use std::path::{Component, Path, PathBuf};
#[cfg(target_os = "linux")]
use std::sync::Arc;

#[cfg(target_os = "linux")]
fn main() {
    signal::install();
    if let Err(message) = run() {
        crate::log::error(&message);
        std::process::exit(1);
    }
}

#[cfg(target_os = "linux")]
fn run() -> Result<(), String> {
    // Фоновый скан не должен конкурировать с интерактивными задачами пользователя.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 19);
    }
    let config_path = std::env::var_os("RUSTYCLAM_HELPER_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/etc/rustyclam/helper.json"));
    let runtime_dir = std::env::var_os("RUSTYCLAM_HELPER_RUNTIME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/run/rustyclam"));
    validate_runtime_dir(&runtime_dir)?;

    let config = HelperConfig::load(&config_path).map_err(|error| error.to_string())?;
    crate::log::info(&format!(
        "rustyclam-helper {} запускается, конфиг {}",
        env!("CARGO_PKG_VERSION"),
        config_path.display()
    ));
    log_config(&config, &config_path);

    let guard = marker::acquire(&runtime_dir).map_err(|error| {
        format!(
            "не удалось захватить runtime {}: {error}",
            runtime_dir.display()
        )
    })?;
    crate::log::info(&format!(
        "runtime {} готов, marker {}, pid {}",
        runtime_dir.display(),
        guard.active_path().display(),
        std::process::id()
    ));

    let engine_tmp_dir = engine::resolve_temp_dir(&config, &runtime_dir);
    let engine = Arc::new(EngineProvider::new(
        config.resolve_database_path(),
        engine_tmp_dir,
    ));
    let _scheduler = scheduler::spawn(config.clone(), runtime_dir.clone(), engine.clone());
    let _scan_service = match service::spawn(config.clone(), runtime_dir.clone(), engine.clone()) {
        Ok(guard) => Some(guard),
        Err(error) => {
            crate::log::warn(&format!(
                "helper ipc: не удалось запустить сервис привилегированных проверок: {error}"
            ));
            None
        }
    };

    let mut fanotify_loop_error: Option<String> = None;
    if config.fanotify_enabled {
        match FanotifyFd::init() {
            Ok(fan) => {
                let fan = Arc::new(fan);
                let filters = PathFilters::new(&config, &runtime_dir);
                let summary = mark_watch_paths(&fan, &config.watch_paths, &filters);
                let total_marks = summary.mount_marks + summary.inode_dirs;
                crate::log::info(&format!(
                    "fanotify: mount-марков {}, inode-каталогов {}, watch_path с ошибками {}",
                    summary.mount_marks, summary.inode_dirs, summary.failed_watch_paths
                ));
                if total_marks == 0 {
                    crate::log::error(
                        "fanotify: не установлено ни одной марки, on-access защита не активна",
                    );
                } else {
                    crate::log::info(&format!(
                        "fanotify on-access защита активна (марок: {total_marks}, потоков: {})",
                        config.worker_threads
                    ));
                    let mut inode_watcher = if summary.inode_watch_paths.is_empty() {
                        None
                    } else {
                        match inotify::InodeWatcher::start(
                            fan.clone(),
                            summary.inode_watch_paths.clone(),
                            filters.clone(),
                        ) {
                            Ok(watcher) => {
                                crate::log::info(&format!(
                                    "inotify: наблюдение за новыми каталогами включено для {} путей",
                                    summary.inode_watch_paths.len()
                                ));
                                Some(watcher)
                            }
                            Err(error) => {
                                crate::log::warn(&format!(
                                    "inotify: не удалось запустить наблюдение за новыми каталогами: {error}"
                                ));
                                None
                            }
                        }
                    };
                    let ctx = Arc::new(RealtimeContext::new(
                        config.clone(),
                        &runtime_dir,
                        fan.clone(),
                        engine.clone(),
                    ));
                    let (tx, handles) = realtime::start_pool(ctx, config.worker_threads as usize);
                    let loop_result = realtime::run_event_loop(&fan, tx, std::process::id() as i32);
                    for handle in handles {
                        let _ = handle.join();
                    }
                    if let Some(watcher) = inode_watcher.as_mut() {
                        watcher.stop();
                    }
                    if let Err(error) = loop_result {
                        fanotify_loop_error = Some(error.to_string());
                    }
                }
            }
            Err(error) => {
                crate::log::warn(&format!(
                    "не удалось инициализировать fanotify: {error}; продолжаем работу без on-access защиты"
                ));
            }
        }
    } else {
        crate::log::info("fanotify отключён в конфиге, работает только плановый скан");
    }

    if let Some(error) = fanotify_loop_error {
        crate::log::error(&format!(
            "цикл fanotify остановлен с ошибкой: {error}; продолжаем плановый скан"
        ));
    }
    if !signal::is_stopping() {
        wait_for_stop();
    }

    crate::log::info("rustyclam-helper остановлен");
    Ok(())
}

#[cfg(target_os = "linux")]
fn validate_runtime_dir(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!(
            "runtime-каталог {} должен быть абсолютным",
            path.display()
        ));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(format!(
            "runtime-каталог {} не должен содержать '..'",
            path.display()
        ));
    }
    if path == Path::new("/") {
        return Err(String::from("runtime-каталог не может быть корнем /"));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn wait_for_stop() {
    while !signal::is_stopping() {
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    crate::log::info("получен сигнал завершения, остановка");
}

#[cfg(target_os = "linux")]
fn log_config(config: &HelperConfig, config_path: &Path) {
    let watch: Vec<String> = config
        .watch_paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    let exclude: Vec<String> = config
        .exclude_paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    crate::log::info(&format!(
        "конфиг {}: watch=[{}] exclude=[{}] database={} quarantine={} reports={} interval={}ч scheduled_scan={} scan_on_start={} max_size={}МБ workers={} cache_ttl={}с fanotify={}",
        config_path.display(),
        watch.join(","),
        exclude.join(","),
        config.resolve_database_path().display(),
        config.quarantine_dir.display(),
        config.reports_dir.display(),
        config.scan_interval_hours,
        config.scheduled_scan_enabled,
        config.scan_on_start,
        config.max_scan_file_size_mb,
        config.worker_threads,
        config.clean_cache_ttl_secs,
        config.fanotify_enabled
    ));
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn config_permissions_require_root_and_no_group_or_world_write() {
        assert!(verify_config_permissions(0, 0o100600).is_ok());
        assert!(verify_config_permissions(0, 0o100644).is_ok());
        assert!(verify_config_permissions(0, 0o100660).is_err());
        assert!(verify_config_permissions(0, 0o100664).is_err());
        assert!(verify_config_permissions(1000, 0o100600).is_err());
    }

    #[test]
    fn runtime_dir_validation_rejects_root_relative_and_parent() {
        assert!(validate_runtime_dir(Path::new("/run/rustyclam")).is_ok());
        assert!(validate_runtime_dir(Path::new("/")).is_err());
        assert!(validate_runtime_dir(Path::new("run/rustyclam")).is_err());
        assert!(validate_runtime_dir(Path::new("/run/../tmp")).is_err());
    }
}
