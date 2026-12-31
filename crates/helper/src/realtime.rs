use crate::cache::{CacheKey, CleanCache};
use crate::config::HelperConfig;
use crate::engine::EngineProvider;
use crate::fanotify::{
    EventFd, FAN_ALLOW, FAN_DENY, FanotifyFd, RawEvent, is_overflow_event, is_permission_event,
    parse_event_buffer,
};
use crate::filter::{EventPath, PathFilters, classify_event_path, file_size_in_range};
use rustyclam_core::Quarantine;
use rustyclam_protocol::ScanConfig;
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::os::unix::io::RawFd;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const PENDING_WAIT_TIMEOUT: Duration = Duration::from_secs(30);
const OVERFLOW_LOG_INTERVAL: Duration = Duration::from_secs(10);

pub(crate) fn should_log_overflow(last: &mut Option<Instant>, now: Instant) -> bool {
    let allowed = match last {
        Some(timestamp) => now.duration_since(*timestamp) >= OVERFLOW_LOG_INTERVAL,
        None => true,
    };
    if allowed {
        *last = Some(now);
    }
    allowed
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanVerdict {
    Clean,
    Infected(String),
    Failed(String),
}

impl ScanVerdict {
    fn response(&self) -> u32 {
        match self {
            ScanVerdict::Clean | ScanVerdict::Failed(_) => FAN_ALLOW,
            ScanVerdict::Infected(_) => FAN_DENY,
        }
    }
}

type PendingSlot = Arc<(Mutex<Option<ScanVerdict>>, Condvar)>;

pub struct PendingScans {
    entries: Mutex<HashMap<CacheKey, PendingSlot>>,
}

pub enum PendingRole<'a> {
    Leader(PendingLeader<'a>),
    Waiter(PendingSlot),
}

pub struct PendingLeader<'a> {
    scans: &'a PendingScans,
    key: CacheKey,
    slot: PendingSlot,
    finished: bool,
}

impl PendingScans {
    pub fn new() -> Self {
        PendingScans {
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub fn acquire(&self, key: CacheKey) -> PendingRole<'_> {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(slot) = entries.get(&key) {
            return PendingRole::Waiter(slot.clone());
        }
        let slot: PendingSlot = Arc::new((Mutex::new(None), Condvar::new()));
        entries.insert(key, slot.clone());
        PendingRole::Leader(PendingLeader {
            scans: self,
            key,
            slot,
            finished: false,
        })
    }

    fn remove(&self, key: &CacheKey, slot: &PendingSlot) {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(existing) = entries.get(key)
            && Arc::ptr_eq(existing, slot)
        {
            entries.remove(key);
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }
}

impl PendingLeader<'_> {
    pub fn finish(mut self, verdict: ScanVerdict) {
        self.publish(verdict);
        self.scans.remove(&self.key, &self.slot);
        self.finished = true;
    }

    fn publish(&self, verdict: ScanVerdict) {
        let (lock, condvar) = &*self.slot;
        let mut guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.is_none() {
            *guard = Some(verdict);
        }
        drop(guard);
        condvar.notify_all();
    }
}

impl Drop for PendingLeader<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.publish(ScanVerdict::Failed(String::from("скан прерван")));
            self.scans.remove(&self.key, &self.slot);
        }
    }
}

pub fn wait_for_verdict(slot: &PendingSlot, timeout: Duration) -> Option<ScanVerdict> {
    let (lock, condvar) = &**slot;
    let deadline = Instant::now() + timeout;
    let mut guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    loop {
        if let Some(verdict) = guard.as_ref() {
            return Some(verdict.clone());
        }
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        let remaining = deadline.saturating_duration_since(now);
        let (next, wait_result) = condvar
            .wait_timeout(guard, remaining)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard = next;
        if wait_result.timed_out() && guard.is_none() {
            return None;
        }
    }
}

pub struct RealtimeContext {
    config: HelperConfig,
    filters: PathFilters,
    fan: Arc<FanotifyFd>,
    cache: Mutex<CleanCache>,
    pending: PendingScans,
    engine: Arc<EngineProvider>,
    max_bytes: u64,
    scan_config: ScanConfig,
}

impl RealtimeContext {
    pub fn new(
        config: HelperConfig,
        runtime_dir: &Path,
        fan: Arc<FanotifyFd>,
        engine: Arc<EngineProvider>,
    ) -> Self {
        let filters = PathFilters::new(&config, runtime_dir);
        let max_bytes = config.max_scan_bytes();
        let scan_config = ScanConfig {
            max_file_size_mb: config.max_scan_file_size_mb.max(1),
            max_file_count: 1,
            max_recursion: 16,
            scan_archives: true,
            heuristic: true,
            follow_symlinks: false,
            exclude_paths: Vec::new(),
        };
        RealtimeContext {
            cache: Mutex::new(CleanCache::new(
                config.clean_cache_ttl_secs,
                crate::cache::DEFAULT_MAX_ENTRIES,
            )),
            pending: PendingScans::new(),
            filters,
            max_bytes,
            scan_config,
            fan,
            engine,
            config,
        }
    }
}

pub struct EventTask {
    pub fd: EventFd,
}

struct FileStat {
    key: CacheKey,
    is_regular: bool,
    size: u64,
}

pub fn start_pool(
    ctx: Arc<RealtimeContext>,
    workers: usize,
) -> (SyncSender<EventTask>, Vec<JoinHandle<()>>) {
    let capacity = workers.saturating_mul(64).max(64);
    let (tx, rx) = sync_channel::<EventTask>(capacity);
    let rx = Arc::new(Mutex::new(rx));
    let mut handles = Vec::with_capacity(workers);
    let worker_count = workers.max(1);
    for _ in 0..worker_count {
        let rx: Arc<Mutex<Receiver<EventTask>>> = rx.clone();
        let ctx = ctx.clone();
        let handle = std::thread::spawn(move || {
            loop {
                let received = {
                    let guard = rx.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    guard.recv()
                };
                let Ok(task) = received else {
                    break;
                };
                if crate::signal::is_stopping() {
                    respond(&ctx.fan, task.fd.raw(), FAN_ALLOW);
                    drop(task);
                    continue;
                }
                process_event(&ctx, task);
            }
        });
        handles.push(handle);
    }
    (tx, handles)
}

pub fn run_event_loop(
    fan: &FanotifyFd,
    tx: SyncSender<EventTask>,
    self_pid: i32,
) -> std::io::Result<()> {
    let mut buffer = [0u8; 65536];
    let mut last_overflow_log: Option<Instant> = None;
    while !crate::signal::is_stopping() {
        if !fan.wait_readable(500)? {
            continue;
        }
        let read = match fan.read_events(&mut buffer) {
            Ok(0) => continue,
            Ok(value) => value,
            Err(error) => return Err(error),
        };
        let events = parse_event_buffer(&buffer[..read]);
        if events.is_empty() && read > 0 {
            crate::log::warn("получен повреждённый буфер событий fanotify");
            continue;
        }
        for event in events {
            handle_raw_event(fan, &tx, self_pid, event, &mut last_overflow_log);
        }
    }
    Ok(())
}

fn handle_raw_event(
    fan: &FanotifyFd,
    tx: &SyncSender<EventTask>,
    self_pid: i32,
    event: RawEvent,
    last_overflow_log: &mut Option<Instant>,
) {
    if is_overflow_event(event.mask) && should_log_overflow(last_overflow_log, Instant::now()) {
        crate::log::warn("очередь событий fanotify переполнена (FAN_Q_OVERFLOW)");
    }
    if !is_permission_event(event.mask) {
        if event.fd >= 0 {
            drop(EventFd::new(event.fd));
        }
        return;
    }
    if event.fd < 0 {
        crate::log::warn("событие fanotify без файлового дескриптора");
        return;
    }
    let task = EventTask {
        fd: EventFd::new(event.fd),
    };
    if event.pid == self_pid {
        respond(fan, task.fd.raw(), FAN_ALLOW);
        drop(task);
        return;
    }
    match tx.try_send(task) {
        Ok(()) => {}
        Err(TrySendError::Full(task)) => {
            if should_log_overflow(last_overflow_log, Instant::now()) {
                crate::log::warn(
                    "очередь обработки событий переполнена, разрешаем открытие (degraded)",
                );
            }
            respond(fan, task.fd.raw(), FAN_ALLOW);
            drop(task);
        }
        Err(TrySendError::Disconnected(task)) => {
            respond(fan, task.fd.raw(), FAN_ALLOW);
            drop(task);
        }
    }
}

fn respond(fan: &FanotifyFd, event_fd: RawFd, response: u32) {
    if let Err(error) = fan.write_response(event_fd, response) {
        crate::log::warn(&format!(
            "не удалось отправить ответ fanotify {response}: {error}"
        ));
    }
}

fn fstat_event(fd: RawFd) -> std::io::Result<FileStat> {
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::fstat(fd, &mut stat) };
    if result != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mode = stat.st_mode & libc::S_IFMT;
    let mtime_ns = (stat.st_mtime as i64)
        .saturating_mul(1_000_000_000)
        .saturating_add(stat.st_mtime_nsec as i64);
    let ctime_ns = (stat.st_ctime as i64)
        .saturating_mul(1_000_000_000)
        .saturating_add(stat.st_ctime_nsec as i64);
    Ok(FileStat {
        key: CacheKey {
            dev: stat.st_dev as u64,
            ino: stat.st_ino as u64,
            mtime_ns,
            ctime_ns,
            size: stat.st_size.max(0) as u64,
        },
        is_regular: mode == libc::S_IFREG,
        size: stat.st_size.max(0) as u64,
    })
}

fn resolve_event_path(fd: RawFd) -> std::io::Result<EventPath> {
    let link = format!("/proc/self/fd/{fd}");
    let target = std::fs::read_link(link)?;
    Ok(classify_event_path(target))
}

fn is_symlink_path(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata.file_type().is_symlink(),
        Err(_) => false,
    }
}

fn quarantine_target_valid(stat: &FileStat, path: &Path) -> bool {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => return false,
    };
    if !metadata.file_type().is_file() {
        return false;
    }
    let mtime_ns = metadata
        .mtime()
        .saturating_mul(1_000_000_000)
        .saturating_add(metadata.mtime_nsec());
    metadata.dev() == stat.key.dev
        && metadata.ino() == stat.key.ino
        && mtime_ns == stat.key.mtime_ns
        && metadata.size() == stat.key.size
}

fn process_event(ctx: &RealtimeContext, task: EventTask) {
    let fd = task.fd.raw();
    let stat = match fstat_event(fd) {
        Ok(stat) => stat,
        Err(error) => {
            crate::log::warn(&format!("fstat события fanotify не удался: {error}"));
            respond(&ctx.fan, fd, FAN_ALLOW);
            return;
        }
    };
    if !stat.is_regular {
        respond(&ctx.fan, fd, FAN_ALLOW);
        return;
    }
    if !file_size_in_range(stat.size, ctx.max_bytes) {
        respond(&ctx.fan, fd, FAN_ALLOW);
        return;
    }
    let event_path = match resolve_event_path(fd) {
        Ok(path) => path,
        Err(error) => {
            crate::log::warn(&format!(
                "не удалось определить путь события fanotify: {error}"
            ));
            respond(&ctx.fan, fd, FAN_ALLOW);
            return;
        }
    };
    if !event_path.unlinked && is_symlink_path(&event_path.path) {
        crate::log::warn(&format!(
            "{}: путь является символической ссылкой, открытие запрещено",
            event_path.path.display()
        ));
        respond(&ctx.fan, fd, FAN_DENY);
        return;
    }
    if !ctx.filters.allows(&event_path.filter_path) {
        respond(&ctx.fan, fd, FAN_ALLOW);
        return;
    }
    let now = Instant::now();
    {
        let mut cache = ctx
            .cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if cache.contains(&stat.key, now) {
            respond(&ctx.fan, fd, FAN_ALLOW);
            return;
        }
    }
    let leader = match ctx.pending.acquire(stat.key) {
        PendingRole::Waiter(slot) => {
            match wait_for_verdict(&slot, PENDING_WAIT_TIMEOUT) {
                Some(verdict) => {
                    if matches!(verdict, ScanVerdict::Infected(_)) {
                        crate::log::warn(&format!(
                            "{}: заражён (результат ожидающего скана), открытие запрещено",
                            event_path.path.display()
                        ));
                    }
                    respond(&ctx.fan, fd, verdict.response());
                }
                None => {
                    crate::log::warn(&format!(
                        "{}: ожидание результата скана превысило {} с, открытие запрещено",
                        event_path.path.display(),
                        PENDING_WAIT_TIMEOUT.as_secs()
                    ));
                    respond(&ctx.fan, fd, FAN_DENY);
                }
            }
            return;
        }
        PendingRole::Leader(leader) => leader,
    };
    let scan_path = PathBuf::from(format!("/proc/self/fd/{fd}"));
    let verdict = local_scan(ctx, &scan_path);
    let response = apply_verdict(ctx, &stat, &event_path, &verdict);
    leader.finish(verdict);
    respond(&ctx.fan, fd, response);
}

fn apply_verdict(
    ctx: &RealtimeContext,
    stat: &FileStat,
    event_path: &EventPath,
    verdict: &ScanVerdict,
) -> u32 {
    let path = &event_path.path;
    match verdict {
        ScanVerdict::Clean => {
            crate::log::info(&format!("{}: чисто", path.display()));
            let mut cache = ctx
                .cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            cache.insert(stat.key, Instant::now());
            FAN_ALLOW
        }
        ScanVerdict::Infected(signature) => {
            crate::log::warn(&format!(
                "{}: обнаружена угроза {signature}",
                path.display()
            ));
            if event_path.unlinked {
                crate::log::warn(&format!(
                    "{}: файл удалён, карантин невозможен; открытие запрещено",
                    path.display()
                ));
                return FAN_DENY;
            }
            if !quarantine_target_valid(stat, path) {
                crate::log::error(&format!(
                    "{}: файл изменился или путь небезопасен после скана ({signature}); карантин отменён, открытие запрещено",
                    path.display()
                ));
                return FAN_DENY;
            }
            let quarantined = quarantine_file(ctx, path, signature);
            if quarantined {
                crate::log::info(&format!(
                    "{}: файл перемещён в карантин ({signature}), открытие запрещено",
                    path.display()
                ));
            } else {
                crate::log::error(&format!(
                    "{}: не удалось переместить в карантин ({signature}), открытие запрещено",
                    path.display()
                ));
            }
            FAN_DENY
        }
        ScanVerdict::Failed(reason) => {
            crate::log::warn(&format!(
                "{}: скан не выполнен ({reason}), открытие разрешено",
                path.display()
            ));
            FAN_ALLOW
        }
    }
}

fn local_scan(ctx: &RealtimeContext, scan_path: &Path) -> ScanVerdict {
    let engine = match ctx.engine.get() {
        Ok(engine) => engine,
        Err(error) => return ScanVerdict::Failed(format!("движок недоступен: {error}")),
    };
    let thread_ref = match engine.thread_ref() {
        Ok(thread_ref) => thread_ref,
        Err(error) => return ScanVerdict::Failed(error.to_string()),
    };
    let result = engine.scan_file_with_config(scan_path, &ctx.scan_config);
    drop(thread_ref);
    match result {
        Ok(result) if result.infected => {
            ScanVerdict::Infected(result.signature.unwrap_or_else(|| String::from("Unknown")))
        }
        Ok(_) => ScanVerdict::Clean,
        Err(error) => ScanVerdict::Failed(error.to_string()),
    }
}

fn quarantine_file(ctx: &RealtimeContext, path: &Path, signature: &str) -> bool {
    let quarantine = Quarantine::new(ctx.config.quarantine_dir.clone());
    match quarantine.add(path, signature) {
        Ok(entry) => {
            crate::log::info(&format!(
                "{}: карантин выполнен локально, id {}",
                path.display(),
                entry.id
            ));
            true
        }
        Err(error) => {
            crate::log::error(&format!(
                "{}: локальный карантин не удался: {error}",
                path.display()
            ));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_key(ino: u64) -> CacheKey {
        CacheKey {
            dev: 1,
            ino,
            mtime_ns: 100,
            ctime_ns: 200,
            size: 10,
        }
    }

    fn unique_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "rustyclam-helper-{name}-{}-{}.bin",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ))
    }

    #[test]
    fn fstat_reports_regular_file() {
        let path = unique_path("fstat");
        std::fs::write(&path, b"12345").unwrap();
        let file = std::fs::File::open(&path).unwrap();
        use std::os::unix::io::AsRawFd;
        let stat = fstat_event(file.as_raw_fd()).unwrap();
        assert!(stat.is_regular);
        assert_eq!(stat.size, 5);
        assert_eq!(stat.key.size, 5);
        assert_ne!(stat.key.ctime_ns, 0);
        drop(file);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn event_path_resolves_current_fd() {
        let path = unique_path("path");
        std::fs::write(&path, b"abc").unwrap();
        let file = std::fs::File::open(&path).unwrap();
        use std::os::unix::io::AsRawFd;
        let resolved = resolve_event_path(file.as_raw_fd()).unwrap();
        assert!(!resolved.unlinked);
        assert_eq!(
            std::fs::canonicalize(&resolved.path).unwrap(),
            std::fs::canonicalize(&path).unwrap()
        );
        assert_eq!(resolved.filter_path, resolved.path);
        drop(file);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn pending_duplicates_wait_for_leader_verdict() {
        let scans = PendingScans::new();
        let key = test_key(1);
        let PendingRole::Leader(leader) = scans.acquire(key) else {
            panic!("expected leader");
        };
        let PendingRole::Waiter(slot) = scans.acquire(key) else {
            panic!("expected waiter");
        };
        let waiter = std::thread::spawn(move || wait_for_verdict(&slot, Duration::from_secs(2)));
        std::thread::sleep(Duration::from_millis(50));
        leader.finish(ScanVerdict::Infected(String::from("Test.Virus")));
        let verdict = waiter.join().unwrap().unwrap();
        assert_eq!(verdict, ScanVerdict::Infected(String::from("Test.Virus")));
        assert_eq!(scans.len(), 0);
        assert!(matches!(scans.acquire(key), PendingRole::Leader(_)));
    }

    #[test]
    fn pending_waiter_times_out_and_leader_drop_cleans_map() {
        let scans = PendingScans::new();
        let key = test_key(2);
        let PendingRole::Leader(leader) = scans.acquire(key) else {
            panic!("expected leader");
        };
        let PendingRole::Waiter(slot) = scans.acquire(key) else {
            panic!("expected waiter");
        };
        assert_eq!(wait_for_verdict(&slot, Duration::from_millis(50)), None);
        drop(leader);
        assert_eq!(scans.len(), 0);
        assert!(matches!(
            wait_for_verdict(&slot, Duration::from_millis(10)),
            Some(ScanVerdict::Failed(_))
        ));
    }

    #[test]
    fn overflow_logging_is_throttled() {
        let mut last = None;
        let now = Instant::now();
        assert!(should_log_overflow(&mut last, now));
        assert_eq!(last, Some(now));
        assert!(!should_log_overflow(
            &mut last,
            now + Duration::from_secs(5)
        ));
        assert!(should_log_overflow(
            &mut last,
            now + Duration::from_secs(10)
        ));
        assert_eq!(last, Some(now + Duration::from_secs(10)));
    }

    #[test]
    fn overflow_event_allows_and_keeps_loop_alive() {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-helper-overflow-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let fan = match FanotifyFd::init() {
            Ok(fan) => fan,
            Err(_) => {
                let _ = std::fs::remove_dir_all(&dir);
                return;
            }
        };
        let (tx, rx) = sync_channel::<EventTask>(1);
        let mut last = None;
        let event = RawEvent {
            len: 24,
            mask: crate::fanotify::FAN_Q_OVERFLOW,
            fd: -1,
            pid: 0,
        };
        handle_raw_event(&fan, &tx, 0, event, &mut last);
        let again = RawEvent {
            len: 24,
            mask: crate::fanotify::FAN_Q_OVERFLOW,
            fd: -1,
            pid: 0,
        };
        handle_raw_event(&fan, &tx, 0, again, &mut last);
        assert!(last.is_some());
        drop(tx);
        assert!(rx.try_recv().is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn verdict_response_matches_security_policy() {
        assert_eq!(ScanVerdict::Clean.response(), FAN_ALLOW);
        assert_eq!(
            ScanVerdict::Infected(String::from("Sig")).response(),
            FAN_DENY
        );
        assert_eq!(
            ScanVerdict::Failed(String::from("err")).response(),
            FAN_ALLOW
        );
    }
}
