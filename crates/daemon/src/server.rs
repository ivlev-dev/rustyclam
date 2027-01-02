#[cfg(unix)]
use crate::protocol::ScanStatus;
use crate::protocol::{
    ActiveScanInfo, AppSettings, DaemonConfig, EngineStatusWire, RealtimeEvent, Request,
    ScanReport, ServerMessage, SystemStatus, Verdict,
};
use async_channel::{Sender, TryRecvError, TrySendError};
use chrono::{DateTime, Utc};
use notify::event::{AccessKind, AccessMode, EventKind, ModifyKind};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use rustyclam_core::{
    AppPaths, ClamEngine, DesktopNotifier, HistoryStore, Language, Notifier, Quarantine,
    ScanConfig, ScanEvent, SettingsStore, default_database_path, max_threads,
    realtime_watch_targets, scan_with_engine_parallel, update_databases,
};
#[cfg(unix)]
use rustyclam_protocol::helper::{
    HELPER_SOCKET_DEFAULT, HelperMessage, HelperRequest, PrivilegedScanScope,
};
use rustyclam_protocol::ipc::{Listener, Stream};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_CONNECTIONS: usize = 64;
const MAX_SUBSCRIBERS: usize = 32;
const MAX_REQUEST_BYTES: u64 = 1024 * 1024;
const MAX_REPORT_BYTES: u64 = 2 * 1024 * 1024;
const WATCH_QUEUE_CAPACITY: usize = 4096;
const MAX_PENDING_PATHS: usize = 8192;
const MAX_REPORTS: usize = 200;
const MAX_PROCESSED: usize = 4096;
const PROCESSED_WINDOW: Duration = Duration::from_secs(5);
const SOCKET_TIMEOUT: Duration = Duration::from_secs(10);
const SOCKET_WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const AUTO_UPDATE_POLL: Duration = Duration::from_secs(30);
const HELPER_MARKER_DEFAULT: &str = "/run/rustyclam/helper.active";
const HELPER_REPORTS_DEFAULT: &str = "/var/lib/rustyclam/reports";

struct ConnGuard<'a>(&'a AtomicUsize);

impl Drop for ConnGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

struct FlagGuard<'a>(&'a AtomicBool);

impl Drop for FlagGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

struct ScanCleanup<'a> {
    state: &'a SharedState,
    id: &'a str,
}

impl Drop for ScanCleanup<'_> {
    fn drop(&mut self) {
        remove_active_scan(self.state, self.id);
    }
}

#[derive(Debug, Clone)]
pub struct DaemonOptions {
    pub paths: AppPaths,
    pub socket_path: PathBuf,
    pub config: DaemonConfig,
    pub watch_paths: Vec<PathBuf>,
    pub notify: bool,
}

pub struct ServerHandle {
    pub socket_path: PathBuf,
    stop: Arc<AtomicBool>,
    _lock: std::fs::File,
}

impl ServerHandle {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

struct ActiveScan {
    id: String,
    cancel: Arc<AtomicBool>,
    info: Mutex<ActiveScanInfo>,
}

#[derive(Debug, Clone, Copy)]
struct ProcessedStamp {
    modified_ns: u128,
    size: u64,
    recorded_at: Instant,
}

struct SharedState {
    paths: AppPaths,
    socket_path: PathBuf,
    config: Mutex<DaemonConfig>,
    engine: Mutex<Option<Arc<ClamEngine>>>,
    engine_status: Mutex<EngineStatusWire>,
    subscribers: Mutex<Vec<Sender<ServerMessage>>>,
    current_scan: Mutex<Option<ActiveScan>>,
    engine_generation: AtomicU64,
    watch: Mutex<Option<RecommendedWatcher>>,
    watch_paths: Vec<PathBuf>,
    watch_tx: std::sync::mpsc::SyncSender<PathBuf>,
    realtime_tx: Mutex<Option<async_channel::Sender<PathBuf>>>,
    processed: Mutex<HashMap<PathBuf, ProcessedStamp>>,
    notify: bool,
    stop: Arc<AtomicBool>,
    connections: AtomicUsize,
    reloading: AtomicBool,
    reload_again: AtomicBool,
    updating: AtomicBool,
    last_update_check: Mutex<Option<DateTime<Utc>>>,
}

fn lock_mutex<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn broadcast(state: &SharedState, message: ServerMessage) {
    let snapshot: Vec<Sender<ServerMessage>> = {
        let subscribers = lock_mutex(&state.subscribers);
        subscribers.clone()
    };
    let mut failed: Vec<Sender<ServerMessage>> = Vec::new();
    for sender in &snapshot {
        match sender.try_send(message.clone()) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) | Err(TrySendError::Closed(_)) => {
                failed.push(sender.clone());
            }
        }
    }
    if !failed.is_empty() {
        let mut subscribers = lock_mutex(&state.subscribers);
        subscribers.retain(|sender| !failed.iter().any(|bad| bad.same_channel(sender)));
    }
}

fn remove_active_scan(state: &SharedState, id: &str) {
    let mut guard = lock_mutex(&state.current_scan);
    if guard.as_ref().is_some_and(|active| active.id == id) {
        *guard = None;
    }
}

fn update_active_scan(state: &SharedState, id: &str, mutate: impl FnOnce(&mut ActiveScanInfo)) {
    let guard = lock_mutex(&state.current_scan);
    let Some(active) = guard.as_ref() else {
        return;
    };
    if active.id != id {
        return;
    }
    let mut info = lock_mutex(&active.info);
    mutate(&mut info);
}

fn active_scan_snapshot(state: &SharedState) -> Option<ActiveScanInfo> {
    let guard = lock_mutex(&state.current_scan);
    let active = guard.as_ref()?;
    let info = lock_mutex(&active.info);
    Some(info.clone())
}

fn send_message(writer: &mut Stream, message: &ServerMessage) -> io::Result<()> {
    let mut payload = serde_json::to_vec(message)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    payload.push(b'\n');
    writer.write_all(&payload)?;
    writer.flush()
}

fn send_error(writer: &mut Stream, message: impl Into<String>) {
    let _ = send_message(
        writer,
        &ServerMessage::Error {
            message: message.into(),
        },
    );
}

fn helper_is_active() -> bool {
    let marker = std::env::var_os("RUSTYCLAM_HELPER_ACTIVE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(HELPER_MARKER_DEFAULT));
    let Ok(contents) = std::fs::read_to_string(&marker) else {
        return false;
    };
    let Ok(pid) = contents.trim().parse::<u32>() else {
        return false;
    };
    pid > 0 && Path::new("/proc").join(pid.to_string()).exists()
}

fn database_age_secs(database_path: &Path) -> Option<u64> {
    let entries = std::fs::read_dir(database_path).ok()?;
    let mut newest: Option<SystemTime> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
            continue;
        };
        if !extension.eq_ignore_ascii_case("cvd") && !extension.eq_ignore_ascii_case("cld") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        if newest.is_none_or(|current| modified > current) {
            newest = Some(modified);
        }
    }
    let newest = newest?;
    Some(
        SystemTime::now()
            .duration_since(newest)
            .map(|duration| duration.as_secs())
            .unwrap_or(0),
    )
}

fn build_system_status(state: &SharedState) -> SystemStatus {
    let config = lock_mutex(&state.config).clone();
    SystemStatus {
        helper_active: helper_is_active(),
        updating: state.updating.load(Ordering::SeqCst),
        auto_update: config.auto_update,
        update_interval_hours: config.update_interval_hours,
        last_update_check: *lock_mutex(&state.last_update_check),
        database_age_secs: database_age_secs(&config.database_path),
    }
}

fn resolve_database_path(settings: &AppSettings) -> PathBuf {
    match rustyclam_core::updater::resolve_database_dir(settings.database_path.as_deref()) {
        Ok(path) => path,
        Err(error) => {
            crate::logging::warn(format!("database directory resolution failed: {error}"));
            default_database_path()
        }
    }
}

fn sanitize_settings(mut settings: AppSettings) -> AppSettings {
    let max = max_threads();
    settings.scan_threads = settings.scan_threads.clamp(1, max);
    settings.realtime_threads = settings.realtime_threads.clamp(1, max);
    settings.update_interval_hours = settings.update_interval_hours.clamp(1, 168);
    let scan = ScanConfig::from(&settings.scan).sanitized();
    settings.scan.max_file_size_mb = scan.max_file_size_mb;
    settings.scan.scan_archives = scan.scan_archives;
    settings.scan.heuristic = scan.heuristic;
    settings.scan.follow_symlinks = scan.follow_symlinks;
    settings.scan.exclude_paths = scan.exclude_paths;
    settings
}

fn apply_config(state: &Arc<SharedState>, new_config: DaemonConfig) {
    let mut new_config = new_config;
    new_config.scan = new_config.scan.sanitized();
    new_config.scan_threads = new_config.scan_threads.clamp(1, 32);
    new_config.realtime_threads = new_config.realtime_threads.clamp(1, 16);
    new_config.update_interval_hours = new_config.update_interval_hours.clamp(1, 168);
    let (engine_changed, realtime_changed, pool_changed) = {
        let mut guard = lock_mutex(&state.config);
        let old = std::mem::replace(&mut *guard, new_config.clone());
        (
            old.engine_differs(&new_config),
            old.realtime_protection != new_config.realtime_protection,
            old.realtime_threads != new_config.realtime_threads,
        )
    };
    if realtime_changed {
        apply_watcher(state);
    }
    if pool_changed {
        start_realtime_pool(state);
    }
    if engine_changed {
        let state = state.clone();
        std::thread::spawn(move || load_engine(&state));
    }
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

fn is_relevant_event(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(_)
            | EventKind::Modify(ModifyKind::Data(_))
            | EventKind::Modify(ModifyKind::Name(_))
            | EventKind::Access(AccessKind::Close(AccessMode::Write))
    )
}

fn apply_watcher(state: &Arc<SharedState>) {
    let mut guard = lock_mutex(&state.watch);
    let previous = guard.take();
    drop(previous);
    let enabled = lock_mutex(&state.config).realtime_protection;
    if !enabled || state.watch_paths.is_empty() {
        return;
    }
    let tx = state.watch_tx.clone();
    let watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        if let Ok(event) = result
            && is_relevant_event(event.kind)
        {
            for path in event.paths {
                let _ = tx.try_send(path);
            }
        }
    });
    let Ok(mut watcher) = watcher else {
        return;
    };
    for path in &state.watch_paths {
        let mode = match std::fs::metadata(path) {
            Ok(metadata) if metadata.is_dir() => RecursiveMode::Recursive,
            Ok(metadata) if metadata.is_file() => RecursiveMode::NonRecursive,
            Ok(_) => {
                crate::logging::warn(format!(
                    "realtime watch skipped unsupported path: {}",
                    path.display()
                ));
                continue;
            }
            Err(error) => {
                crate::logging::warn(format!(
                    "realtime watch skipped {}: {error}",
                    path.display()
                ));
                continue;
            }
        };
        if let Err(error) = watcher.watch(path, mode) {
            crate::logging::warn(format!(
                "realtime watch failed for {}: {error}",
                path.display()
            ));
        }
    }
    *guard = Some(watcher);
}

fn is_internal_path(state: &SharedState, path: &Path) -> bool {
    let dirs = [
        state.paths.quarantine_dir(),
        state.paths.data_dir.clone(),
        state.paths.config_dir.clone(),
        state.paths.runtime_dir.clone(),
    ];
    dirs.iter().any(|dir| path.starts_with(dir))
}

fn should_notify(master_enabled: bool, config_notifications: bool) -> bool {
    master_enabled && config_notifications
}

fn spawn_notification(body: String) {
    std::thread::spawn(move || {
        DesktopNotifier.notify("RustyClam", &body);
    });
}

fn notify_quarantined(language: Language, name: String) {
    let body = match language {
        Language::Ru => format!("Фоновая защита: {name} перемещён в карантин"),
        Language::En => format!("Real-time protection: {name} moved to quarantine"),
    };
    spawn_notification(body);
}

fn notify_quarantine_failed(language: Language, name: String) {
    let body = match language {
        Language::Ru => {
            format!("Фоновая защита: угроза в {name}, не удалось переместить в карантин")
        }
        Language::En => {
            format!("Real-time protection: threat in {name}, could not move to quarantine")
        }
    };
    spawn_notification(body);
}

fn start_realtime_pool(state: &Arc<SharedState>) {
    let workers = lock_mutex(&state.config).realtime_threads.clamp(1, 16) as usize;
    let (tx, rx) = async_channel::unbounded::<PathBuf>();
    *lock_mutex(&state.realtime_tx) = Some(tx);
    for _ in 0..workers {
        let state = state.clone();
        let rx = rx.clone();
        std::thread::spawn(move || {
            while let Ok(path) = rx.recv_blocking() {
                if state.stop.load(Ordering::SeqCst) {
                    break;
                }
                process_realtime_file(&state, &path);
            }
        });
    }
}

fn mark_processed(
    processed: &mut HashMap<PathBuf, ProcessedStamp>,
    path: &Path,
    modified_ns: u128,
    size: u64,
    now: Instant,
) -> bool {
    if let Some(previous) = processed.get(path)
        && previous.modified_ns == modified_ns
        && previous.size == size
        && now.saturating_duration_since(previous.recorded_at) < PROCESSED_WINDOW
    {
        return false;
    }
    processed.insert(
        path.to_path_buf(),
        ProcessedStamp {
            modified_ns,
            size,
            recorded_at: now,
        },
    );
    if processed.len() > MAX_PROCESSED {
        processed
            .retain(|_, stamp| now.saturating_duration_since(stamp.recorded_at) < PROCESSED_WINDOW);
    }
    if processed.len() > MAX_PROCESSED {
        processed.clear();
        processed.insert(
            path.to_path_buf(),
            ProcessedStamp {
                modified_ns,
                size,
                recorded_at: now,
            },
        );
    }
    true
}

fn is_regular_file_nofollow(path: &Path) -> Option<std::fs::Metadata> {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
        return None;
    }
    Some(metadata)
}

fn realtime_path_allowed(state: &SharedState, config: &DaemonConfig, canonical: &Path) -> bool {
    if is_internal_path(state, canonical) {
        return false;
    }
    let excluded = config.scan.exclude_paths.iter().any(|excluded| {
        if excluded.as_os_str().is_empty() {
            return false;
        }
        let resolved = std::fs::canonicalize(excluded).unwrap_or_else(|_| excluded.clone());
        canonical.starts_with(&resolved)
    });
    if excluded {
        return false;
    }
    if state.watch_paths.is_empty() {
        return true;
    }
    state.watch_paths.iter().any(|root| {
        let resolved = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        canonical.starts_with(&resolved)
    })
}

fn process_realtime_file(state: &Arc<SharedState>, path: &Path) {
    let config = {
        let guard = lock_mutex(&state.config);
        guard.clone()
    };
    if !config.realtime_protection {
        return;
    }
    if is_regular_file_nofollow(path).is_none() {
        return;
    }
    let canonical = match std::fs::canonicalize(path) {
        Ok(path) => path,
        Err(_) => return,
    };
    if !realtime_path_allowed(state, &config, &canonical) {
        return;
    }
    let metadata = match is_regular_file_nofollow(&canonical) {
        Some(metadata) => metadata,
        None => return,
    };
    let max_bytes = config.scan.max_file_size_mb.saturating_mul(1024 * 1024);
    let size = metadata.len();
    if size == 0 || size > max_bytes {
        return;
    }
    let engine = {
        let guard = lock_mutex(&state.engine);
        guard.clone()
    };
    let Some(engine) = engine else {
        return;
    };
    let modified_ns = metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let now = Instant::now();
    {
        let mut processed = lock_mutex(&state.processed);
        if !mark_processed(&mut processed, &canonical, modified_ns, size, now) {
            return;
        }
    }
    let scan_result = {
        let Ok(_thread_ref) = engine.thread_ref() else {
            return;
        };
        engine.scan_file_with_config(&canonical, &config.scan)
    };
    let Ok(result) = scan_result else {
        return;
    };
    if !result.infected {
        return;
    }
    if is_regular_file_nofollow(&canonical).is_none() {
        return;
    }
    let signature = result.signature.unwrap_or_else(|| String::from("Unknown"));
    let quarantine = Quarantine::new(state.paths.quarantine_dir());
    match quarantine.add(&canonical, &signature) {
        Ok(entry) => {
            let file_name = entry.file_name;
            crate::logging::warn(format!(
                "realtime quarantine: {} signature={} id={}",
                canonical.display(),
                signature,
                entry.id
            ));
            broadcast(
                state,
                ServerMessage::Realtime {
                    event: RealtimeEvent::Quarantined {
                        path: canonical.clone(),
                        signature,
                        file_name: file_name.clone(),
                    },
                },
            );
            if should_notify(state.notify, config.notifications) {
                notify_quarantined(config.language, file_name);
            }
        }
        Err(error) => {
            let name = canonical
                .file_name()
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_else(|| canonical.display().to_string());
            crate::logging::error(format!(
                "realtime quarantine failed: {} signature={} error={error}",
                canonical.display(),
                signature
            ));
            broadcast(
                state,
                ServerMessage::Realtime {
                    event: RealtimeEvent::QuarantineFailed {
                        path: canonical.clone(),
                        signature,
                        error: error.to_string(),
                    },
                },
            );
            if should_notify(state.notify, config.notifications) {
                notify_quarantine_failed(config.language, name);
            }
        }
    }
}

fn debounce_loop(state: Arc<SharedState>, rx: Receiver<PathBuf>) {
    let mut pending: HashMap<PathBuf, Instant> = HashMap::new();
    while !state.stop.load(Ordering::SeqCst) {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(path) => {
                if (pending.len() < MAX_PENDING_PATHS || pending.contains_key(&path))
                    && let Ok(metadata) = std::fs::metadata(&path)
                    && metadata.is_file()
                {
                    pending.insert(path, Instant::now() + Duration::from_millis(600));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let now = Instant::now();
        let due: Vec<PathBuf> = pending
            .iter()
            .filter(|(_, deadline)| **deadline <= now)
            .map(|(path, _)| path.clone())
            .collect();
        if due.is_empty() {
            continue;
        }
        let sender = { lock_mutex(&state.realtime_tx).clone() };
        if let Some(sender) = sender {
            for path in due {
                pending.remove(&path);
                let _ = sender.try_send(path);
            }
        }
    }
}

fn load_engine(state: &Arc<SharedState>) {
    if state.reloading.swap(true, Ordering::SeqCst) {
        state.reload_again.store(true, Ordering::SeqCst);
        return;
    }
    let clamav_tmp = state.paths.data_dir.join("clamav-tmp");
    if let Err(error) =
        std::fs::create_dir_all(&clamav_tmp).and_then(|_| set_mode(&clamav_tmp, 0o700))
    {
        crate::logging::warn(format!(
            "clamav temp dir preparation failed for {}: {error}",
            clamav_tmp.display()
        ));
    }
    loop {
        state.reload_again.store(false, Ordering::SeqCst);
        let generation = state.engine_generation.fetch_add(1, Ordering::SeqCst) + 1;
        let config = {
            let guard = lock_mutex(&state.config);
            guard.clone()
        };
        let mut config = config;
        config.scan = config.scan.sanitized();
        {
            let mut status = lock_mutex(&state.engine_status);
            *status = EngineStatusWire::Loading { percent: None };
        }
        broadcast(
            state,
            ServerMessage::Engine {
                status: EngineStatusWire::Loading { percent: None },
            },
        );
        let mut last_percent: Option<u8> = None;
        let result = ClamEngine::load_with_progress_and_tmpdir(
            &config.database_path,
            &config.scan,
            Some(&clamav_tmp),
            &mut |fraction| {
                let percent = (fraction.clamp(0.0, 1.0) * 100.0).round() as u8;
                let should_send = match last_percent {
                    Some(last) => percent.abs_diff(last) >= 2,
                    None => true,
                };
                if !should_send {
                    return;
                }
                last_percent = Some(percent);
                if state.engine_generation.load(Ordering::SeqCst) == generation {
                    {
                        let mut status = lock_mutex(&state.engine_status);
                        *status = EngineStatusWire::Loading {
                            percent: Some(percent),
                        };
                    }
                    broadcast(
                        state,
                        ServerMessage::Engine {
                            status: EngineStatusWire::Loading {
                                percent: Some(percent),
                            },
                        },
                    );
                }
            },
        );
        match result {
            Ok(engine) => {
                let info = engine.info().clone();
                crate::logging::info(format!(
                    "engine ready: clamav={} signatures={} database={}",
                    info.clamav_version,
                    info.signatures,
                    info.database_path.display()
                ));
                let accepted = {
                    let mut engine_guard = lock_mutex(&state.engine);
                    let mut status_guard = lock_mutex(&state.engine_status);
                    if state.engine_generation.load(Ordering::SeqCst) == generation {
                        *engine_guard = Some(Arc::new(engine));
                        *status_guard = EngineStatusWire::Ready { info: info.clone() };
                        true
                    } else {
                        false
                    }
                };
                if accepted {
                    broadcast(
                        state,
                        ServerMessage::Engine {
                            status: EngineStatusWire::Ready { info },
                        },
                    );
                }
            }
            Err(error) => {
                if state.engine_generation.load(Ordering::SeqCst) == generation {
                    let message = error.to_string();
                    crate::logging::error(format!("engine unavailable: {message}"));
                    {
                        let mut status_guard = lock_mutex(&state.engine_status);
                        *status_guard = EngineStatusWire::Unavailable {
                            message: message.clone(),
                        };
                    }
                    broadcast(
                        state,
                        ServerMessage::Engine {
                            status: EngineStatusWire::Unavailable { message },
                        },
                    );
                }
            }
        }
        if state.reload_again.swap(false, Ordering::SeqCst) {
            continue;
        }
        state.reloading.store(false, Ordering::SeqCst);
        if state.reload_again.swap(false, Ordering::SeqCst)
            && !state.reloading.swap(true, Ordering::SeqCst)
        {
            continue;
        }
        break;
    }
}

fn handle_subscribe(state: &Arc<SharedState>, writer: &mut Stream) {
    let (tx, rx) = async_channel::bounded::<ServerMessage>(512);
    {
        let mut subscribers = lock_mutex(&state.subscribers);
        if subscribers.len() >= MAX_SUBSCRIBERS {
            drop(subscribers);
            let _ = send_message(
                writer,
                &ServerMessage::Error {
                    message: String::from("too many subscribers"),
                },
            );
            return;
        }
        subscribers.push(tx.clone());
    }
    let status = {
        let guard = lock_mutex(&state.engine_status);
        guard.clone()
    };
    let mut failed = send_message(writer, &ServerMessage::Engine { status }).is_err();
    if !failed {
        let scan = active_scan_snapshot(state);
        failed = send_message(writer, &ServerMessage::ScanState { scan }).is_err();
    }
    while !failed && !state.stop.load(Ordering::SeqCst) {
        let subscribed = {
            let subscribers = lock_mutex(&state.subscribers);
            subscribers.iter().any(|sender| sender.same_channel(&tx))
        };
        if !subscribed {
            break;
        }
        if writer.peer_closed() {
            break;
        }
        match rx.try_recv() {
            Ok(message) => {
                if send_message(writer, &message).is_err() {
                    failed = true;
                }
            }
            Err(TryRecvError::Empty) => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(TryRecvError::Closed) => break,
        }
    }
    let mut subscribers = lock_mutex(&state.subscribers);
    subscribers.retain(|sender| !sender.same_channel(&tx));
}

fn handle_scan(
    state: &Arc<SharedState>,
    writer: &mut Stream,
    id: String,
    targets: Vec<PathBuf>,
    config: ScanConfig,
) {
    let config = config.sanitized();
    let engine = { lock_mutex(&state.engine).clone() };
    let Some(engine) = engine else {
        send_error(writer, "engine is not ready");
        return;
    };
    let workers = lock_mutex(&state.config).scan_threads.clamp(1, 32) as usize;
    let cancel = Arc::new(AtomicBool::new(false));
    let info = ActiveScanInfo {
        id: id.clone(),
        targets: targets.clone(),
        total_files: None,
        done: 0,
        bytes: 0,
        current: PathBuf::new(),
        detections: Vec::new(),
        errors: 0,
    };
    {
        let mut guard = lock_mutex(&state.current_scan);
        if guard.is_some() {
            drop(guard);
            send_error(writer, "another scan is already running");
            return;
        }
        *guard = Some(ActiveScan {
            id: id.clone(),
            cancel: cancel.clone(),
            info: Mutex::new(info),
        });
    }
    let thread_state = state.clone();
    let thread_id = id.clone();
    std::thread::spawn(move || {
        run_scan(
            thread_state,
            thread_id,
            targets,
            config,
            cancel,
            engine,
            workers,
        );
    });
    let _ = send_message(writer, &ServerMessage::Ack);
}

fn handle_scan_event(
    state: &Arc<SharedState>,
    id: &str,
    event: ScanEvent,
    last_progress: &mut Instant,
) -> bool {
    match &event {
        ScanEvent::Preparing { targets } => {
            update_active_scan(state, id, |info| {
                info.targets = targets.clone();
                info.total_files = None;
                info.done = 0;
                info.bytes = 0;
                info.current = PathBuf::new();
                info.detections.clear();
                info.errors = 0;
            });
        }
        ScanEvent::Started {
            total_files,
            targets,
        } => {
            update_active_scan(state, id, |info| {
                info.targets = targets.clone();
                info.total_files = Some(*total_files);
            });
        }
        ScanEvent::Progress {
            done,
            total,
            current,
            bytes,
        } => {
            update_active_scan(state, id, |info| {
                info.total_files = Some(*total);
                info.done = *done;
                info.bytes = *bytes;
                info.current = current.clone();
            });
        }
        ScanEvent::Detected { detection } => {
            update_active_scan(state, id, |info| {
                if !info.detections.iter().any(|existing| {
                    existing.path == detection.path && existing.signature == detection.signature
                }) {
                    info.detections.push(detection.clone());
                }
            });
        }
        ScanEvent::Warning { path, message } => {
            match path {
                Some(path) => crate::logging::warn(format!(
                    "scan {} warning: {}: {message}",
                    id,
                    path.display()
                )),
                None => {
                    crate::logging::warn(format!("scan {id} warning: {message}"));
                }
            }
            update_active_scan(state, id, |info| {
                info.errors = info.errors.saturating_add(1);
            });
        }
        ScanEvent::Finished { .. } => {}
    }
    if let ScanEvent::Finished { report } = &event {
        let store = HistoryStore::new(state.paths.history_file());
        if let Err(error) = store.append(report) {
            crate::logging::error(format!(
                "history append failed for scan {}: {error}",
                report.id
            ));
        }
        crate::logging::info(format!(
            "scan finished: id={} status={:?} files={} errors={} detections={}",
            report.id,
            report.status,
            report.files_scanned,
            report.errors,
            report.detections.len()
        ));
        remove_active_scan(state, id);
        broadcast(state, ServerMessage::Scan { event });
        return true;
    }
    if matches!(event, ScanEvent::Progress { .. }) {
        if last_progress.elapsed() < Duration::from_millis(100) {
            return false;
        }
        *last_progress = Instant::now();
    }
    broadcast(state, ServerMessage::Scan { event });
    false
}

#[cfg(unix)]
fn helper_scan_scope(targets: &[PathBuf]) -> Option<PrivilegedScanScope> {
    if targets.len() != 1 {
        return None;
    }
    let target = &targets[0];
    if target == Path::new("/") {
        return Some(PrivilegedScanScope::System);
    }
    let home = std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf()))?;
    (target == &home).then_some(PrivilegedScanScope::Home)
}

#[cfg(unix)]
fn helper_socket_path() -> PathBuf {
    std::env::var_os("RUSTYCLAM_HELPER_SOCKET")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(HELPER_SOCKET_DEFAULT))
}

#[cfg(unix)]
fn send_helper_cancel(socket: &Path, id: &str) {
    let Ok(mut stream) = std::os::unix::net::UnixStream::connect(socket) else {
        return;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let request = HelperRequest::Cancel { id: id.to_string() };
    if let Ok(mut payload) = serde_json::to_vec(&request) {
        payload.push(b'\n');
        let _ = stream.write_all(&payload);
        let _ = stream.flush();
        let mut line = String::new();
        let _ = BufReader::new(stream).read_line(&mut line);
    }
}

#[cfg(unix)]
enum HelperScanOutcome {
    Finished,
    Fallback(String),
    Failed(String),
}

#[cfg(unix)]
fn run_helper_scan(
    state: &Arc<SharedState>,
    id: &str,
    scope: PrivilegedScanScope,
    config: &ScanConfig,
    cancel: &AtomicBool,
    last_progress: &mut Instant,
) -> HelperScanOutcome {
    let socket = helper_socket_path();
    let mut stream = match std::os::unix::net::UnixStream::connect(&socket) {
        Ok(stream) => stream,
        Err(error) => return HelperScanOutcome::Fallback(error.to_string()),
    };
    if let Err(error) = stream.set_read_timeout(Some(Duration::from_millis(200))) {
        return HelperScanOutcome::Fallback(error.to_string());
    }
    let request = HelperRequest::Scan {
        id: id.to_string(),
        scope,
        exclude_paths: config.exclude_paths.clone(),
        max_file_size_mb: config.max_file_size_mb,
        scan_archives: config.scan_archives,
        heuristic: config.heuristic,
        follow_symlinks: config.follow_symlinks,
    };
    let mut payload = match serde_json::to_vec(&request) {
        Ok(payload) => payload,
        Err(error) => return HelperScanOutcome::Fallback(error.to_string()),
    };
    payload.push(b'\n');
    if let Err(error) = stream.write_all(&payload).and_then(|()| stream.flush()) {
        return HelperScanOutcome::Fallback(error.to_string());
    }
    let reader_stream = match stream.try_clone() {
        Ok(clone) => clone,
        Err(error) => return HelperScanOutcome::Fallback(error.to_string()),
    };
    let mut reader = BufReader::new(reader_stream);
    let mut acknowledged = false;
    let mut last_cancel_attempt: Option<Instant> = None;
    loop {
        if cancel.load(Ordering::Relaxed)
            && last_cancel_attempt.is_none_or(|attempt| attempt.elapsed() >= Duration::from_secs(1))
        {
            last_cancel_attempt = Some(Instant::now());
            send_helper_cancel(&socket, id);
        }
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => {
                return if acknowledged {
                    HelperScanOutcome::Failed(String::from("помощник неожиданно закрыл соединение"))
                } else {
                    HelperScanOutcome::Fallback(String::from(
                        "помощник закрыл соединение до начала скана",
                    ))
                };
            }
            Ok(_) => {
                let message: HelperMessage = match serde_json::from_str(&line) {
                    Ok(message) => message,
                    Err(error) => {
                        return if acknowledged {
                            HelperScanOutcome::Failed(format!(
                                "некорректный ответ помощника: {error}"
                            ))
                        } else {
                            HelperScanOutcome::Fallback(format!(
                                "некорректный ответ помощника: {error}"
                            ))
                        };
                    }
                };
                match message {
                    HelperMessage::Ack => acknowledged = true,
                    HelperMessage::Pong => {}
                    HelperMessage::Error { message } => {
                        return if acknowledged {
                            HelperScanOutcome::Failed(message)
                        } else {
                            HelperScanOutcome::Fallback(message)
                        };
                    }
                    HelperMessage::Event { event } => {
                        acknowledged = true;
                        let finished = handle_scan_event(state, id, event, last_progress);
                        if finished {
                            return HelperScanOutcome::Finished;
                        }
                    }
                }
            }
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock
                    || error.kind() == io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(error) => {
                return if acknowledged {
                    HelperScanOutcome::Failed(error.to_string())
                } else {
                    HelperScanOutcome::Fallback(error.to_string())
                };
            }
        }
    }
}

#[cfg(unix)]
fn emit_failed_scan(
    state: &Arc<SharedState>,
    id: &str,
    targets: &[PathBuf],
    message: String,
    last_progress: &mut Instant,
) {
    let now = Utc::now();
    handle_scan_event(
        state,
        id,
        ScanEvent::Warning {
            path: None,
            message: message.clone(),
        },
        last_progress,
    );
    let report = ScanReport {
        id: id.to_string(),
        started_at: now,
        finished_at: now,
        duration_ms: 0,
        targets: targets.to_vec(),
        files_scanned: 0,
        bytes_scanned: 0,
        detections: Vec::new(),
        errors: 1,
        status: ScanStatus::Failed,
        engine_version: String::new(),
        database_version: String::new(),
        signatures: 0,
    };
    handle_scan_event(state, id, ScanEvent::Finished { report }, last_progress);
}

#[allow(clippy::too_many_arguments)]
fn run_scan(
    state: Arc<SharedState>,
    id: String,
    targets: Vec<PathBuf>,
    config: ScanConfig,
    cancel: Arc<AtomicBool>,
    engine: Arc<ClamEngine>,
    workers: usize,
) {
    let _cleanup = ScanCleanup {
        state: state.as_ref(),
        id: &id,
    };
    let mut last_progress = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .unwrap_or_else(Instant::now);
    #[cfg(unix)]
    if let Some(scope) = helper_scan_scope(&targets) {
        match run_helper_scan(&state, &id, scope, &config, &cancel, &mut last_progress) {
            HelperScanOutcome::Finished => return,
            HelperScanOutcome::Fallback(reason) => {
                crate::logging::warn(format!(
                    "privileged scan via helper unavailable ({reason}); falling back to daemon scan"
                ));
            }
            HelperScanOutcome::Failed(message) => {
                crate::logging::error(format!("privileged scan via helper failed: {message}"));
                emit_failed_scan(&state, &id, &targets, message, &mut last_progress);
                return;
            }
        }
    }
    scan_with_engine_parallel(&engine, &targets, &config, &cancel, workers, &mut |event| {
        handle_scan_event(&state, &id, event, &mut last_progress);
    });
}

fn handle_cancel(state: &SharedState, writer: &mut Stream, id: &str) {
    let found = {
        let guard = lock_mutex(&state.current_scan);
        match guard.as_ref() {
            Some(active) if active.id == id => {
                active.cancel.store(true, Ordering::SeqCst);
                true
            }
            _ => false,
        }
    };
    let message = if found {
        ServerMessage::Ack
    } else {
        ServerMessage::Error {
            message: String::from("scan not found"),
        }
    };
    let _ = send_message(writer, &message);
}

fn handle_update(state: &Arc<SharedState>, writer: &mut Stream) {
    if state.updating.swap(true, Ordering::SeqCst) {
        send_error(writer, "update is already running");
        return;
    }
    let _guard = FlagGuard(&state.updating);
    let database_path = {
        let guard = lock_mutex(&state.config);
        guard.database_path.clone()
    };
    crate::logging::info(format!(
        "database update started: {}",
        database_path.display()
    ));
    let mut write_failed = false;
    let result = update_databases(&database_path, &mut |progress| {
        broadcast(
            state,
            ServerMessage::UpdateProgress {
                progress: progress.clone(),
            },
        );
        if write_failed {
            return;
        }
        if send_message(writer, &ServerMessage::UpdateProgress { progress }).is_err() {
            write_failed = true;
        }
    });
    *lock_mutex(&state.last_update_check) = Some(Utc::now());
    let changed = result.as_ref().is_ok_and(|outcome| outcome.updated);
    let wire_result = result
        .as_ref()
        .map(|outcome| outcome.clone())
        .map_err(|error| error.to_string());
    match &result {
        Ok(outcome) => crate::logging::info(format!(
            "database update finished: updated={} signatures={:?} message={}",
            outcome.updated, outcome.signatures, outcome.message
        )),
        Err(error) => crate::logging::error(format!("database update failed: {error}")),
    }
    let message = ServerMessage::UpdateFinished {
        result: wire_result,
    };
    broadcast(state, message.clone());
    let _ = send_message(writer, &message);
    if changed {
        let state = state.clone();
        std::thread::spawn(move || load_engine(&state));
    }
}

fn handle_set_config(state: &Arc<SharedState>, writer: &mut Stream, new_config: DaemonConfig) {
    apply_config(state, new_config);
    let _ = send_message(writer, &ServerMessage::Ack);
}

fn handle_get_settings(state: &SharedState, writer: &mut Stream) {
    match SettingsStore::new(state.paths.settings_file()).load() {
        Ok(settings) => {
            let _ = send_message(writer, &ServerMessage::Settings { settings });
        }
        Err(error) => {
            crate::logging::error(format!("settings load failed: {error}"));
            send_error(writer, format!("settings load failed: {error}"));
        }
    }
}

fn handle_save_settings(state: &Arc<SharedState>, writer: &mut Stream, settings: AppSettings) {
    let settings = sanitize_settings(settings);
    if let Err(error) = SettingsStore::new(state.paths.settings_file()).save(&settings) {
        crate::logging::error(format!("settings save failed: {error}"));
        send_error(writer, format!("settings save failed: {error}"));
        return;
    }
    let database_path = resolve_database_path(&settings);
    let config = DaemonConfig::from_settings(&settings, database_path);
    apply_config(state, config);
    #[cfg(not(test))]
    {
        let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("rustyclamd"));
        if let Err(error) = crate::autostart::set_enabled(&program, "", settings.autostart) {
            crate::logging::error(format!("autostart sync failed: {error}"));
            send_error(writer, format!("autostart sync failed: {error}"));
            return;
        }
    }
    let _ = send_message(writer, &ServerMessage::Ack);
}

fn handle_quarantine_list(state: &SharedState, writer: &mut Stream) {
    let quarantine = Quarantine::new(state.paths.quarantine_dir());
    match quarantine.list() {
        Ok(entries) => {
            let _ = send_message(writer, &ServerMessage::QuarantineList { entries });
        }
        Err(error) => {
            crate::logging::error(format!("quarantine list failed: {error}"));
            send_error(writer, error.to_string());
        }
    }
}

fn handle_quarantine_add(
    state: &SharedState,
    writer: &mut Stream,
    path: PathBuf,
    signature: String,
) {
    let quarantine = Quarantine::new(state.paths.quarantine_dir());
    match quarantine.add(&path, &signature) {
        Ok(entry) => {
            let _ = send_message(writer, &ServerMessage::QuarantineAdded { entry });
        }
        Err(error) => {
            crate::logging::error(format!(
                "quarantine add failed: {} error={error}",
                path.display()
            ));
            send_error(writer, error.to_string());
        }
    }
}

fn handle_quarantine_restore(state: &SharedState, writer: &mut Stream, id: &str) {
    let quarantine = Quarantine::new(state.paths.quarantine_dir());
    match quarantine.restore(id) {
        Ok(path) => {
            let _ = send_message(writer, &ServerMessage::QuarantineRestored { path });
        }
        Err(error) => {
            crate::logging::error(format!("quarantine restore failed: id={id} error={error}"));
            send_error(writer, error.to_string());
        }
    }
}

fn handle_quarantine_delete(state: &SharedState, writer: &mut Stream, id: &str) {
    let quarantine = Quarantine::new(state.paths.quarantine_dir());
    match quarantine.delete(id) {
        Ok(()) => {
            let _ = send_message(writer, &ServerMessage::Ack);
        }
        Err(error) => {
            crate::logging::error(format!("quarantine delete failed: id={id} error={error}"));
            send_error(writer, error.to_string());
        }
    }
}

fn handle_history_list(state: &SharedState, writer: &mut Stream) {
    match HistoryStore::new(state.paths.history_file()).load() {
        Ok(reports) => {
            let _ = send_message(writer, &ServerMessage::History { reports });
        }
        Err(error) => {
            crate::logging::error(format!("history load failed: {error}"));
            send_error(writer, error.to_string());
        }
    }
}

fn handle_history_delete(state: &SharedState, writer: &mut Stream, id: &str) {
    match HistoryStore::new(state.paths.history_file()).remove(id) {
        Ok(()) => {
            let _ = send_message(writer, &ServerMessage::Ack);
        }
        Err(error) => {
            crate::logging::error(format!("history delete failed: id={id} error={error}"));
            send_error(writer, error.to_string());
        }
    }
}

fn handle_history_clear(state: &SharedState, writer: &mut Stream) {
    match HistoryStore::new(state.paths.history_file()).clear() {
        Ok(()) => {
            let _ = send_message(writer, &ServerMessage::Ack);
        }
        Err(error) => {
            crate::logging::error(format!("history clear failed: {error}"));
            send_error(writer, error.to_string());
        }
    }
}

fn scan_single_path(state: &SharedState, path: &Path, config: Option<ScanConfig>) -> Verdict {
    let engine = { lock_mutex(&state.engine).clone() };
    let Some(engine) = engine else {
        return Verdict {
            infected: false,
            signature: None,
            error: Some(String::from("engine is not ready")),
        };
    };
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            return Verdict {
                infected: false,
                signature: None,
                error: Some(format!("{}: {error}", path.display())),
            };
        }
    };
    if !metadata.is_file() {
        return Verdict {
            infected: false,
            signature: None,
            error: Some(format!("not a regular file: {}", path.display())),
        };
    }
    let scan_config = config
        .unwrap_or_else(|| {
            let guard = lock_mutex(&state.config);
            guard.scan.clone()
        })
        .sanitized();
    let result = match engine.thread_ref() {
        Ok(thread_ref) => {
            let result = engine.scan_file_with_config(path, &scan_config);
            drop(thread_ref);
            result
        }
        Err(error) => Err(error),
    };
    match result {
        Ok(result) => Verdict {
            infected: result.infected,
            signature: result.signature,
            error: None,
        },
        Err(error) => Verdict {
            infected: false,
            signature: None,
            error: Some(error.to_string()),
        },
    }
}

fn handle_scan_path(
    state: &SharedState,
    writer: &mut Stream,
    path: PathBuf,
    config: Option<ScanConfig>,
) {
    let verdict = scan_single_path(state, &path, config);
    let _ = send_message(writer, &ServerMessage::Verdict { verdict });
}

fn open_report_file(path: &Path) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_REPORT_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "отчёт не является регулярным файлом допустимого размера",
        ));
    }
    Ok(file)
}

fn handle_system_reports(writer: &mut Stream) {
    let directory = std::env::var_os("RUSTYCLAM_HELPER_REPORTS")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(HELPER_REPORTS_DEFAULT));
    let mut reports = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&directory) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let Ok(file) = open_report_file(&path) else {
                continue;
            };
            let mut data = String::new();
            if file
                .take(MAX_REPORT_BYTES + 1)
                .read_to_string(&mut data)
                .is_err()
                || data.len() as u64 > MAX_REPORT_BYTES
            {
                continue;
            }
            let Ok(report) = serde_json::from_str::<ScanReport>(&data) else {
                continue;
            };
            reports.push(report);
        }
    }
    reports.sort_by_key(|report| std::cmp::Reverse(report.finished_at));
    reports.truncate(MAX_REPORTS);
    let _ = send_message(writer, &ServerMessage::Reports { reports });
}

fn handle_connection(state: Arc<SharedState>, stream: Stream) {
    let reader_stream = match stream.try_clone() {
        Ok(stream) => stream,
        Err(_) => return,
    };
    let mut reader = BufReader::new(reader_stream);
    let mut writer = stream;
    let _ = writer.set_read_timeout(Some(SOCKET_TIMEOUT));
    let _ = writer.set_write_timeout(Some(SOCKET_WRITE_TIMEOUT));
    let mut line = String::new();
    let read_result = {
        let mut limited = (&mut reader).take(MAX_REQUEST_BYTES + 1);
        limited.read_line(&mut line)
    };
    match read_result {
        Ok(0) => return,
        Ok(bytes) if bytes as u64 > MAX_REQUEST_BYTES => {
            send_error(&mut writer, "request is too large");
            return;
        }
        Ok(_) => {}
        Err(_) => return,
    }
    let request: Request = match serde_json::from_str(line.trim()) {
        Ok(request) => request,
        Err(error) => {
            crate::logging::warn(format!("invalid request: {error}"));
            send_error(&mut writer, error.to_string());
            return;
        }
    };
    match request {
        Request::Status => {
            let engine = {
                let guard = lock_mutex(&state.engine_status);
                guard.clone()
            };
            let system = build_system_status(&state);
            let _ = send_message(&mut writer, &ServerMessage::Status { engine, system });
        }
        Request::Subscribe => handle_subscribe(&state, &mut writer),
        Request::Scan {
            id,
            targets,
            config,
        } => handle_scan(&state, &mut writer, id, targets, config),
        Request::Cancel { id } => handle_cancel(&state, &mut writer, &id),
        Request::Update => handle_update(&state, &mut writer),
        Request::SetConfig { config } => handle_set_config(&state, &mut writer, config),
        Request::GetSettings => handle_get_settings(&state, &mut writer),
        Request::SaveSettings { settings } => handle_save_settings(&state, &mut writer, settings),
        Request::QuarantineList => handle_quarantine_list(&state, &mut writer),
        Request::QuarantineAdd { path, signature } => {
            handle_quarantine_add(&state, &mut writer, path, signature);
        }
        Request::QuarantineRestore { id } => handle_quarantine_restore(&state, &mut writer, &id),
        Request::QuarantineDelete { id } => handle_quarantine_delete(&state, &mut writer, &id),
        Request::HistoryList => handle_history_list(&state, &mut writer),
        Request::HistoryDelete { id } => handle_history_delete(&state, &mut writer, &id),
        Request::HistoryClear => handle_history_clear(&state, &mut writer),
        Request::ScanPath { path, config } => handle_scan_path(&state, &mut writer, path, config),
        Request::SystemReports => handle_system_reports(&mut writer),
    }
}

fn accept_loop(listener: Listener, state: Arc<SharedState>) {
    while !state.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok(stream) => {
                if !stream.peer_authorized() {
                    drop(stream);
                    continue;
                }
                if state.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                    state.connections.fetch_sub(1, Ordering::SeqCst);
                    drop(stream);
                    continue;
                }
                let state = state.clone();
                std::thread::spawn(move || {
                    let _guard = ConnGuard(&state.connections);
                    handle_connection(state.clone(), stream);
                });
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => {
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
    let _ = std::fs::remove_file(&state.socket_path);
}

fn acquire_instance_lock(socket_path: &Path) -> io::Result<std::fs::File> {
    let lock_path = socket_path
        .parent()
        .map(|parent| parent.join("daemon.lock"))
        .unwrap_or_else(|| PathBuf::from("daemon.lock"));
    if let Some(parent) = lock_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "daemon is already running",
            ));
        }
        Err(std::fs::TryLockError::Error(error)) => return Err(error),
    }
    let _ = set_mode(&lock_path, 0o600);
    Ok(file)
}

fn auto_update_due(state: &SharedState, config: &DaemonConfig, now: DateTime<Utc>) -> bool {
    if !config.auto_update {
        return false;
    }
    let interval_secs = u64::from(config.update_interval_hours.clamp(1, 168)) * 3600;
    let last = *lock_mutex(&state.last_update_check);
    if let Some(last) = last {
        let elapsed = now.signed_duration_since(last).num_seconds().max(0) as u64;
        return elapsed >= interval_secs;
    }
    match database_age_secs(&config.database_path) {
        Some(age) => age >= interval_secs,
        None => true,
    }
}

fn try_auto_update(state: &Arc<SharedState>) {
    if state.updating.swap(true, Ordering::SeqCst) {
        return;
    }
    let _guard = FlagGuard(&state.updating);
    let database_path = {
        let guard = lock_mutex(&state.config);
        guard.database_path.clone()
    };
    crate::logging::info(format!("auto-update started: {}", database_path.display()));
    let result = update_databases(&database_path, &mut |progress| {
        broadcast(state, ServerMessage::UpdateProgress { progress });
    });
    *lock_mutex(&state.last_update_check) = Some(Utc::now());
    let changed = result.as_ref().is_ok_and(|outcome| outcome.updated);
    match &result {
        Ok(outcome) => crate::logging::info(format!(
            "auto-update finished: updated={} signatures={:?} message={}",
            outcome.updated, outcome.signatures, outcome.message
        )),
        Err(error) => crate::logging::warn(format!("auto-update failed: {error}")),
    }
    let wire_result = result
        .as_ref()
        .map(|outcome| outcome.clone())
        .map_err(|error| error.to_string());
    broadcast(
        state,
        ServerMessage::UpdateFinished {
            result: wire_result,
        },
    );
    if changed {
        let state = state.clone();
        std::thread::spawn(move || load_engine(&state));
    }
}

fn auto_update_loop(state: Arc<SharedState>) {
    let mut waiting_initial_engine = true;
    while !state.stop.load(Ordering::SeqCst) {
        if waiting_initial_engine {
            let resolved = {
                let status = lock_mutex(&state.engine_status);
                !matches!(&*status, EngineStatusWire::Loading { .. })
            };
            if resolved {
                waiting_initial_engine = false;
            } else {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
        }
        let config = {
            let guard = lock_mutex(&state.config);
            guard.clone()
        };
        if auto_update_due(&state, &config, Utc::now()) && !state.updating.load(Ordering::SeqCst) {
            try_auto_update(&state);
        }
        let mut waited = Duration::ZERO;
        while waited < AUTO_UPDATE_POLL && !state.stop.load(Ordering::SeqCst) {
            let step = Duration::from_secs(1);
            std::thread::sleep(step);
            waited += step;
        }
    }
}

pub fn serve(options: DaemonOptions) -> io::Result<ServerHandle> {
    let DaemonOptions {
        paths,
        socket_path,
        config,
        watch_paths,
        notify,
    } = options;
    if let Some(parent) = socket_path.parent() {
        std::fs::create_dir_all(parent)?;
        set_mode(parent, 0o700)?;
    }
    let instance_lock = acquire_instance_lock(&socket_path)?;
    match std::fs::remove_file(&socket_path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = Listener::bind(&socket_path)?;
    set_mode(&socket_path, 0o600)?;
    listener.set_nonblocking(true)?;
    let (watch_tx, watch_rx) = std::sync::mpsc::sync_channel::<PathBuf>(WATCH_QUEUE_CAPACITY);
    let stop = Arc::new(AtomicBool::new(false));
    let state = Arc::new(SharedState {
        paths,
        socket_path: socket_path.clone(),
        config: Mutex::new(config),
        engine: Mutex::new(None),
        engine_status: Mutex::new(EngineStatusWire::Loading { percent: None }),
        subscribers: Mutex::new(Vec::new()),
        current_scan: Mutex::new(None),
        engine_generation: AtomicU64::new(0),
        watch: Mutex::new(None),
        watch_paths,
        watch_tx,
        realtime_tx: Mutex::new(None),
        processed: Mutex::new(HashMap::new()),
        notify,
        stop: stop.clone(),
        connections: AtomicUsize::new(0),
        reloading: AtomicBool::new(false),
        reload_again: AtomicBool::new(false),
        updating: AtomicBool::new(false),
        last_update_check: Mutex::new(None),
    });
    crate::logging::info(format!("daemon listening: {}", socket_path.display()));
    apply_watcher(&state);
    start_realtime_pool(&state);
    {
        let state = state.clone();
        std::thread::spawn(move || accept_loop(listener, state));
    }
    {
        let state = state.clone();
        std::thread::spawn(move || load_engine(&state));
    }
    {
        let state = state.clone();
        std::thread::spawn(move || debounce_loop(state, watch_rx));
    }
    {
        let state = state.clone();
        std::thread::spawn(move || auto_update_loop(state));
    }
    Ok(ServerHandle {
        socket_path,
        stop,
        _lock: instance_lock,
    })
}

pub fn run_daemon() -> io::Result<()> {
    let paths = AppPaths::discover()
        .ok_or_else(|| io::Error::other("could not determine application directories"))?;
    paths.ensure_dirs().map_err(io::Error::other)?;
    #[cfg(target_os = "windows")]
    if std::env::var_os("RUSTYCLAM_LOG_FILE").is_none_or(|value| value.is_empty()) {
        crate::logging::set_default_file(paths.log_file());
    }
    let settings = match SettingsStore::new(paths.settings_file()).load() {
        Ok(settings) => settings,
        Err(error) => {
            crate::logging::warn(format!("settings load failed, using defaults: {error}"));
            AppSettings::default()
        }
    };
    let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("rustyclamd"));
    if let Err(error) = crate::autostart::set_enabled(&program, "", settings.autostart) {
        crate::logging::warn(format!("autostart sync failed: {error}"));
    }
    let database_path = resolve_database_path(&settings);
    let config = DaemonConfig::from_settings(&settings, database_path);
    let watch_paths = realtime_watch_targets();
    let socket = paths.socket_path();
    if crate::client::is_running(&socket) {
        return Ok(());
    }
    crate::logging::info(format!("rustyclamd starting: socket={}", socket.display()));
    let language = config.language;
    let handle = serve(DaemonOptions {
        paths,
        socket_path: socket.clone(),
        config,
        watch_paths,
        notify: true,
    })?;
    crate::tray::run(socket, language, handle.stop.clone());
    while !handle.stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{
        AppSettings, DaemonConfig, EngineStatusWire, RealtimeEvent, Request, ScanReport,
        ScanSettings, ServerMessage, ThemeMode,
    };
    use chrono::{TimeZone, Utc};
    use rustyclam_core::{
        AppPaths, HistoryStore, Language, Quarantine, ScanConfig, ScanEvent, ScanStatus,
        default_database_path, max_threads,
    };
    use std::ffi::OsString;
    use std::io::BufReader;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    const EICAR: &[u8] = b"X5O!P%@AP[4\\PZX54(P^)7CC)7}$EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*";

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    struct EnvGuard {
        key: &'static str,
        previous: Option<OsString>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
            let previous = std::env::var_os(key);
            unsafe {
                std::env::set_var(key, value);
            }
            EnvGuard { key, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            unsafe {
                match &self.previous {
                    Some(value) => std::env::set_var(self.key, value),
                    None => std::env::remove_var(self.key),
                }
            }
        }
    }

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "rc-{name}-{:x}-{:08x}",
            std::process::id(),
            rand::random::<u32>()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn base_config(realtime_protection: bool) -> DaemonConfig {
        DaemonConfig {
            database_path: default_database_path(),
            scan: ScanConfig::default(),
            realtime_protection,
            language: Language::Ru,
            scan_threads: 4,
            realtime_threads: 2,
            auto_update: false,
            update_interval_hours: 24,
            notifications: true,
        }
    }

    #[cfg(unix)]
    #[test]
    fn full_scan_is_proxied_through_privileged_helper() {
        use rustyclam_protocol::helper::{HelperMessage, HelperRequest, PrivilegedScanScope};
        use std::os::unix::net::UnixListener;

        let root = temp_root("helper-proxy");
        let paths = AppPaths::with_root(root.clone());
        paths.ensure_dirs().unwrap();
        let helper_socket = root.join("helper.sock");
        let listener = UnixListener::bind(&helper_socket).unwrap();
        let seen: Arc<Mutex<Option<HelperRequest>>> = Arc::new(Mutex::new(None));
        let seen_thread = seen.clone();
        let helper_thread = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            let request: HelperRequest = serde_json::from_str(&line).unwrap();
            *seen_thread.lock().unwrap() = Some(request.clone());
            assert!(matches!(
                request,
                HelperRequest::Scan {
                    scope: PrivilegedScanScope::System,
                    ..
                }
            ));
            let mut send = |message: &HelperMessage| {
                let mut payload = serde_json::to_vec(message).unwrap();
                payload.push(b'\n');
                stream.write_all(&payload).unwrap();
                stream.flush().unwrap();
            };
            send(&HelperMessage::Ack);
            let now = Utc::now();
            let report = ScanReport {
                id: String::from("helper-report"),
                started_at: now,
                finished_at: now,
                duration_ms: 1,
                targets: vec![PathBuf::from("/")],
                files_scanned: 7,
                bytes_scanned: 70,
                detections: Vec::new(),
                errors: 0,
                status: ScanStatus::Clean,
                engine_version: String::from("test"),
                database_version: String::from("test"),
                signatures: 1,
            };
            send(&HelperMessage::Event {
                event: ScanEvent::Preparing {
                    targets: vec![PathBuf::from("/")],
                },
            });
            send(&HelperMessage::Event {
                event: ScanEvent::Started {
                    total_files: 7,
                    targets: vec![PathBuf::from("/")],
                },
            });
            send(&HelperMessage::Event {
                event: ScanEvent::Finished { report },
            });
        });

        let socket = paths.socket_path();
        let handle = serve(DaemonOptions {
            paths: paths.clone(),
            socket_path: socket.clone(),
            config: base_config(false),
            watch_paths: vec![],
            notify: false,
        })
        .unwrap();
        let env_lock = ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _env = EnvGuard::set("RUSTYCLAM_HELPER_SOCKET", &helper_socket);
        let (_subscription, mut reader) = connect_subscribed(&socket);
        wait_ready(&mut reader);
        let config = ScanConfig::default().with_full_scan_excludes();
        let mut scan_stream = crate::client::connect(&socket).unwrap();
        scan_stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        crate::client::send_request(
            &mut scan_stream,
            &Request::Scan {
                id: String::from("scan-helper"),
                targets: vec![PathBuf::from("/")],
                config,
            },
        )
        .unwrap();
        let mut scan_reader = BufReader::new(scan_stream);
        let ack = crate::client::read_message(&mut scan_reader)
            .unwrap()
            .expect("daemon should acknowledge scan");
        assert!(
            matches!(ack, ServerMessage::Ack),
            "expected Ack, got {ack:?}"
        );
        drop(scan_reader);
        let deadline = Instant::now() + Duration::from_secs(30);
        let finished = read_until(&mut reader, deadline, |message| match message {
            ServerMessage::Scan {
                event: ScanEvent::Finished { report },
            } => report.id == "helper-report",
            _ => false,
        });
        match finished {
            ServerMessage::Scan {
                event: ScanEvent::Finished { report },
            } => {
                assert_eq!(report.files_scanned, 7);
                assert_eq!(report.status, ScanStatus::Clean);
            }
            other => panic!("unexpected message: {other:?}"),
        }
        helper_thread.join().unwrap();
        let request = seen.lock().unwrap().clone().unwrap();
        match request {
            HelperRequest::Scan {
                exclude_paths,
                max_file_size_mb,
                ..
            } => {
                assert!(exclude_paths.contains(&PathBuf::from("/proc")));
                assert_eq!(max_file_size_mb, 100);
            }
            other => panic!("unexpected helper request: {other:?}"),
        }
        drop(_env);
        drop(env_lock);
        handle.stop();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn notification_requires_master_and_config_flags() {
        assert!(should_notify(true, true));
        assert!(!should_notify(false, true));
        assert!(!should_notify(true, false));
        assert!(!should_notify(false, false));
    }

    fn connect_subscribed(socket: &Path) -> (Stream, BufReader<Stream>) {
        let mut stream = crate::client::connect(socket).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(250)))
            .unwrap();
        crate::client::send_request(&mut stream, &Request::Subscribe).unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        (stream, reader)
    }

    fn read_until<F>(
        reader: &mut BufReader<Stream>,
        deadline: Instant,
        mut predicate: F,
    ) -> ServerMessage
    where
        F: FnMut(&ServerMessage) -> bool,
    {
        loop {
            match crate::client::read_message(reader) {
                Ok(Some(message)) => {
                    if predicate(&message) {
                        return message;
                    }
                }
                Ok(None) => panic!("daemon closed connection"),
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    if Instant::now() >= deadline {
                        panic!("timed out waiting for message");
                    }
                }
                Err(error) => panic!("read error: {error}"),
            }
        }
    }

    fn wait_ready(reader: &mut BufReader<Stream>) {
        let deadline = Instant::now() + Duration::from_secs(120);
        read_until(reader, deadline, |message| match message {
            ServerMessage::Engine {
                status: EngineStatusWire::Ready { .. },
            } => true,
            ServerMessage::Engine {
                status: EngineStatusWire::Unavailable { message },
            } => panic!("engine unavailable: {message}"),
            _ => false,
        });
    }

    fn sample_report(id: &str, finished_secs: i64) -> ScanReport {
        let timestamp = Utc.timestamp_opt(finished_secs, 0).unwrap();
        ScanReport {
            id: id.to_string(),
            started_at: timestamp,
            finished_at: timestamp,
            duration_ms: 10,
            targets: vec![PathBuf::from("/tmp")],
            files_scanned: 1,
            bytes_scanned: 5,
            detections: Vec::new(),
            errors: 0,
            status: ScanStatus::Clean,
            engine_version: String::from("1.0"),
            database_version: String::from("1"),
            signatures: 1,
        }
    }

    #[test]
    fn status_and_scan_flow() {
        let root = temp_root("scan");
        let paths = AppPaths::with_root(root.clone());
        paths.ensure_dirs().unwrap();
        let socket = paths.socket_path();
        let handle = serve(DaemonOptions {
            paths: paths.clone(),
            socket_path: socket.clone(),
            config: base_config(false),
            watch_paths: vec![root.join("Downloads")],
            notify: false,
        })
        .unwrap();

        let (_subscription, mut reader) = connect_subscribed(&socket);
        wait_ready(&mut reader);

        let scan_dir = root.join("scan-target");
        std::fs::create_dir_all(&scan_dir).unwrap();
        let eicar = scan_dir.join("eicar.com");
        std::fs::write(&eicar, EICAR).unwrap();

        let started = crate::client::request_once(
            &socket,
            &Request::Scan {
                id: String::from("scan-1"),
                targets: vec![scan_dir.clone()],
                config: ScanConfig::default(),
            },
        )
        .unwrap();
        assert!(matches!(started, ServerMessage::Ack));
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut detected = Vec::new();
        let finished = read_until(&mut reader, deadline, |message| match message {
            ServerMessage::Scan {
                event: ScanEvent::Detected { detection },
            } => {
                detected.push(detection.clone());
                false
            }
            ServerMessage::Scan {
                event: ScanEvent::Finished { .. },
            } => true,
            ServerMessage::Error { message } => panic!("scan error: {message}"),
            _ => false,
        });
        let ServerMessage::Scan {
            event: ScanEvent::Finished { report },
        } = finished
        else {
            panic!("expected finished event");
        };
        assert_eq!(report.status, ScanStatus::ThreatsFound);
        let report_id = report.id.clone();
        assert!(
            detected.iter().any(|detection| detection.path == eicar
                && detection.signature == "Eicar-Test-Signature")
        );
        assert!(
            Quarantine::new(paths.quarantine_dir())
                .list()
                .unwrap()
                .is_empty()
        );

        let history = crate::client::request_once(&socket, &Request::HistoryList).unwrap();
        match history {
            ServerMessage::History { reports } => {
                assert!(reports.iter().any(|item| item.id == report_id));
            }
            other => panic!("unexpected history response: {other:?}"),
        }

        let verdict = crate::client::request_once(
            &socket,
            &Request::ScanPath {
                path: eicar.clone(),
                config: None,
            },
        )
        .unwrap();
        match verdict {
            ServerMessage::Verdict { verdict } => {
                assert!(verdict.infected);
                assert_eq!(verdict.signature.as_deref(), Some("Eicar-Test-Signature"));
                assert_eq!(verdict.error, None);
            }
            other => panic!("unexpected verdict response: {other:?}"),
        }

        let missing = crate::client::request_once(
            &socket,
            &Request::ScanPath {
                path: root.join("missing-file"),
                config: Some(ScanConfig::default()),
            },
        )
        .unwrap();
        match missing {
            ServerMessage::Verdict { verdict } => {
                assert!(!verdict.infected);
                assert!(verdict.error.is_some());
            }
            other => panic!("unexpected verdict response: {other:?}"),
        }

        handle.stop();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn closing_scan_connection_does_not_cancel_scan() {
        let root = temp_root("scan-disconnect");
        let paths = AppPaths::with_root(root.clone());
        paths.ensure_dirs().unwrap();
        let socket = paths.socket_path();
        let handle = serve(DaemonOptions {
            paths: paths.clone(),
            socket_path: socket.clone(),
            config: base_config(false),
            watch_paths: vec![root.join("Downloads")],
            notify: false,
        })
        .unwrap();

        let (_subscription, mut reader) = connect_subscribed(&socket);
        wait_ready(&mut reader);

        let scan_dir = root.join("scan-target");
        std::fs::create_dir_all(&scan_dir).unwrap();
        let eicar = scan_dir.join("eicar.com");
        std::fs::write(&eicar, EICAR).unwrap();
        for index in 0..40 {
            std::fs::write(
                scan_dir.join(format!("note-{index}.txt")),
                format!("harmless text {index}"),
            )
            .unwrap();
        }

        let mut scan_stream = crate::client::connect(&socket).unwrap();
        scan_stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        crate::client::send_request(
            &mut scan_stream,
            &Request::Scan {
                id: String::from("scan-disconnect"),
                targets: vec![scan_dir.clone()],
                config: ScanConfig::default(),
            },
        )
        .unwrap();
        let mut scan_reader = BufReader::new(scan_stream);
        let ack = crate::client::read_message(&mut scan_reader)
            .unwrap()
            .expect("daemon should acknowledge scan");
        assert!(
            matches!(ack, ServerMessage::Ack),
            "expected Ack, got {ack:?}"
        );
        drop(scan_reader);

        let deadline = Instant::now() + Duration::from_secs(60);
        let finished = read_until(&mut reader, deadline, |message| match message {
            ServerMessage::Scan {
                event: ScanEvent::Finished { .. },
            } => true,
            ServerMessage::Error { message } => panic!("scan error: {message}"),
            _ => false,
        });
        let ServerMessage::Scan {
            event: ScanEvent::Finished { report },
        } = finished
        else {
            panic!("expected finished event");
        };
        assert_eq!(report.status, ScanStatus::ThreatsFound);
        assert_ne!(report.status, ScanStatus::Cancelled);
        assert_eq!(report.detections.len(), 1);
        assert_eq!(report.detections[0].path, eicar);
        assert_eq!(report.detections[0].signature, "Eicar-Test-Signature");

        let history = crate::client::request_once(&socket, &Request::HistoryList).unwrap();
        match history {
            ServerMessage::History { reports } => {
                assert!(
                    reports.iter().any(|item| item.id == report.id),
                    "finished report must be in history"
                );
            }
            other => panic!("unexpected history response: {other:?}"),
        }

        handle.stop();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn realtime_protection_quarantines_new_file() {
        let root = temp_root("realtime");
        let paths = AppPaths::with_root(root.clone());
        paths.ensure_dirs().unwrap();
        let downloads = root.join("Downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        let socket = paths.socket_path();
        let handle = serve(DaemonOptions {
            paths: paths.clone(),
            socket_path: socket.clone(),
            config: base_config(true),
            watch_paths: vec![downloads.clone()],
            notify: false,
        })
        .unwrap();

        let (_subscription, mut reader) = connect_subscribed(&socket);
        wait_ready(&mut reader);

        let eicar = downloads.join("eicar.com");
        std::fs::write(&eicar, EICAR).unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let quarantined = read_until(&mut reader, deadline, |message| match message {
            ServerMessage::Realtime {
                event: RealtimeEvent::Quarantined { path, .. },
            } => path == &eicar,
            ServerMessage::Realtime {
                event: RealtimeEvent::QuarantineFailed { error, .. },
            } => panic!("quarantine failed: {error}"),
            _ => false,
        });
        let ServerMessage::Realtime {
            event:
                RealtimeEvent::Quarantined {
                    path,
                    signature,
                    file_name,
                },
        } = quarantined
        else {
            panic!("expected quarantined event");
        };
        assert_eq!(path, eicar);
        assert_eq!(signature, "Eicar-Test-Signature");
        assert_eq!(file_name, "eicar.com");
        assert!(!eicar.exists());
        let entries = Quarantine::new(paths.quarantine_dir()).list().unwrap();
        assert!(
            entries
                .iter()
                .any(|entry| entry.original_path == eicar
                    && entry.signature == "Eicar-Test-Signature")
        );

        let env_lock = ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _env = EnvGuard::set("XDG_CONFIG_HOME", root.join("xdg-config"));
        let settings = AppSettings {
            autostart: false,
            auto_update: false,
            realtime_protection: true,
            update_interval_hours: 24,
            scan: ScanSettings {
                exclude_paths: vec![downloads.clone()],
                ..ScanSettings::default()
            },
            ..AppSettings::default()
        };
        let saved =
            crate::client::request_once(&socket, &Request::SaveSettings { settings }).unwrap();
        assert!(matches!(saved, ServerMessage::Ack));
        drop(_env);
        drop(env_lock);

        let second = downloads.join("eicar2.com");
        std::fs::write(&second, EICAR).unwrap();
        std::thread::sleep(Duration::from_millis(1800));
        assert!(second.exists());
        assert_eq!(
            Quarantine::new(paths.quarantine_dir())
                .list()
                .unwrap()
                .len(),
            1
        );

        handle.stop();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn quarantine_flow_via_socket() {
        let root = temp_root("quarantine");
        let paths = AppPaths::with_root(root.clone());
        paths.ensure_dirs().unwrap();
        let socket = paths.socket_path();
        let handle = serve(DaemonOptions {
            paths: paths.clone(),
            socket_path: socket.clone(),
            config: base_config(false),
            watch_paths: vec![],
            notify: false,
        })
        .unwrap();

        let file = root.join("eicar.com");
        std::fs::write(&file, EICAR).unwrap();

        let listed = crate::client::request_once(&socket, &Request::QuarantineList).unwrap();
        match listed {
            ServerMessage::QuarantineList { entries } => assert!(entries.is_empty()),
            other => panic!("unexpected list response: {other:?}"),
        }
        let added = crate::client::request_once(
            &socket,
            &Request::QuarantineAdd {
                path: file.clone(),
                signature: String::from("Eicar-Test-Signature"),
            },
        )
        .unwrap();
        let entry = match added {
            ServerMessage::QuarantineAdded { entry } => entry,
            other => panic!("unexpected add response: {other:?}"),
        };
        assert_eq!(entry.original_path, file);
        assert_eq!(entry.signature, "Eicar-Test-Signature");
        assert!(!file.exists());

        let listed = crate::client::request_once(&socket, &Request::QuarantineList).unwrap();
        match listed {
            ServerMessage::QuarantineList { entries } => {
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].id, entry.id);
            }
            other => panic!("unexpected list response: {other:?}"),
        }

        let restored = crate::client::request_once(
            &socket,
            &Request::QuarantineRestore {
                id: entry.id.clone(),
            },
        )
        .unwrap();
        match restored {
            ServerMessage::QuarantineRestored { path } => {
                assert_eq!(path, file);
                assert_eq!(std::fs::read(&file).unwrap(), EICAR);
            }
            other => panic!("unexpected restore response: {other:?}"),
        }

        let readded = crate::client::request_once(
            &socket,
            &Request::QuarantineAdd {
                path: file.clone(),
                signature: String::from("Sig"),
            },
        )
        .unwrap();
        let second = match readded {
            ServerMessage::QuarantineAdded { entry } => entry,
            other => panic!("unexpected add response: {other:?}"),
        };
        let deleted = crate::client::request_once(
            &socket,
            &Request::QuarantineDelete {
                id: second.id.clone(),
            },
        )
        .unwrap();
        assert!(matches!(deleted, ServerMessage::Ack));
        let listed = crate::client::request_once(&socket, &Request::QuarantineList).unwrap();
        match listed {
            ServerMessage::QuarantineList { entries } => assert!(entries.is_empty()),
            other => panic!("unexpected list response: {other:?}"),
        }

        handle.stop();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn history_delete_and_clear_via_socket() {
        let root = temp_root("history");
        let paths = AppPaths::with_root(root.clone());
        paths.ensure_dirs().unwrap();
        let store = HistoryStore::new(paths.history_file());
        store.append(&sample_report("first", 100)).unwrap();
        let socket = paths.socket_path();
        let handle = serve(DaemonOptions {
            paths: paths.clone(),
            socket_path: socket.clone(),
            config: base_config(false),
            watch_paths: vec![],
            notify: false,
        })
        .unwrap();

        let listed = crate::client::request_once(&socket, &Request::HistoryList).unwrap();
        match listed {
            ServerMessage::History { reports } => {
                assert_eq!(reports.len(), 1);
                assert_eq!(reports[0].id, "first");
            }
            other => panic!("unexpected history response: {other:?}"),
        }
        let deleted = crate::client::request_once(
            &socket,
            &Request::HistoryDelete {
                id: String::from("first"),
            },
        )
        .unwrap();
        assert!(matches!(deleted, ServerMessage::Ack));
        let missing = crate::client::request_once(
            &socket,
            &Request::HistoryDelete {
                id: String::from("first"),
            },
        )
        .unwrap();
        assert!(matches!(missing, ServerMessage::Error { .. }));

        store.append(&sample_report("a", 200)).unwrap();
        store.append(&sample_report("b", 300)).unwrap();
        let cleared = crate::client::request_once(&socket, &Request::HistoryClear).unwrap();
        assert!(matches!(cleared, ServerMessage::Ack));
        let listed = crate::client::request_once(&socket, &Request::HistoryList).unwrap();
        match listed {
            ServerMessage::History { reports } => assert!(reports.is_empty()),
            other => panic!("unexpected history response: {other:?}"),
        }

        handle.stop();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn settings_get_and_save_roundtrip() {
        let root = temp_root("settings");
        let paths = AppPaths::with_root(root.clone());
        paths.ensure_dirs().unwrap();
        let socket = paths.socket_path();
        let handle = serve(DaemonOptions {
            paths: paths.clone(),
            socket_path: socket.clone(),
            config: base_config(false),
            watch_paths: vec![],
            notify: false,
        })
        .unwrap();

        let initial = crate::client::request_once(&socket, &Request::GetSettings).unwrap();
        let mut settings = match initial {
            ServerMessage::Settings { settings } => settings,
            other => panic!("unexpected settings response: {other:?}"),
        };
        assert_eq!(settings.scan.max_file_size_mb, 100);
        settings.language = Language::En;
        settings.theme = ThemeMode::Dark;
        settings.notifications = false;
        settings.autostart = false;
        settings.auto_update = false;
        settings.scan_threads = 0;
        settings.realtime_threads = 999;
        settings.update_interval_hours = 500;
        settings.scan.max_file_size_mb = 0;
        settings.scan.exclude_paths = vec![root.join("skip")];

        let env_lock = ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _env = EnvGuard::set("XDG_CONFIG_HOME", root.join("xdg-config"));
        let saved =
            crate::client::request_once(&socket, &Request::SaveSettings { settings }).unwrap();
        assert!(matches!(saved, ServerMessage::Ack));
        drop(_env);
        drop(env_lock);

        let after = crate::client::request_once(&socket, &Request::GetSettings).unwrap();
        let loaded = match after {
            ServerMessage::Settings { settings } => settings,
            other => panic!("unexpected settings response: {other:?}"),
        };
        assert_eq!(loaded.language, Language::En);
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert!(!loaded.notifications);
        assert!(!loaded.autostart);
        assert!(!loaded.auto_update);
        assert_eq!(loaded.scan_threads, 1);
        assert_eq!(loaded.realtime_threads, max_threads());
        assert_eq!(loaded.update_interval_hours, 168);
        assert_eq!(loaded.scan.max_file_size_mb, 1);
        assert_eq!(loaded.scan.exclude_paths, vec![root.join("skip")]);
        assert!(
            !root
                .join("xdg-config/autostart/rustyclamd.desktop")
                .exists()
        );

        let status = crate::client::request_once(&socket, &Request::Status).unwrap();
        match status {
            ServerMessage::Status { system, .. } => {
                assert!(!system.auto_update);
                assert_eq!(system.update_interval_hours, 168);
            }
            other => panic!("unexpected status response: {other:?}"),
        }

        handle.stop();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unavailable_database_reports_status_and_verdict_error() {
        let root = temp_root("unavailable");
        let paths = AppPaths::with_root(root.clone());
        paths.ensure_dirs().unwrap();
        let socket = paths.socket_path();
        let config = DaemonConfig {
            database_path: root.join("missing-database"),
            ..base_config(false)
        };
        let handle = serve(DaemonOptions {
            paths: paths.clone(),
            socket_path: socket.clone(),
            config,
            watch_paths: vec![],
            notify: false,
        })
        .unwrap();

        let env_lock = ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _env = EnvGuard::set("RUSTYCLAM_HELPER_ACTIVE", root.join("no-helper.active"));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let message = crate::client::request_once(&socket, &Request::Status).unwrap();
            match message {
                ServerMessage::Status {
                    engine: EngineStatusWire::Unavailable { .. },
                    system,
                } => {
                    assert!(!system.helper_active);
                    break;
                }
                ServerMessage::Status { .. } if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                other => panic!("unexpected status response: {other:?}"),
            }
        }
        let verdict = crate::client::request_once(
            &socket,
            &Request::ScanPath {
                path: root.join("any-file"),
                config: None,
            },
        )
        .unwrap();
        match verdict {
            ServerMessage::Verdict { verdict } => {
                assert!(!verdict.infected);
                assert!(verdict.error.is_some());
            }
            other => panic!("unexpected verdict response: {other:?}"),
        }
        drop(_env);
        drop(env_lock);

        handle.stop();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn system_reports_lists_json_files() {
        let root = temp_root("reports");
        let paths = AppPaths::with_root(root.clone());
        paths.ensure_dirs().unwrap();
        let reports_dir = root.join("reports");
        std::fs::create_dir_all(&reports_dir).unwrap();
        std::fs::write(
            reports_dir.join("old.json"),
            serde_json::to_vec(&sample_report("old", 100)).unwrap(),
        )
        .unwrap();
        std::fs::write(
            reports_dir.join("new.json"),
            serde_json::to_vec(&sample_report("new", 200)).unwrap(),
        )
        .unwrap();
        std::fs::write(reports_dir.join("broken.json"), b"{ not json").unwrap();
        let socket = paths.socket_path();
        let handle = serve(DaemonOptions {
            paths: paths.clone(),
            socket_path: socket.clone(),
            config: base_config(false),
            watch_paths: vec![],
            notify: false,
        })
        .unwrap();

        let env_lock = ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _env = EnvGuard::set("RUSTYCLAM_HELPER_REPORTS", &reports_dir);
        let message = crate::client::request_once(&socket, &Request::SystemReports).unwrap();
        drop(_env);
        drop(env_lock);
        match message {
            ServerMessage::Reports { reports } => {
                let ids: Vec<&str> = reports.iter().map(|report| report.id.as_str()).collect();
                assert_eq!(ids, vec!["new", "old"]);
            }
            other => panic!("unexpected reports response: {other:?}"),
        }

        handle.stop();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn system_reports_reject_symlinks_non_regular_and_oversized_files() {
        use std::os::unix::fs::symlink;
        let root = temp_root("reports-safe");
        let target = root.join("target.json");
        std::fs::write(&target, b"{}").unwrap();
        assert!(open_report_file(&target).is_ok());

        let link = root.join("link.json");
        symlink(&target, &link).unwrap();
        assert!(open_report_file(&link).is_err());

        let directory = root.join("dir.json");
        std::fs::create_dir(&directory).unwrap();
        assert!(open_report_file(&directory).is_err());

        let big = root.join("big.json");
        let data = vec![b' '; MAX_REPORT_BYTES as usize + 1];
        std::fs::write(&big, data).unwrap();
        assert!(open_report_file(&big).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    fn minimal_state(name: &str) -> (Arc<SharedState>, PathBuf) {
        let root = temp_root(name);
        let paths = AppPaths::with_root(root.clone());
        paths.ensure_dirs().unwrap();
        let socket = paths.socket_path();
        let (watch_tx, _watch_rx) = std::sync::mpsc::sync_channel(1);
        let state = Arc::new(SharedState {
            paths,
            socket_path: socket,
            config: Mutex::new(base_config(false)),
            engine: Mutex::new(None),
            engine_status: Mutex::new(EngineStatusWire::Loading { percent: None }),
            subscribers: Mutex::new(Vec::new()),
            current_scan: Mutex::new(None),
            engine_generation: AtomicU64::new(0),
            watch: Mutex::new(None),
            watch_paths: Vec::new(),
            watch_tx,
            realtime_tx: Mutex::new(None),
            processed: Mutex::new(HashMap::new()),
            notify: false,
            stop: Arc::new(AtomicBool::new(false)),
            connections: AtomicUsize::new(0),
            reloading: AtomicBool::new(false),
            reload_again: AtomicBool::new(false),
            updating: AtomicBool::new(false),
            last_update_check: Mutex::new(None),
        });
        (state, root)
    }

    #[test]
    fn subscriber_exits_when_client_disconnects() {
        let (state, root) = minimal_state("subscribe-disconnect");
        let socket = state.socket_path.clone();
        let listener = Listener::bind(&socket).unwrap();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let thread_state = state.clone();
        let handle = std::thread::spawn(move || {
            if let Ok(server_stream) = listener.accept() {
                let mut writer = server_stream;
                handle_subscribe(&thread_state, &mut writer);
            }
            let _ = done_tx.send(());
        });
        let client = crate::client::connect(&socket).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut reader = BufReader::new(client.try_clone().unwrap());
        let message = crate::client::read_message(&mut reader).unwrap().unwrap();
        assert!(matches!(message, ServerMessage::Engine { .. }));
        assert_eq!(lock_mutex(&state.subscribers).len(), 1);
        drop(reader);
        drop(client);
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("subscriber did not exit after disconnect");
        handle.join().unwrap();
        assert!(lock_mutex(&state.subscribers).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn subscriber_exits_when_removed_from_registry() {
        let (state, root) = minimal_state("subscribe-remove");
        let socket = state.socket_path.clone();
        let listener = Listener::bind(&socket).unwrap();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let thread_state = state.clone();
        let handle = std::thread::spawn(move || {
            if let Ok(server_stream) = listener.accept() {
                let mut writer = server_stream;
                handle_subscribe(&thread_state, &mut writer);
            }
            let _ = done_tx.send(());
        });
        let client = crate::client::connect(&socket).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut reader = BufReader::new(client.try_clone().unwrap());
        let message = crate::client::read_message(&mut reader).unwrap().unwrap();
        assert!(matches!(message, ServerMessage::Engine { .. }));
        lock_mutex(&state.subscribers).clear();
        done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("subscriber did not exit after removal");
        handle.join().unwrap();
        drop(reader);
        drop(client);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn processed_dedup_tracks_file_changes_and_bounds_size() {
        let mut processed = HashMap::new();
        let path = PathBuf::from("/tmp/sample");
        let now = Instant::now();
        assert!(mark_processed(&mut processed, &path, 100, 10, now));
        assert!(!mark_processed(
            &mut processed,
            &path,
            100,
            10,
            now + Duration::from_secs(1)
        ));
        assert!(mark_processed(
            &mut processed,
            &path,
            200,
            10,
            now + Duration::from_secs(1)
        ));
        assert!(mark_processed(
            &mut processed,
            &path,
            200,
            20,
            now + Duration::from_secs(2)
        ));
        assert!(mark_processed(
            &mut processed,
            &path,
            300,
            20,
            now + Duration::from_secs(10)
        ));
        for index in 0..(MAX_PROCESSED + 100) {
            let other = PathBuf::from(format!("/tmp/sample-{index}"));
            mark_processed(&mut processed, &other, 1, 1, now);
        }
        assert!(processed.len() <= MAX_PROCESSED);
    }

    #[test]
    fn cancel_unknown_scan_returns_error() {
        let root = temp_root("cancel");
        let paths = AppPaths::with_root(root.clone());
        paths.ensure_dirs().unwrap();
        let socket = paths.socket_path();
        let handle = serve(DaemonOptions {
            paths: paths.clone(),
            socket_path: socket.clone(),
            config: base_config(false),
            watch_paths: vec![root.join("Downloads")],
            notify: false,
        })
        .unwrap();

        let message = crate::client::request_once(
            &socket,
            &Request::Cancel {
                id: String::from("x"),
            },
        )
        .unwrap();
        match message {
            ServerMessage::Error { message } => assert_eq!(message, "scan not found"),
            other => panic!("unexpected response: {other:?}"),
        }
        handle.stop();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&root);
    }
}
