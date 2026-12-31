use crate::fanotify::FanotifyFd;
use crate::filter::PathFilters;
use crate::realtime::should_log_overflow;
use std::collections::HashMap;
use std::ffi::{CString, OsString};
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::io::RawFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

const EVENT_HEADER_LEN: usize = 16;
const WATCH_MASK: u32 = libc::IN_CREATE
    | libc::IN_MOVED_TO
    | libc::IN_DELETE_SELF
    | libc::IN_MOVE_SELF
    | libc::IN_ONLYDIR
    | libc::IN_EXCL_UNLINK;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InotifyEvent {
    pub wd: i32,
    pub mask: u32,
    pub cookie: u32,
    pub name: OsString,
}

pub struct InotifyFd {
    fd: RawFd,
}

impl InotifyFd {
    pub fn init() -> io::Result<Self> {
        let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(InotifyFd { fd })
    }

    pub fn add_watch(&self, path: &Path) -> io::Result<i32> {
        let c_path = CString::new(path.as_os_str().as_bytes())
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let wd = unsafe { libc::inotify_add_watch(self.fd, c_path.as_ptr(), WATCH_MASK) };
        if wd < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(wd)
        }
    }

    pub fn wait_readable(&self, timeout_ms: i32) -> io::Result<bool> {
        let mut poll_fd = libc::pollfd {
            fd: self.fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let result = unsafe { libc::poll(&mut poll_fd, 1, timeout_ms) };
        if result < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                return Ok(false);
            }
            return Err(error);
        }
        if result == 0 {
            return Ok(false);
        }
        if poll_fd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "inotify fd сообщает об ошибке",
            ));
        }
        Ok(poll_fd.revents & libc::POLLIN != 0)
    }

    pub fn read_events(&self, buffer: &mut [u8]) -> io::Result<usize> {
        let result = unsafe {
            libc::read(
                self.fd,
                buffer.as_mut_ptr().cast::<libc::c_void>(),
                buffer.len(),
            )
        };
        if result < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted
                || error.kind() == io::ErrorKind::WouldBlock
            {
                return Ok(0);
            }
            return Err(error);
        }
        Ok(result as usize)
    }
}

impl Drop for InotifyFd {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                libc::close(self.fd);
            }
        }
    }
}

pub fn parse_inotify_events(buffer: &[u8]) -> Vec<InotifyEvent> {
    let mut events = Vec::new();
    let mut offset = 0usize;
    while offset + EVENT_HEADER_LEN <= buffer.len() {
        let slice = &buffer[offset..];
        let wd = i32::from_ne_bytes([slice[0], slice[1], slice[2], slice[3]]);
        let mask = u32::from_ne_bytes([slice[4], slice[5], slice[6], slice[7]]);
        let cookie = u32::from_ne_bytes([slice[8], slice[9], slice[10], slice[11]]);
        let name_len = u32::from_ne_bytes([slice[12], slice[13], slice[14], slice[15]]) as usize;
        let total = EVENT_HEADER_LEN + name_len;
        if offset + total > buffer.len() {
            break;
        }
        let name_slice = &buffer[offset + EVENT_HEADER_LEN..offset + total];
        let name_end = name_slice
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(name_slice.len());
        let name = OsString::from_vec(name_slice[..name_end].to_vec());
        events.push(InotifyEvent {
            wd,
            mask,
            cookie,
            name,
        });
        offset += total;
    }
    events
}

pub struct WatchSet {
    inotify: InotifyFd,
    watches: HashMap<i32, PathBuf>,
    roots: Vec<PathBuf>,
    filters: PathFilters,
}

impl WatchSet {
    pub fn new(roots: Vec<PathBuf>, filters: PathFilters) -> io::Result<Self> {
        Ok(WatchSet {
            inotify: InotifyFd::init()?,
            watches: HashMap::new(),
            roots,
            filters,
        })
    }

    pub fn watch_tree<F>(&mut self, root: &Path, mark: &mut F) -> usize
    where
        F: FnMut(&Path) -> io::Result<()>,
    {
        let mut watched = 0usize;
        let walker = walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                if entry.depth() == 0 {
                    return true;
                }
                if entry.file_type().is_symlink() {
                    return false;
                }
                !self.filters.is_excluded_or_internal(entry.path())
            });
        for entry in walker {
            let Ok(entry) = entry else {
                continue;
            };
            if !entry.file_type().is_dir() {
                continue;
            }
            let path = entry.path();
            match self.inotify.add_watch(path) {
                Ok(wd) => {
                    self.watches.insert(wd, path.to_path_buf());
                    watched += 1;
                }
                Err(error) => {
                    crate::log::warn(&format!(
                        "inotify: не удалось добавить наблюдение за {}: {error}",
                        path.display()
                    ));
                }
            }
            if let Err(error) = mark(path) {
                crate::log::warn(&format!(
                    "fanotify: не удалось установить inode-марк на {}: {error}",
                    path.display()
                ));
            }
        }
        watched
    }

    pub fn watch_roots<F>(&mut self, mark: &mut F) -> usize
    where
        F: FnMut(&Path) -> io::Result<()>,
    {
        let roots = self.roots.clone();
        let mut total = 0usize;
        for root in &roots {
            total += self.watch_tree(root, mark);
        }
        total
    }

    pub fn handle_events<F>(
        &mut self,
        events: &[InotifyEvent],
        mark: &mut F,
        last_overflow_log: &mut Option<Instant>,
    ) where
        F: FnMut(&Path) -> io::Result<()>,
    {
        let mut overflowed = false;
        for event in events {
            if event.mask & libc::IN_Q_OVERFLOW != 0 {
                overflowed = true;
                continue;
            }
            if event.mask & (libc::IN_IGNORED | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF) != 0 {
                self.watches.remove(&event.wd);
                if event.mask & (libc::IN_DELETE_SELF | libc::IN_MOVE_SELF) != 0 {
                    continue;
                }
            }
            if event.mask & (libc::IN_CREATE | libc::IN_MOVED_TO) == 0
                || event.mask & libc::IN_ISDIR == 0
            {
                continue;
            }
            let Some(parent) = self.watches.get(&event.wd).cloned() else {
                continue;
            };
            if event.name.is_empty() {
                continue;
            }
            let child = parent.join(&event.name);
            if self.filters.is_excluded_or_internal(&child) {
                continue;
            }
            let metadata = match std::fs::symlink_metadata(&child) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            if metadata.file_type().is_symlink() || !metadata.file_type().is_dir() {
                continue;
            }
            self.watch_tree(&child, mark);
        }
        if overflowed && should_log_overflow(last_overflow_log, Instant::now()) {
            crate::log::warn(
                "очередь событий inotify переполнена, пересканируем каталоги для inode-марок",
            );
            let roots = self.roots.clone();
            for root in &roots {
                self.watch_tree(root, mark);
            }
        }
    }
}

pub struct InodeWatcher {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl InodeWatcher {
    pub fn start(
        fan: Arc<FanotifyFd>,
        watch_paths: Vec<PathBuf>,
        filters: PathFilters,
    ) -> io::Result<Self> {
        let mut set = WatchSet::new(watch_paths, filters)?;
        let mut mark = |path: &Path| fan.mark_inode_dir(path);
        set.watch_roots(&mut mark);
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let handle = std::thread::spawn(move || {
            let mut buffer = vec![0u8; 16384];
            let mut last_overflow_log: Option<Instant> = None;
            while !thread_stop.load(Ordering::SeqCst) && !crate::signal::is_stopping() {
                match set.inotify.wait_readable(250) {
                    Ok(false) => continue,
                    Ok(true) => {}
                    Err(error) => {
                        crate::log::warn(&format!("inotify: ошибка ожидания событий: {error}"));
                        break;
                    }
                }
                let read = match set.inotify.read_events(&mut buffer) {
                    Ok(0) => continue,
                    Ok(value) => value,
                    Err(error) => {
                        crate::log::warn(&format!("inotify: ошибка чтения событий: {error}"));
                        break;
                    }
                };
                let events = parse_inotify_events(&buffer[..read]);
                let mut mark = |path: &Path| fan.mark_inode_dir(path);
                set.handle_events(&events, &mut mark, &mut last_overflow_log);
            }
        });
        Ok(InodeWatcher {
            stop,
            handle: Some(handle),
        })
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for InodeWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-helper-inotify-{}-{}-{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn build_event(wd: i32, mask: u32, cookie: u32, name: &[u8]) -> Vec<u8> {
        let padded = name.len().div_ceil(4) * 4;
        let mut bytes = vec![0u8; EVENT_HEADER_LEN + padded];
        bytes[0..4].copy_from_slice(&wd.to_ne_bytes());
        bytes[4..8].copy_from_slice(&mask.to_ne_bytes());
        bytes[8..12].copy_from_slice(&cookie.to_ne_bytes());
        bytes[12..16].copy_from_slice(&(padded as u32).to_ne_bytes());
        bytes[16..16 + name.len()].copy_from_slice(name);
        bytes
    }

    #[test]
    fn parses_inotify_events_with_padded_names() {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&build_event(1, libc::IN_CREATE, 0, b"dir"));
        buffer.extend_from_slice(&build_event(2, libc::IN_Q_OVERFLOW, 0, b""));
        let events = parse_inotify_events(&buffer);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].wd, 1);
        assert_eq!(events[0].name, OsString::from("dir"));
        assert_eq!(events[1].wd, 2);
        assert_eq!(events[1].mask, libc::IN_Q_OVERFLOW);
    }

    #[test]
    fn new_directories_get_inode_marks_and_watches() {
        let root = temp_dir("new-dir");
        let initial = root.join("initial");
        std::fs::create_dir_all(&initial).unwrap();
        let filters = PathFilters::new(
            &crate::config::HelperConfig::default(),
            Path::new("/run/rustyclam"),
        );
        let mut set = WatchSet::new(vec![root.clone()], filters).unwrap();
        let marked = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
        let mut mark = |path: &Path| {
            marked.lock().unwrap().push(path.to_path_buf());
            Ok(())
        };
        set.watch_roots(&mut mark);
        assert!(marked.lock().unwrap().contains(&initial));

        let nested = root.join("new").join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        let deadline = Instant::now() + std::time::Duration::from_secs(2);
        let mut overflow = None;
        let mut events = Vec::new();
        while Instant::now() < deadline {
            let mut buffer = [0u8; 4096];
            if let Ok(read) = set.inotify.read_events(&mut buffer)
                && read > 0
            {
                events.extend(parse_inotify_events(&buffer[..read]));
                set.handle_events(&events, &mut mark, &mut overflow);
                events.clear();
                if marked.lock().unwrap().contains(&nested) {
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(marked.lock().unwrap().contains(&root.join("new")));
        assert!(marked.lock().unwrap().contains(&nested));
        assert!(set.watches.values().any(|path| path == &root.join("new")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn excluded_new_directory_is_skipped() {
        let root = temp_dir("excluded");
        let mut config = crate::config::HelperConfig::default();
        config.exclude_paths.push(root.join("skip"));
        let filters = PathFilters::new(&config, Path::new("/run/rustyclam"));
        let mut set = WatchSet::new(vec![root.clone()], filters).unwrap();
        let marked = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
        let mut mark = |path: &Path| {
            marked.lock().unwrap().push(path.to_path_buf());
            Ok(())
        };
        set.watch_roots(&mut mark);
        std::fs::create_dir_all(root.join("skip").join("child")).unwrap();
        let mut events = Vec::new();
        let deadline = Instant::now() + std::time::Duration::from_millis(300);
        while Instant::now() < deadline {
            let mut buffer = [0u8; 4096];
            if let Ok(read) = set.inotify.read_events(&mut buffer)
                && read > 0
            {
                events.extend(parse_inotify_events(&buffer[..read]));
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let mut overflow = None;
        set.handle_events(&events, &mut mark, &mut overflow);
        assert!(!marked.lock().unwrap().contains(&root.join("skip")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn overflow_resync_is_throttled() {
        let root = temp_dir("overflow");
        let filters = PathFilters::new(
            &crate::config::HelperConfig::default(),
            Path::new("/run/rustyclam"),
        );
        let mut set = WatchSet::new(vec![root.clone()], filters).unwrap();
        let mut mark = |_path: &Path| Ok(());
        set.watch_roots(&mut mark);
        let overflow_event = InotifyEvent {
            wd: -1,
            mask: libc::IN_Q_OVERFLOW,
            cookie: 0,
            name: OsString::new(),
        };
        let mut last = Some(Instant::now());
        let events_seen = Arc::new(Mutex::new(0usize));
        let counter = events_seen.clone();
        let mut counting_mark = |path: &Path| {
            if path == root {
                *counter.lock().unwrap() += 1;
            }
            Ok(())
        };
        set.handle_events(
            std::slice::from_ref(&overflow_event),
            &mut counting_mark,
            &mut last,
        );
        assert_eq!(*events_seen.lock().unwrap(), 0);
        last = None;
        set.handle_events(
            std::slice::from_ref(&overflow_event),
            &mut counting_mark,
            &mut last,
        );
        assert_eq!(*events_seen.lock().unwrap(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
