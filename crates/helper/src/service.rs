use crate::config::HelperConfig;
use crate::engine::EngineProvider;
use rustyclam_core::{ScanConfig, ScanEvent, scan_with_engine_parallel};
use rustyclam_protocol::helper::{HelperMessage, HelperRequest, PrivilegedScanScope};
use rustyclam_protocol::types::FULL_SCAN_EXCLUDE_PATHS;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const SOCKET_NAME: &str = "helper.sock";
const MAX_REQUEST_BYTES: u64 = 64 * 1024;
const MAX_CONNECTIONS: usize = 16;

struct ActiveScan {
    id: String,
    cancel: Arc<AtomicBool>,
}

struct ScanService {
    config: HelperConfig,
    runtime_dir: PathBuf,
    engine: Arc<EngineProvider>,
    active: Mutex<Option<ActiveScan>>,
}

pub struct SocketGuard {
    path: PathBuf,
}

impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub fn socket_path(runtime_dir: &Path) -> PathBuf {
    std::env::var_os("RUSTYCLAM_HELPER_SOCKET")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| runtime_dir.join(SOCKET_NAME))
}

pub fn spawn(
    config: HelperConfig,
    runtime_dir: PathBuf,
    engine: Arc<EngineProvider>,
) -> std::io::Result<SocketGuard> {
    let path = socket_path(&runtime_dir);
    if let Some(parent) = path.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        return Err(error);
    }
    match std::fs::symlink_metadata(&path) {
        Ok(metadata) => {
            if !metadata.file_type().is_socket() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!("путь IPC помощника {} занят не сокетом", path.display()),
                ));
            }
            std::fs::remove_file(&path)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = UnixListener::bind(&path)?;
    // Сокет доступен локальным пользователям: помощник принимает только
    // ограниченный набор запросов и сам проверяет uid через SO_PEERCRED.
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666))?;
    let service = Arc::new(ScanService {
        config,
        runtime_dir,
        engine,
        active: Mutex::new(None),
    });
    let connections = Arc::new(AtomicUsize::new(0));
    std::thread::Builder::new()
        .name(String::from("rustyclam-helper-ipc"))
        .spawn(move || {
            for incoming in listener.incoming() {
                let Ok(stream) = incoming else {
                    continue;
                };
                if connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                    connections.fetch_sub(1, Ordering::SeqCst);
                    let mut writer = &stream;
                    let _ = write_message(
                        &mut writer,
                        &HelperMessage::Error {
                            message: String::from("too many helper connections"),
                        },
                    );
                    continue;
                }
                let service = service.clone();
                let connections = connections.clone();
                let _ = std::thread::Builder::new()
                    .name(String::from("rustyclam-helper-ipc-conn"))
                    .spawn(move || {
                        handle_connection(&service, stream);
                        connections.fetch_sub(1, Ordering::SeqCst);
                    });
            }
        })?;
    Ok(SocketGuard { path })
}

fn write_message(writer: &mut impl Write, message: &HelperMessage) -> std::io::Result<()> {
    let mut payload = serde_json::to_vec(message)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    payload.push(b'\n');
    writer.write_all(&payload)?;
    writer.flush()
}

fn peer_uid(stream: &UnixStream) -> std::io::Result<u32> {
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast::<libc::c_void>(),
            &mut len,
        )
    };
    if result != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(cred.uid)
}

fn home_for_uid(uid: u32) -> Result<PathBuf, String> {
    let mut size = 16 * 1024usize;
    for _ in 0..4 {
        let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
        let mut buffer = vec![0u8; size];
        let mut result: *mut libc::passwd = std::ptr::null_mut();
        let code = unsafe {
            libc::getpwuid_r(
                uid,
                &mut pwd,
                buffer.as_mut_ptr().cast::<libc::c_char>(),
                buffer.len(),
                &mut result,
            )
        };
        if code == libc::ERANGE {
            size *= 2;
            continue;
        }
        if code != 0 || result.is_null() || pwd.pw_dir.is_null() {
            return Err(format!("не удалось определить домашний каталог uid {uid}"));
        }
        let bytes = unsafe { std::ffi::CStr::from_ptr(pwd.pw_dir) }
            .to_bytes()
            .to_vec();
        let path = PathBuf::from(std::ffi::OsString::from_vec(bytes));
        if !path.is_absolute() {
            return Err(format!(
                "домашний каталог uid {uid} не является абсолютным путём"
            ));
        }
        return Ok(path);
    }
    Err(format!("не удалось определить домашний каталог uid {uid}"))
}

fn resolve_target(uid: u32, scope: PrivilegedScanScope) -> Result<PathBuf, String> {
    match scope {
        PrivilegedScanScope::Home => {
            let home = home_for_uid(uid)?;
            if !home.is_dir() {
                return Err(format!("домашний каталог {} недоступен", home.display()));
            }
            Ok(home)
        }
        PrivilegedScanScope::System => Ok(PathBuf::from("/")),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_scan_config(
    config: &HelperConfig,
    runtime_dir: &Path,
    user_excludes: &[PathBuf],
    max_file_size_mb: u64,
    scan_archives: bool,
    heuristic: bool,
    follow_symlinks: bool,
) -> ScanConfig {
    let mut excludes: Vec<PathBuf> = FULL_SCAN_EXCLUDE_PATHS.iter().map(PathBuf::from).collect();
    for path in [
        config.quarantine_dir.clone(),
        config.reports_dir.clone(),
        runtime_dir.to_path_buf(),
        config.resolve_database_path(),
        crate::engine::resolve_temp_dir(config, runtime_dir),
    ] {
        if !path.as_os_str().is_empty() && !excludes.contains(&path) {
            excludes.push(path);
        }
    }
    for path in user_excludes {
        if !path.as_os_str().is_empty() && !excludes.contains(path) {
            excludes.push(path.clone());
        }
    }
    ScanConfig {
        max_file_size_mb: if max_file_size_mb > 0 {
            max_file_size_mb.clamp(1, 4096)
        } else {
            config.max_scan_file_size_mb.clamp(1, 4096)
        },
        max_file_count: 0,
        max_recursion: 64,
        scan_archives,
        heuristic,
        follow_symlinks,
        exclude_paths: excludes,
    }
}

fn handle_connection(service: &ScanService, stream: UnixStream) {
    let peer_uid = match peer_uid(&stream) {
        Ok(uid) => uid,
        Err(error) => {
            crate::log::warn(&format!(
                "helper ipc: не удалось получить uid клиента: {error}"
            ));
            return;
        }
    };
    let mut reader = match stream.try_clone() {
        Ok(clone) => BufReader::new(clone),
        Err(_) => return,
    };
    let mut writer = &stream;
    let mut line = String::new();
    let read = (&mut reader)
        .take(MAX_REQUEST_BYTES + 1)
        .read_line(&mut line);
    match read {
        Ok(0) => return,
        Ok(_) if line.len() as u64 > MAX_REQUEST_BYTES => {
            let _ = write_message(
                &mut writer,
                &HelperMessage::Error {
                    message: String::from("request too large"),
                },
            );
            return;
        }
        Ok(_) => {}
        Err(error) => {
            crate::log::warn(&format!("helper ipc: ошибка чтения запроса: {error}"));
            return;
        }
    }
    let request: HelperRequest = match serde_json::from_str(&line) {
        Ok(request) => request,
        Err(error) => {
            let _ = write_message(
                &mut writer,
                &HelperMessage::Error {
                    message: format!("invalid request: {error}"),
                },
            );
            return;
        }
    };
    match request {
        HelperRequest::Ping => {
            let _ = write_message(&mut writer, &HelperMessage::Pong);
        }
        HelperRequest::Cancel { id } => {
            let found = {
                let guard = service
                    .active
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                match guard.as_ref() {
                    Some(active) if active.id == id => {
                        active.cancel.store(true, Ordering::SeqCst);
                        true
                    }
                    _ => false,
                }
            };
            let message = if found {
                HelperMessage::Ack
            } else {
                HelperMessage::Error {
                    message: String::from("scan not found"),
                }
            };
            let _ = write_message(&mut writer, &message);
        }
        HelperRequest::Scan {
            id,
            scope,
            exclude_paths,
            max_file_size_mb,
            scan_archives,
            heuristic,
            follow_symlinks,
        } => {
            if id.is_empty() || id.len() > 128 {
                let _ = write_message(
                    &mut writer,
                    &HelperMessage::Error {
                        message: String::from("invalid scan id"),
                    },
                );
                return;
            }
            let target = match resolve_target(peer_uid, scope) {
                Ok(target) => target,
                Err(message) => {
                    let _ = write_message(&mut writer, &HelperMessage::Error { message });
                    return;
                }
            };
            let engine = match service.engine.get() {
                Ok(engine) => engine,
                Err(error) => {
                    let _ = write_message(
                        &mut writer,
                        &HelperMessage::Error {
                            message: format!("engine unavailable: {error}"),
                        },
                    );
                    return;
                }
            };
            let cancel = Arc::new(AtomicBool::new(false));
            {
                let mut guard = service
                    .active
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if guard.is_some() {
                    let _ = write_message(
                        &mut writer,
                        &HelperMessage::Error {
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
            if write_message(&mut writer, &HelperMessage::Ack).is_err() {
                clear_active(service, &id);
                return;
            }
            let scan_config = build_scan_config(
                &service.config,
                &service.runtime_dir,
                &exclude_paths,
                max_file_size_mb,
                scan_archives,
                heuristic,
                follow_symlinks,
            );
            crate::log::info(&format!(
                "helper ipc: скан {id} ({scope:?}), цель {}, uid {peer_uid}",
                target.display()
            ));
            let workers = service.config.worker_threads.clamp(1, 8) as usize;
            let mut write_failed = false;
            let cancel_cb = cancel.clone();
            let mut callback = |event: ScanEvent| {
                if write_failed {
                    return;
                }
                if write_message(&mut writer, &HelperMessage::Event { event }).is_err() {
                    write_failed = true;
                    cancel_cb.store(true, Ordering::SeqCst);
                }
            };
            let report = scan_with_engine_parallel(
                &engine,
                std::slice::from_ref(&target),
                &scan_config,
                &cancel,
                workers,
                &mut callback,
            );
            clear_active(service, &id);
            crate::log::info(&format!(
                "helper ipc: скан {id} завершён: статус {:?}, файлов {}, ошибок {}, угроз {}",
                report.status,
                report.files_scanned,
                report.errors,
                report.detections.len()
            ));
        }
    }
}

fn clear_active(service: &ScanService, id: &str) {
    let mut guard = service
        .active
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if guard.as_ref().is_some_and(|active| active.id == id) {
        *guard = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn config() -> HelperConfig {
        HelperConfig::default()
    }

    #[test]
    fn home_for_uid_resolves_current_user() {
        let uid = unsafe { libc::geteuid() };
        let home = home_for_uid(uid).unwrap();
        assert!(home.is_absolute());
        assert_eq!(home, PathBuf::from(std::env::var_os("HOME").unwrap()));
    }

    #[test]
    fn peer_uid_matches_current_process() {
        let (left, _right) = UnixStream::pair().unwrap();
        assert_eq!(peer_uid(&left).unwrap(), unsafe { libc::geteuid() });
    }

    #[test]
    fn scan_config_keeps_mandatory_excludes_and_user_limits() {
        let cfg = config();
        let scan = build_scan_config(
            &cfg,
            Path::new("/run/rustyclam"),
            &[PathBuf::from("/home/user/.secret")],
            2048,
            false,
            false,
            true,
        );
        assert_eq!(scan.max_file_size_mb, 2048);
        assert_eq!(scan.max_file_count, 0);
        assert_eq!(scan.max_recursion, 64);
        assert!(!scan.scan_archives);
        assert!(!scan.heuristic);
        assert!(scan.follow_symlinks);
        assert!(scan.exclude_paths.contains(&PathBuf::from("/proc")));
        assert!(
            scan.exclude_paths
                .contains(&PathBuf::from("/home/user/.secret"))
        );
        assert!(!scan.exclude_paths.contains(&PathBuf::from("/usr/lib")));
    }

    #[test]
    fn socket_permissions_allow_local_daemon_connections() {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-helper-ipc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("helper.sock");
        // Используем явный путь, чтобы не зависеть от переменных окружения.
        let listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o666);
        drop(listener);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_system_scope_is_root() {
        assert_eq!(
            resolve_target(1000, PrivilegedScanScope::System).unwrap(),
            PathBuf::from("/")
        );
    }
}
