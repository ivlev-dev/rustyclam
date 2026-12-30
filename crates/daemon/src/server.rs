use crate::protocol::{DaemonConfig, EngineStatusWire, RealtimeEvent, Request, ServerMessage};
use async_channel::{Sender, TryRecvError, TrySendError};
use notify::event::{AccessKind, AccessMode, EventKind, ModifyKind};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use rustyclam_core::{
    AppPaths, ClamEngine, DesktopNotifier, Language, Notifier, Quarantine, ScanConfig, ScanEvent,
    SettingsStore, default_database_path, realtime_watch_targets, scan_with_engine_parallel,
    update_databases,
};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const MAX_CONNECTIONS: usize = 64;
const MAX_SUBSCRIBERS: usize = 32;
const MAX_REQUEST_BYTES: u64 = 1024 * 1024;
const WATCH_QUEUE_CAPACITY: usize = 4096;
const MAX_PENDING_PATHS: usize = 8192;
const SOCKET_TIMEOUT: Duration = Duration::from_secs(10);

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
        let mut guard = lock_mutex(&self.state.current_scan);
        if guard.as_ref().is_some_and(|active| active.id == self.id) {
            *guard = None;
        }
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
    processed: Mutex<HashMap<PathBuf, Instant>>,
    notify: bool,
    stop: Arc<AtomicBool>,
    connections: AtomicUsize,
    reloading: AtomicBool,
    reload_again: AtomicBool,
    updating: AtomicBool,
}

fn lock_mutex<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn broadcast(state: &SharedState, message: ServerMessage) {
    let mut subscribers = lock_mutex(&state.subscribers);
    subscribers.retain(|sender| match sender.try_send(message.clone()) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) => false,
        Err(TrySendError::Closed(_)) => false,
    });
}

fn send_message(writer: &mut UnixStream, message: &ServerMessage) -> io::Result<()> {
    let mut payload = serde_json::to_vec(message)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    payload.push(b'\n');
    writer.write_all(&payload)?;
    writer.flush()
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
        if path.is_dir() {
            let _ = watcher.watch(path, RecursiveMode::Recursive);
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
        Language::Ru => format!("Фоновая защита: угроза в {name}, не удалось переместить в карантин"),
        Language::En => format!("Real-time protection: threat in {name}, could not move to quarantine"),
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

fn process_realtime_file(state: &Arc<SharedState>, path: &Path) {
    let config = {
        let guard = lock_mutex(&state.config);
        guard.clone()
    };
    if !config.realtime_protection {
        return;
    }
    if is_internal_path(state, path) {
        return;
    }
    if config
        .scan
        .exclude_paths
        .iter()
        .any(|excluded| !excluded.as_os_str().is_empty() && path.starts_with(excluded))
    {
        return;
    }
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => return,
    };
    if !metadata.is_file() {
        return;
    }
    let max_bytes = config
        .scan
        .max_file_size_mb
        .saturating_mul(1024 * 1024);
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
    let now = Instant::now();
    {
        let mut processed = lock_mutex(&state.processed);
        if let Some(last) = processed.get(path)
            && now.saturating_duration_since(*last) < Duration::from_secs(5)
        {
            return;
        }
        processed.insert(path.to_path_buf(), now);
        if processed.len() > 4096 {
            processed.retain(|_, timestamp| {
                now.saturating_duration_since(*timestamp) < Duration::from_secs(5)
            });
        }
    }
    let scan_result = {
        let Ok(_thread_ref) = engine.thread_ref() else {
            return;
        };
        engine.scan_file_with_config(path, &config.scan)
    };
    let Ok(result) = scan_result else {
        return;
    };
    if !result.infected {
        return;
    }
    let signature = result.signature.unwrap_or_else(|| String::from("Unknown"));
    let quarantine = Quarantine::new(state.paths.quarantine_dir());
    match quarantine.add(path, &signature) {
        Ok(entry) => {
            let file_name = entry.file_name;
            broadcast(
                state,
                ServerMessage::Realtime {
                    event: RealtimeEvent::Quarantined {
                        path: path.to_path_buf(),
                        signature,
                        file_name: file_name.clone(),
                    },
                },
            );
            if state.notify {
                notify_quarantined(config.language, file_name);
            }
        }
        Err(error) => {
            let name = path
                .file_name()
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            broadcast(
                state,
                ServerMessage::Realtime {
                    event: RealtimeEvent::QuarantineFailed {
                        path: path.to_path_buf(),
                        signature,
                        error: error.to_string(),
                    },
                },
            );
            if state.notify {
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
                if pending.len() < MAX_PENDING_PATHS || pending.contains_key(&path) {
                    if let Ok(metadata) = std::fs::metadata(&path)
                        && metadata.is_file()
                    {
                        pending.insert(path, Instant::now() + Duration::from_millis(600));
                    }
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
        let result = ClamEngine::load_with_progress(
            &config.database_path,
            &config.scan,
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

fn handle_subscribe(state: &Arc<SharedState>, writer: &mut UnixStream) {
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
    while !failed && !state.stop.load(Ordering::SeqCst) {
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
    writer: &mut UnixStream,
    id: String,
    targets: Vec<PathBuf>,
    config: ScanConfig,
) {
    let config = config.sanitized();
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut guard = lock_mutex(&state.current_scan);
        if guard.is_some() {
            drop(guard);
            let _ = send_message(
                writer,
                &ServerMessage::Error {
                    message: String::from("another scan is already running"),
                },
            );
            return;
        }
        *guard = Some(ActiveScan {
            id: id.clone(),
            cancel: cancel.clone(),
        });
    }
    let _cleanup = ScanCleanup {
        state: state.as_ref(),
        id: &id,
    };
    let mut write_failed = false;
    let mut last_progress = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .unwrap_or_else(Instant::now);
    let engine = { lock_mutex(&state.engine).clone() };
    match engine {
        Some(engine) => {
            let workers = lock_mutex(&state.config).scan_threads.clamp(1, 32) as usize;
            scan_with_engine_parallel(
                &engine,
                &targets,
                &config,
                &cancel,
                workers,
                &mut |event| {
                    if write_failed {
                        return;
                    }
                    if matches!(event, ScanEvent::Progress { .. }) {
                        if last_progress.elapsed() < Duration::from_millis(100) {
                            return;
                        }
                        last_progress = Instant::now();
                    }
                    if send_message(writer, &ServerMessage::Scan { event }).is_err() {
                        write_failed = true;
                        cancel.store(true, Ordering::SeqCst);
                    }
                },
            );
        }
        None => {
            let _ = send_message(
                writer,
                &ServerMessage::Error {
                    message: String::from("engine is not ready"),
                },
            );
        }
    }
}

fn handle_cancel(state: &SharedState, writer: &mut UnixStream, id: &str) {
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

fn handle_update(state: &Arc<SharedState>, writer: &mut UnixStream) {
    if state.updating.swap(true, Ordering::SeqCst) {
        let _ = send_message(
            writer,
            &ServerMessage::Error {
                message: String::from("update is already running"),
            },
        );
        return;
    }
    let _guard = FlagGuard(&state.updating);
    let database_path = {
        let guard = lock_mutex(&state.config);
        guard.database_path.clone()
    };
    let mut write_failed = false;
    let result = update_databases(&database_path, &mut |progress| {
        if write_failed {
            return;
        }
        if send_message(writer, &ServerMessage::UpdateProgress { progress }).is_err() {
            write_failed = true;
        }
    });
    let reload = result.is_ok();
    let message = ServerMessage::UpdateFinished {
        result: result.map_err(|error| error.to_string()),
    };
    let _ = send_message(writer, &message);
    if reload {
        let state = state.clone();
        std::thread::spawn(move || load_engine(&state));
    }
}

fn handle_set_config(state: &Arc<SharedState>, writer: &mut UnixStream, new_config: DaemonConfig) {
    let mut new_config = new_config;
    new_config.scan = new_config.scan.sanitized();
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
    let _ = send_message(writer, &ServerMessage::Ack);
}

fn handle_connection(state: Arc<SharedState>, stream: UnixStream) {
    let reader_stream = match stream.try_clone() {
        Ok(stream) => stream,
        Err(_) => return,
    };
    let mut reader = BufReader::new(reader_stream);
    let mut writer = stream;
    let _ = writer.set_read_timeout(Some(SOCKET_TIMEOUT));
    let _ = writer.set_write_timeout(Some(SOCKET_TIMEOUT));
    let mut line = String::new();
    let read_result = {
        let mut limited = (&mut reader).take(MAX_REQUEST_BYTES + 1);
        limited.read_line(&mut line)
    };
    match read_result {
        Ok(0) => return,
        Ok(bytes) if bytes as u64 > MAX_REQUEST_BYTES => {
            let _ = send_message(
                &mut writer,
                &ServerMessage::Error {
                    message: String::from("request is too large"),
                },
            );
            return;
        }
        Ok(_) => {}
        Err(_) => return,
    }
    let request: Request = match serde_json::from_str(line.trim()) {
        Ok(request) => request,
        Err(error) => {
            let _ = send_message(
                &mut writer,
                &ServerMessage::Error {
                    message: error.to_string(),
                },
            );
            return;
        }
    };
    match request {
        Request::Status => {
            let status = {
                let guard = lock_mutex(&state.engine_status);
                guard.clone()
            };
            let _ = send_message(&mut writer, &ServerMessage::Engine { status });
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
    }
}

fn accept_loop(listener: UnixListener, state: Arc<SharedState>) {
    while !state.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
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
    use std::os::unix::io::AsRawFd;
    let ret = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if ret != 0 {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "daemon is already running",
        ));
    }
    let _ = std::fs::set_permissions(&lock_path, std::fs::Permissions::from_mode(0o600));
    Ok(file)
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
    }
    let instance_lock = acquire_instance_lock(&socket_path)?;
    match std::fs::remove_file(&socket_path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = UnixListener::bind(&socket_path)?;
    std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(0o600))?;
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
    });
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
    Ok(ServerHandle {
        socket_path,
        stop,
        _lock: instance_lock,
    })
}

pub fn run_daemon() -> io::Result<()> {
    let paths = AppPaths::discover().map_err(io::Error::other)?;
    paths.ensure_dirs().map_err(io::Error::other)?;
    let settings = SettingsStore::new(paths.settings_file())
        .load()
        .unwrap_or_default();
    let database_path = settings
        .database_path
        .clone()
        .unwrap_or_else(default_database_path);
    let config = DaemonConfig::from_settings(&settings, database_path);
    let watch_paths = realtime_watch_targets();
    let socket = paths.socket_path();
    if crate::client::is_running(&socket) {
        return Ok(());
    }
    let language = config.language;
    let handle = serve(DaemonOptions {
        paths,
        socket_path: socket.clone(),
        config,
        watch_paths,
        notify: true,
    })?;
    let _ = crate::tray::spawn(socket, language, handle.stop.clone());
    while !handle.stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{DaemonConfig, EngineStatusWire, RealtimeEvent, Request, ServerMessage};
    use rustyclam_core::{AppPaths, Language, Quarantine, ScanConfig, ScanEvent, ScanStatus, default_database_path};
    use std::io::BufReader;
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    const EICAR: &[u8] =
        b"X5O!P%@AP[4\\PZX54(P^)7CC)7}$EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*";

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "rustyclam-daemon-{}-{}-{}",
            name,
            std::process::id(),
            rand::random::<u64>()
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
        }
    }

    fn connect_subscribed(socket: &Path) -> (UnixStream, BufReader<UnixStream>) {
        let mut stream = crate::client::connect(socket).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(250)))
            .unwrap();
        crate::client::send_request(&mut stream, &Request::Subscribe).unwrap();
        let reader = BufReader::new(stream.try_clone().unwrap());
        (stream, reader)
    }

    fn read_until<F>(
        reader: &mut BufReader<UnixStream>,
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

    fn wait_ready(reader: &mut BufReader<UnixStream>) {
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

        let mut scan_stream = crate::client::connect(&socket).unwrap();
        scan_stream
            .set_read_timeout(Some(Duration::from_millis(250)))
            .unwrap();
        crate::client::send_request(
            &mut scan_stream,
            &Request::Scan {
                id: String::from("scan-1"),
                targets: vec![scan_dir.clone()],
                config: ScanConfig::default(),
            },
        )
        .unwrap();
        let mut scan_reader = BufReader::new(scan_stream);
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut detected = Vec::new();
        let finished = read_until(&mut scan_reader, deadline, |message| match message {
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
        assert!(detected
            .iter()
            .any(|detection| detection.path == eicar
                && detection.signature == "Eicar-Test-Signature"));
        assert!(Quarantine::new(paths.quarantine_dir())
            .list()
            .unwrap()
            .is_empty());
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
        assert!(entries
            .iter()
            .any(|entry| entry.original_path == eicar
                && entry.signature == "Eicar-Test-Signature"));
        handle.stop();
        std::thread::sleep(Duration::from_millis(100));
        let _ = std::fs::remove_dir_all(&root);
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
