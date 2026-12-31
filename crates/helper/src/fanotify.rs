use crate::filter::PathFilters;
use std::collections::HashSet;
use std::ffi::{CString, OsString};
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::io::RawFd;
use std::path::{Path, PathBuf};

pub const FAN_CLOEXEC: libc::c_uint = 0x0000_0001;
pub const FAN_NONBLOCK: libc::c_uint = 0x0000_0002;
pub const FAN_CLASS_CONTENT: libc::c_uint = 0x0000_0004;
pub const FAN_UNLIMITED_QUEUE: libc::c_uint = 0x0000_0010;
pub const FAN_UNLIMITED_MARKS: libc::c_uint = 0x0000_0020;

pub const FAN_Q_OVERFLOW: u64 = 0x0000_4000;
pub const FAN_OPEN_PERM: u64 = 0x0001_0000;
pub const FAN_OPEN_EXEC_PERM: u64 = 0x0004_0000;
pub const FAN_EVENT_ON_CHILD: u64 = 0x0800_0000;

pub const FAN_MARK_ADD: libc::c_uint = 0x0000_0001;
pub const FAN_MARK_DONT_FOLLOW: libc::c_uint = 0x0000_0004;
pub const FAN_MARK_ONLYDIR: libc::c_uint = 0x0000_0008;
pub const FAN_MARK_MOUNT: libc::c_uint = 0x0000_0010;

pub const FAN_ALLOW: u32 = 0x01;
pub const FAN_DENY: u32 = 0x02;
#[cfg(test)]
pub const FAN_NOFD: RawFd = -1;

pub const PERMISSION_MASK: u64 = FAN_OPEN_PERM | FAN_OPEN_EXEC_PERM;
pub const WATCH_MASK: u64 = FAN_OPEN_PERM | FAN_OPEN_EXEC_PERM;

const INIT_FLAGS: libc::c_uint =
    FAN_CLOEXEC | FAN_NONBLOCK | FAN_CLASS_CONTENT | FAN_UNLIMITED_QUEUE | FAN_UNLIMITED_MARKS;
const EVENT_F_FLAGS: libc::c_uint = (libc::O_RDONLY | libc::O_LARGEFILE) as libc::c_uint;

pub const EVENT_METADATA_LEN: usize = 24;
pub const RESPONSE_LEN: usize = 8;

unsafe extern "C" {
    fn fanotify_init(flags: libc::c_uint, event_f_flags: libc::c_uint) -> libc::c_int;
    fn fanotify_mark(
        fanotify_fd: libc::c_int,
        flags: libc::c_uint,
        mask: u64,
        dirfd: libc::c_int,
        pathname: *const libc::c_char,
    ) -> libc::c_int;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawEvent {
    pub len: u32,
    pub mask: u64,
    pub fd: RawFd,
    pub pid: i32,
}

pub fn parse_event_buffer(buffer: &[u8]) -> Vec<RawEvent> {
    let mut events = Vec::new();
    let mut offset = 0usize;
    while offset + EVENT_METADATA_LEN <= buffer.len() {
        let slice = &buffer[offset..];
        let event_len = u32::from_ne_bytes([slice[0], slice[1], slice[2], slice[3]]) as usize;
        let metadata_len = u16::from_ne_bytes([slice[6], slice[7]]) as usize;
        if event_len < EVENT_METADATA_LEN
            || metadata_len < EVENT_METADATA_LEN
            || metadata_len > event_len
            || offset + event_len > buffer.len()
        {
            break;
        }
        let mask = u64::from_ne_bytes([
            slice[8], slice[9], slice[10], slice[11], slice[12], slice[13], slice[14], slice[15],
        ]);
        let fd = i32::from_ne_bytes([slice[16], slice[17], slice[18], slice[19]]);
        let pid = i32::from_ne_bytes([slice[20], slice[21], slice[22], slice[23]]);
        events.push(RawEvent {
            len: event_len as u32,
            mask,
            fd,
            pid,
        });
        offset += event_len;
    }
    events
}

pub fn encode_response(fd: RawFd, response: u32) -> [u8; RESPONSE_LEN] {
    let mut bytes = [0u8; RESPONSE_LEN];
    bytes[0..4].copy_from_slice(&fd.to_ne_bytes());
    bytes[4..8].copy_from_slice(&response.to_ne_bytes());
    bytes
}

pub fn is_permission_event(mask: u64) -> bool {
    mask & PERMISSION_MASK != 0
}

pub fn is_overflow_event(mask: u64) -> bool {
    mask & FAN_Q_OVERFLOW != 0
}

pub struct FanotifyFd {
    fd: RawFd,
}

unsafe impl Send for FanotifyFd {}
unsafe impl Sync for FanotifyFd {}

impl FanotifyFd {
    pub fn init() -> io::Result<Self> {
        let fd = unsafe { fanotify_init(INIT_FLAGS, EVENT_F_FLAGS) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(FanotifyFd { fd })
    }

    pub fn mark_mount(&self, path: &Path) -> io::Result<()> {
        self.mark(path, FAN_MARK_ADD | FAN_MARK_MOUNT, WATCH_MASK)
    }

    pub fn mark_inode_dir(&self, path: &Path) -> io::Result<()> {
        self.mark(
            path,
            FAN_MARK_ADD | FAN_MARK_ONLYDIR | FAN_MARK_DONT_FOLLOW,
            WATCH_MASK | FAN_EVENT_ON_CHILD,
        )
    }

    fn mark(&self, path: &Path, flags: libc::c_uint, mask: u64) -> io::Result<()> {
        let c_path = CString::new(path.as_os_str().as_bytes())
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let result =
            unsafe { fanotify_mark(self.fd, flags, mask, libc::AT_FDCWD, c_path.as_ptr()) };
        if result < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub fn write_response(&self, event_fd: RawFd, response: u32) -> io::Result<()> {
        let bytes = encode_response(event_fd, response);
        loop {
            let written =
                unsafe { libc::write(self.fd, bytes.as_ptr().cast::<libc::c_void>(), bytes.len()) };
            if written < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            if written as usize != bytes.len() {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "неполная запись ответа fanotify",
                ));
            }
            return Ok(());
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
                "fanotify fd сообщает об ошибке",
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

impl Drop for FanotifyFd {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                libc::close(self.fd);
            }
        }
    }
}

pub struct EventFd {
    fd: RawFd,
}

impl EventFd {
    pub fn new(fd: RawFd) -> Self {
        EventFd { fd }
    }

    pub fn raw(&self) -> RawFd {
        self.fd
    }
}

impl Drop for EventFd {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                libc::close(self.fd);
            }
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MarkSummary {
    pub mount_marks: usize,
    pub inode_dirs: usize,
    pub failed_watch_paths: usize,
    pub inode_watch_paths: Vec<PathBuf>,
}

pub fn parse_mount_point(path: &Path, mountinfo: &str) -> PathBuf {
    let mut best = PathBuf::from("/");
    let mut best_components = 1usize;
    for line in mountinfo.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let Some(mount_field) = fields.get(4) else {
            continue;
        };
        let mount_point = PathBuf::from(OsString::from_vec(unescape_mount_path(mount_field)));
        if !path.starts_with(&mount_point) {
            continue;
        }
        let count = mount_point.components().count();
        if count > best_components {
            best = mount_point;
            best_components = count;
        }
    }
    best
}

pub fn find_mount_point(path: &Path) -> PathBuf {
    match std::fs::read_to_string("/proc/self/mountinfo") {
        Ok(content) => parse_mount_point(path, &content),
        Err(_) => PathBuf::from("/"),
    }
}

fn unescape_mount_path(raw: &str) -> Vec<u8> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'\\' && index + 3 < bytes.len() {
            let octets = &bytes[index + 1..index + 4];
            if octets.iter().all(|byte| (b'0'..=b'7').contains(byte)) {
                let value =
                    ((octets[0] - b'0') << 6) + ((octets[1] - b'0') << 3) + (octets[2] - b'0');
                out.push(value);
                index += 4;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    out
}

pub fn mark_watch_paths(
    fan: &FanotifyFd,
    watch_paths: &[PathBuf],
    filters: &PathFilters,
) -> MarkSummary {
    let mut summary = MarkSummary::default();
    let mut marked_mounts: HashSet<PathBuf> = HashSet::new();
    for watch_path in watch_paths {
        match std::fs::symlink_metadata(watch_path) {
            Ok(metadata) if metadata.file_type().is_dir() => {}
            Ok(_) => {
                crate::log::warn(&format!(
                    "fanotify: путь наблюдения {} не является каталогом",
                    watch_path.display()
                ));
                summary.failed_watch_paths += 1;
                continue;
            }
            Err(error) => {
                crate::log::warn(&format!(
                    "fanotify: каталог наблюдения {} недоступен: {error}",
                    watch_path.display()
                ));
                summary.failed_watch_paths += 1;
                continue;
            }
        }
        let mount_point = find_mount_point(watch_path);
        let can_mark_mount =
            mount_point.as_path() == watch_path.as_path() || watch_path.as_path() == Path::new("/");
        if can_mark_mount {
            if marked_mounts.contains(&mount_point) {
                crate::log::info(&format!(
                    "fanotify: {} покрыт уже установленным mount-марком {}",
                    watch_path.display(),
                    mount_point.display()
                ));
                continue;
            }
            match fan.mark_mount(&mount_point) {
                Ok(()) => {
                    marked_mounts.insert(mount_point.clone());
                    summary.mount_marks += 1;
                    crate::log::info(&format!(
                        "fanotify: mount-марк установлен на {} (покрывает {})",
                        mount_point.display(),
                        watch_path.display()
                    ));
                    continue;
                }
                Err(error) => {
                    crate::log::warn(&format!(
                        "fanotify: mount-марк {} для {} не установлен ({error}), переходим к рекурсивным inode-маркам",
                        mount_point.display(),
                        watch_path.display()
                    ));
                }
            }
        }
        match mark_inode_tree(fan, watch_path, filters) {
            Ok(count) => {
                summary.inode_dirs += count;
                summary.inode_watch_paths.push(watch_path.clone());
            }
            Err(error) => {
                crate::log::warn(&format!(
                    "fanotify: не удалось установить inode-марки в {}: {error}",
                    watch_path.display()
                ));
                summary.failed_watch_paths += 1;
            }
        }
    }
    summary
}

fn mark_inode_tree(
    fan: &FanotifyFd,
    watch_path: &Path,
    filters: &PathFilters,
) -> io::Result<usize> {
    let mut marked = 0usize;
    let mut last_error: Option<io::Error> = None;
    let walker = walkdir::WalkDir::new(watch_path)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            if entry.file_type().is_symlink() {
                return false;
            }
            !filters.is_excluded_or_internal(entry.path())
        });
    for entry in walker {
        match entry {
            Ok(entry) => {
                if !entry.file_type().is_dir() {
                    continue;
                }
                match fan.mark_inode_dir(entry.path()) {
                    Ok(()) => marked += 1,
                    Err(error) => {
                        if last_error.is_none() {
                            crate::log::warn(&format!(
                                "не удалось установить марк на {}: {error}",
                                entry.path().display()
                            ));
                        }
                        last_error = Some(error);
                    }
                }
            }
            Err(error) => {
                crate::log::warn(&format!(
                    "ошибка обхода {} при установке марков: {error}",
                    watch_path.display()
                ));
            }
        }
    }
    if marked == 0 {
        if let Some(error) = last_error {
            return Err(error);
        }
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("не удалось установить марки в {}", watch_path.display()),
        ));
    }
    Ok(marked)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_event(event_len: u32, mask: u64, fd: i32, pid: i32) -> Vec<u8> {
        let mut bytes = vec![0u8; event_len as usize];
        bytes[0..4].copy_from_slice(&event_len.to_ne_bytes());
        bytes[4] = 3;
        bytes[6..8].copy_from_slice(&(EVENT_METADATA_LEN as u16).to_ne_bytes());
        bytes[8..16].copy_from_slice(&mask.to_ne_bytes());
        bytes[16..20].copy_from_slice(&fd.to_ne_bytes());
        bytes[20..24].copy_from_slice(&pid.to_ne_bytes());
        bytes
    }

    #[test]
    fn metadata_layout_matches_kernel() {
        assert_eq!(EVENT_METADATA_LEN, 24);
        assert_eq!(RESPONSE_LEN, 8);
        assert_eq!(FAN_ALLOW, 1);
        assert_eq!(FAN_DENY, 2);
    }

    #[test]
    fn parses_multiple_events() {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&build_event(24, FAN_OPEN_PERM, 5, 100));
        buffer.extend_from_slice(&build_event(32, 0, FAN_NOFD, 101));
        let events = parse_event_buffer(&buffer);
        assert_eq!(events.len(), 2);
        assert_eq!(
            events[0],
            RawEvent {
                len: 24,
                mask: FAN_OPEN_PERM,
                fd: 5,
                pid: 100
            }
        );
        assert_eq!(events[1].fd, FAN_NOFD);
        assert!(!is_permission_event(events[1].mask));
        assert!(is_permission_event(events[0].mask));
    }

    #[test]
    fn stops_on_truncated_buffer() {
        let mut buffer = build_event(24, FAN_OPEN_PERM, 5, 100);
        buffer.extend_from_slice(&build_event(24, FAN_OPEN_PERM, 6, 101)[..10]);
        let events = parse_event_buffer(&buffer);
        assert_eq!(events.len(), 1);
        assert!(parse_event_buffer(&[0u8; 10]).is_empty());
    }

    #[test]
    fn encodes_response() {
        let bytes = encode_response(7, FAN_DENY);
        assert_eq!(
            i32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            7
        );
        assert_eq!(
            u32::from_ne_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
            FAN_DENY
        );
    }

    #[test]
    fn permission_and_overflow_helpers() {
        assert!(is_permission_event(FAN_OPEN_PERM));
        assert!(is_permission_event(FAN_OPEN_EXEC_PERM));
        assert!(!is_permission_event(0));
        assert!(is_overflow_event(FAN_Q_OVERFLOW));
    }

    #[test]
    fn mount_point_uses_longest_prefix() {
        let sample = "1 0 8:1 / / rw - ext4 /dev/sda1 rw\n\
                      2 1 0:5 / /tmp rw - tmpfs tmpfs rw\n\
                      3 1 0:6 / /home rw - ext4 /dev/sda2 rw\n\
                      4 1 0:7 / /home/user/mnt rw - ext4 /dev/sda3 rw\n";
        assert_eq!(
            parse_mount_point(Path::new("/home/user/file"), sample),
            PathBuf::from("/home")
        );
        assert_eq!(
            parse_mount_point(Path::new("/home/user/mnt/x"), sample),
            PathBuf::from("/home/user/mnt")
        );
        assert_eq!(
            parse_mount_point(Path::new("/tmp/x"), sample),
            PathBuf::from("/tmp")
        );
        assert_eq!(
            parse_mount_point(Path::new("/var/tmp/x"), sample),
            PathBuf::from("/")
        );
        assert_eq!(
            parse_mount_point(Path::new("/home2/x"), sample),
            PathBuf::from("/")
        );
    }

    #[test]
    fn mount_path_unescapes_octal() {
        let sample = "1 0 8:1 / /mnt/my\\040disk rw - ext4 /dev/sda1 rw\n";
        assert_eq!(
            parse_mount_point(Path::new("/mnt/my disk/file"), sample),
            PathBuf::from("/mnt/my disk")
        );
    }

    #[test]
    #[ignore = "требует root/CAP_SYS_ADMIN для fanotify_init и fanotify_mark"]
    fn fanotify_delivers_open_perm_for_child_file() {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-helper-fanotify-root-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("payload.bin");
        std::fs::write(&file, b"hello").unwrap();
        let fan = FanotifyFd::init().unwrap();
        fan.mark_inode_dir(&dir).unwrap();
        let mut child = std::process::Command::new("/bin/cat")
            .arg(&file)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(fan.wait_readable(5000).unwrap());
        let mut buffer = [0u8; 4096];
        let read = fan.read_events(&mut buffer).unwrap();
        let events = parse_event_buffer(&buffer[..read]);
        assert!(!events.is_empty());
        let event = events
            .iter()
            .find(|event| is_permission_event(event.mask))
            .unwrap();
        assert!(event.fd >= 0);
        fan.write_response(event.fd, FAN_ALLOW).unwrap();
        unsafe {
            libc::close(event.fd);
        }
        let status = child.wait().unwrap();
        assert!(status.success());
        drop(fan);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
