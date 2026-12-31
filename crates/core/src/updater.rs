use crate::clamav::count_signatures;
use crate::error::{CoreError, Result};
use crate::fsutil::set_mode;
use crate::paths::{AppPaths, database_path_candidates, default_database_path};
use crate::types::{UpdateOutcome, UpdateProgress, UpdateStage};
use std::collections::hash_map::DefaultHasher;
use std::fs::{File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static UPDATE_LOCK: Mutex<()> = Mutex::new(());

#[cfg(all(not(has_libfreshclam), target_os = "linux"))]
const FRESHCLAM_CANDIDATES: [&str; 3] = [
    "/usr/bin/freshclam",
    "/usr/local/bin/freshclam",
    "/bin/freshclam",
];

#[cfg(all(not(has_libfreshclam), target_os = "macos"))]
const FRESHCLAM_CANDIDATES: [&str; 3] = [
    "/opt/homebrew/bin/freshclam",
    "/usr/local/bin/freshclam",
    "/usr/bin/freshclam",
];

#[cfg(all(
    not(has_libfreshclam),
    not(any(target_os = "linux", target_os = "macos", windows))
))]
const FRESHCLAM_CANDIDATES: [&str; 2] = ["/usr/bin/freshclam", "/usr/local/bin/freshclam"];

#[cfg(all(not(has_libfreshclam), target_os = "linux"))]
const FRESHCLAM_MISSING_MESSAGE: &str = "freshclam не найден в /usr/bin, /usr/local/bin или /bin";

#[cfg(all(not(has_libfreshclam), target_os = "macos"))]
const FRESHCLAM_MISSING_MESSAGE: &str =
    "freshclam не найден в /opt/homebrew/bin, /usr/local/bin или /usr/bin";

#[cfg(all(not(has_libfreshclam), windows))]
const FRESHCLAM_MISSING_MESSAGE: &str = "freshclam.exe не найден в Program Files или PATH";

#[cfg(all(
    not(has_libfreshclam),
    not(any(target_os = "linux", target_os = "macos", windows))
))]
const FRESHCLAM_MISSING_MESSAGE: &str = "freshclam не найден в /usr/bin или /usr/local/bin";

#[derive(Debug)]
struct FileLock {
    _file: File,
}

fn is_unsafe_lock_error(error: &io::Error) -> bool {
    if matches!(
        error.kind(),
        io::ErrorKind::InvalidInput | io::ErrorKind::IsADirectory
    ) {
        return true;
    }
    #[cfg(unix)]
    if matches!(
        error.raw_os_error(),
        Some(libc::ELOOP) | Some(libc::EISDIR) | Some(libc::ENOTDIR)
    ) {
        return true;
    }
    false
}

impl FileLock {
    fn acquire(database_dir: &Path) -> Result<Self> {
        let primary = database_dir.join(".rustyclam-update.lock");
        match Self::open(&primary) {
            Ok(lock) => Ok(lock),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Err(CoreError::Update(
                String::from("обновление баз данных уже выполняется другим процессом"),
            )),
            Err(error) if is_unsafe_lock_error(&error) => Err(CoreError::Update(format!(
                "небезопасный файл блокировки {}: {error}",
                primary.display()
            ))),
            Err(_) => {
                let path = fallback_lock_path(database_dir);
                match Self::open(&path) {
                    Ok(lock) => Ok(lock),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        Err(CoreError::Update(String::from(
                            "обновление баз данных уже выполняется другим процессом",
                        )))
                    }
                    Err(error) if is_unsafe_lock_error(&error) => Err(CoreError::Update(format!(
                        "небезопасный файл блокировки {}: {error}",
                        path.display()
                    ))),
                    Err(error) => Err(CoreError::Update(format!(
                        "не удалось создать файл блокировки: {error}"
                    ))),
                }
            }
        }
    }

    fn open(path: &Path) -> std::io::Result<Self> {
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC);
        }
        let file = options.open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "файл блокировки не является регулярным файлом",
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.try_lock()?;
        Ok(Self { _file: file })
    }
}

fn fallback_lock_path(database_dir: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    database_dir.hash(&mut hasher);
    std::env::temp_dir().join(format!("rustyclam-update-{:016x}.lock", hasher.finish()))
}

fn map_dir_error(path: &Path, error: io::Error) -> io::Error {
    if matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
    ) {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "каталог баз данных недоступен для записи: {} ({error})",
                path.display()
            ),
        )
    } else {
        io::Error::new(
            error.kind(),
            format!(
                "не удалось подготовить каталог баз данных {}: {error}",
                path.display()
            ),
        )
    }
}

fn unique_probe_path(dir: &Path, label: &str) -> PathBuf {
    dir.join(format!(
        ".rustyclam-{label}-{}-{:016x}",
        std::process::id(),
        rand::random::<u64>()
    ))
}

fn verify_writable(dir: &Path) -> io::Result<()> {
    for _ in 0..16 {
        let path = unique_probe_path(dir, "write-test");
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(file) => {
                drop(file);
                let _ = std::fs::remove_file(&path);
                return Ok(());
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(map_dir_error(dir, error)),
        }
    }
    Err(map_dir_error(
        dir,
        io::Error::new(
            io::ErrorKind::AlreadyExists,
            "не удалось создать проверочный файл",
        ),
    ))
}

fn is_database_file_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".cvd")
        || lower.ends_with(".cld")
        || lower.ends_with(".cvd.sign")
        || lower.ends_with(".cld.sign")
        || lower == "freshclam.dat"
}

fn contains_database_files(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        lower.ends_with(".cvd") || lower.ends_with(".cld")
    })
}

fn copy_file_atomic(source: &Path, destination: &Path) -> io::Result<()> {
    let parent = destination
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = destination
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("file"));
    let mut temp: Option<PathBuf> = None;
    for _ in 0..16 {
        let candidate = parent.join(format!(
            ".{file_name}.tmp-{}-{:016x}",
            std::process::id(),
            rand::random::<u64>()
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&candidate) {
            Ok(mut file) => {
                let result = (|| -> io::Result<()> {
                    let mut source_file = File::open(source)?;
                    std::io::copy(&mut source_file, &mut file)?;
                    file.sync_all()?;
                    Ok(())
                })();
                drop(file);
                if let Err(error) = result {
                    let _ = std::fs::remove_file(&candidate);
                    return Err(error);
                }
                temp = Some(candidate);
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    let Some(temp) = temp else {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "не удалось создать временный файл",
        ));
    };
    if let Err(error) = std::fs::rename(&temp, destination) {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

fn seed_user_database(target: &Path, candidates: &[PathBuf]) {
    for candidate in candidates {
        if candidate == target || !candidate.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(candidate) else {
            continue;
        };
        let mut files: Vec<(PathBuf, std::ffi::OsString)> = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name();
            if !is_database_file_name(&name.to_string_lossy()) {
                continue;
            }
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            files.push((path, name));
        }
        if files.is_empty() {
            continue;
        }
        for (source, name) in files {
            let destination = target.join(&name);
            let _ = copy_file_atomic(&source, &destination);
        }
        break;
    }
}

fn prepare_explicit_dir(path: &Path) -> io::Result<PathBuf> {
    if path.exists() && !path.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            format!(
                "каталог баз данных не является каталогом: {}",
                path.display()
            ),
        ));
    }
    std::fs::create_dir_all(path).map_err(|error| map_dir_error(path, error))?;
    verify_writable(path)?;
    Ok(path.to_path_buf())
}

fn resolve_database_dir_inner(
    default_path: &Path,
    user_path: &Path,
    candidates: &[PathBuf],
) -> io::Result<PathBuf> {
    if default_path.is_dir() && verify_writable(default_path).is_ok() {
        return Ok(default_path.to_path_buf());
    }
    std::fs::create_dir_all(user_path).map_err(|error| map_dir_error(user_path, error))?;
    set_mode(user_path, 0o700);
    verify_writable(user_path)?;
    if !contains_database_files(user_path) {
        seed_user_database(user_path, candidates);
    }
    Ok(user_path.to_path_buf())
}

fn user_database_dir() -> Option<PathBuf> {
    AppPaths::discover().map(|paths| paths.data_dir.join("database"))
}

pub fn resolve_database_dir(configured: Option<&Path>) -> io::Result<PathBuf> {
    if let Some(path) = configured {
        return prepare_explicit_dir(path);
    }
    let default_path = default_database_path();
    let user_path = user_database_dir().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "не удалось определить пользовательский каталог баз данных",
        )
    })?;
    let candidates = database_path_candidates();
    resolve_database_dir_inner(&default_path, &user_path, &candidates)
}

#[cfg(any(not(has_libfreshclam), test))]
fn find_freshclam(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|path| path.is_file()).cloned()
}

fn current_exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
}

#[cfg(all(not(has_libfreshclam), not(windows)))]
fn freshclam_binary() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(directory) = current_exe_dir() {
        candidates.push(directory.join("freshclam"));
        candidates.push(directory.join("lib").join("rustyclam").join("freshclam"));
        candidates.push(
            directory
                .join("..")
                .join("lib")
                .join("rustyclam")
                .join("freshclam"),
        );
    }
    candidates.extend(FRESHCLAM_CANDIDATES.iter().map(PathBuf::from));
    find_freshclam(&candidates)
}

#[cfg(all(not(has_libfreshclam), windows))]
fn freshclam_binary() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(directory) = current_exe_dir() {
        candidates.push(directory.join("freshclam.exe"));
    }
    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(variable) {
            candidates.push(PathBuf::from(root).join("ClamAV").join("freshclam.exe"));
        }
    }
    if let Some(binary) = find_freshclam(&candidates) {
        return Some(binary);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join("freshclam.exe"))
        .find(|candidate| candidate.is_file())
}

pub fn update_databases(
    database_dir: &Path,
    progress: &mut dyn FnMut(UpdateProgress),
) -> Result<UpdateOutcome> {
    let _guard = UPDATE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let _database_guard = crate::clamav::DATABASE_LOCK
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !database_dir.is_dir() {
        return Err(CoreError::Update(format!(
            "каталог баз данных не найден: {}",
            database_dir.display()
        )));
    }
    let _file_lock = FileLock::acquire(database_dir)?;
    progress(UpdateProgress {
        stage: UpdateStage::Checking,
        percent: None,
        message: String::from("https://database.clamav.net"),
    });
    #[cfg(has_libfreshclam)]
    {
        ffi::update(database_dir, progress)
    }
    #[cfg(not(has_libfreshclam))]
    {
        process::update(database_dir, progress)
    }
}

fn finish(
    database_dir: &Path,
    updated: bool,
    progress: &mut dyn FnMut(UpdateProgress),
) -> UpdateOutcome {
    let signatures = count_signatures(database_dir).ok();
    progress(UpdateProgress {
        stage: UpdateStage::Done,
        percent: Some(100),
        message: if updated {
            String::from("updated")
        } else {
            String::from("up-to-date")
        },
    });
    UpdateOutcome {
        updated,
        database_version: None,
        signatures,
        message: if updated {
            String::from("updated")
        } else {
            String::from("up-to-date")
        },
    }
}

#[cfg(has_libfreshclam)]
mod ffi {
    use super::*;
    use crate::types::{UpdateProgress, UpdateStage};
    use clamav_sys::freshclam::{
        self as fc, FC_CONFIG_MSG_NOWARN, FC_CONFIG_MSG_QUIET, FC_SUCCESS, FC_UPTODATE, fc_config,
        fc_error_t, fccb_download_complete,
    };
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::path::Path;

    struct CallbackContext<'a> {
        progress: &'a mut dyn FnMut(UpdateProgress),
    }

    unsafe extern "C" fn on_download_complete(
        db_filename: *const c_char,
        context: *mut c_void,
    ) -> fc_error_t {
        if context.is_null() {
            return FC_SUCCESS;
        }
        let context = unsafe { &mut *(context as *mut CallbackContext<'_>) };
        let name = if db_filename.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(db_filename) }
                .to_string_lossy()
                .into_owned()
        };
        let short_name = Path::new(&name)
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or(name);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            (context.progress)(UpdateProgress {
                stage: UpdateStage::Downloading,
                percent: None,
                message: short_name,
            });
        }));
        FC_SUCCESS
    }

    struct CleanupGuard;

    impl Drop for CleanupGuard {
        fn drop(&mut self) {
            unsafe {
                fc::fc_set_fccb_download_complete(None);
                fc::fc_cleanup();
            }
        }
    }

    fn path_to_cstring(path: &Path) -> Result<CString> {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            CString::new(path.as_os_str().as_bytes())
                .map_err(|_| CoreError::Update(String::from("invalid database path")))
        }
        #[cfg(not(unix))]
        {
            CString::new(path.to_string_lossy().into_owned())
                .map_err(|_| CoreError::Update(String::from("invalid database path")))
        }
    }

    pub(super) fn certs_directory_candidates() -> Vec<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(directory) = std::env::var_os("CLAMAV_CERTS_DIR")
            && !directory.is_empty()
        {
            candidates.push(PathBuf::from(directory));
        }
        if let Some(directory) = current_exe_dir() {
            candidates.push(directory.join("certs"));
            candidates.push(directory.join("lib").join("rustyclam").join("certs"));
            candidates.push(
                directory
                    .join("..")
                    .join("lib")
                    .join("rustyclam")
                    .join("certs"),
            );
        }
        #[cfg(target_os = "linux")]
        {
            candidates.push(PathBuf::from("/etc/clamav/certs"));
            candidates.push(PathBuf::from("/usr/local/etc/clamav/certs"));
            candidates.push(PathBuf::from("/var/lib/clamav/certs"));
        }
        #[cfg(target_os = "macos")]
        {
            candidates.push(PathBuf::from("/opt/homebrew/etc/clamav/certs"));
            candidates.push(PathBuf::from("/usr/local/etc/clamav/certs"));
            candidates.push(PathBuf::from("/etc/clamav/certs"));
            candidates.push(PathBuf::from("/var/lib/clamav/certs"));
        }
        #[cfg(windows)]
        {
            for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
                if let Some(root) = std::env::var_os(variable) {
                    candidates.push(PathBuf::from(root).join("ClamAV").join("etc").join("certs"));
                }
            }
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        {
            candidates.push(PathBuf::from("/etc/clamav/certs"));
            candidates.push(PathBuf::from("/usr/local/etc/clamav/certs"));
        }
        candidates
    }

    pub(super) fn certs_directory() -> CString {
        certs_directory_candidates()
            .into_iter()
            .find(|path| path.is_dir())
            .and_then(|path| path_to_cstring(&path).ok())
            .unwrap_or_else(|| CString::new("").expect("empty certs directory"))
    }

    pub(super) fn build_fc_config(
        database_directory: &CString,
        temp_directory: &CString,
        certs_directory: &CString,
    ) -> fc_config {
        fc_config {
            msg_flags: FC_CONFIG_MSG_QUIET | FC_CONFIG_MSG_NOWARN,
            log_flags: 0,
            max_log_size: 0,
            max_attempts: 3,
            connect_timeout: 15,
            request_timeout: 30,
            compress_local_database: 0,
            log_file: std::ptr::null(),
            log_facility: std::ptr::null(),
            local_ip: std::ptr::null(),
            user_agent: std::ptr::null(),
            proxy_server: std::ptr::null(),
            proxy_port: 0,
            proxy_username: std::ptr::null(),
            proxy_password: std::ptr::null(),
            database_directory: database_directory.as_ptr(),
            temp_directory: temp_directory.as_ptr(),
            certs_directory: certs_directory.as_ptr(),
            fips_limits: false,
        }
    }

    pub(super) struct TempUpdateDir {
        path: PathBuf,
    }

    impl TempUpdateDir {
        pub(super) fn create(database_dir: &Path) -> Result<Self> {
            for _ in 0..16 {
                let path = database_dir.join(format!(
                    ".rustyclam-update-tmp-{}-{:016x}",
                    std::process::id(),
                    rand::random::<u64>()
                ));
                let mut builder = std::fs::DirBuilder::new();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt;
                    builder.mode(0o700);
                }
                match builder.create(&path) {
                    Ok(()) => return Ok(Self { path }),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => {
                        return Err(CoreError::Update(format!(
                            "не удалось создать временный каталог обновления: {error}"
                        )));
                    }
                }
            }
            Err(CoreError::Update(String::from(
                "не удалось создать временный каталог обновления",
            )))
        }

        pub(super) fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempUpdateDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    struct CwdGuard {
        original: Option<PathBuf>,
    }

    impl CwdGuard {
        fn capture() -> Self {
            Self {
                original: std::env::current_dir().ok(),
            }
        }
    }

    impl Drop for CwdGuard {
        fn drop(&mut self) {
            if let Some(path) = &self.original {
                let _ = std::env::set_current_dir(path);
            }
        }
    }

    pub(super) fn error_text(code: fc_error_t) -> String {
        unsafe {
            let ptr = fc::fc_strerror(code);
            if ptr.is_null() {
                format!("freshclam code {code}")
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    pub fn update(
        database_dir: &Path,
        progress: &mut dyn FnMut(UpdateProgress),
    ) -> Result<UpdateOutcome> {
        let db_dir = path_to_cstring(database_dir)?;
        let temp_dir = TempUpdateDir::create(database_dir)?;
        let temp_dir_c = path_to_cstring(temp_dir.path())?;
        let certs_dir = certs_directory();
        let mut config = build_fc_config(&db_dir, &temp_dir_c, &certs_dir);
        let _cwd_guard = CwdGuard::capture();
        let _temp_guard = temp_dir;

        let mut context = CallbackContext { progress };

        let database_names: Vec<CString> = ["daily", "main", "bytecode"]
            .iter()
            .map(|name| CString::new(*name).expect("static name"))
            .collect();
        let mut database_ptrs: Vec<*mut c_char> = database_names
            .iter()
            .map(|name| name.as_ptr() as *mut c_char)
            .collect();

        let server_names: Vec<CString> =
            vec![CString::new("https://database.clamav.net").expect("static server")];
        let mut server_ptrs: Vec<*mut c_char> = server_names
            .iter()
            .map(|name| name.as_ptr() as *mut c_char)
            .collect();

        let callback: fccb_download_complete = Some(on_download_complete);
        let init_ret = unsafe {
            fc::fc_set_fccb_download_complete(callback);
            fc::fc_initialize(&mut config)
        };
        if init_ret != FC_SUCCESS {
            unsafe {
                fc::fc_set_fccb_download_complete(None);
            }
            return Err(CoreError::Update(error_text(init_ret)));
        }
        let _cleanup = CleanupGuard;

        let mut updated_count: u32 = 0;
        let ret = unsafe {
            fc::fc_update_databases(
                database_ptrs.as_mut_ptr(),
                database_ptrs.len() as u32,
                server_ptrs.as_mut_ptr(),
                server_ptrs.len() as u32,
                0,
                std::ptr::null(),
                1,
                (&mut context as *mut CallbackContext<'_>).cast::<c_void>(),
                &mut updated_count,
            )
        };
        if ret != FC_SUCCESS && ret != FC_UPTODATE {
            return Err(CoreError::Update(error_text(ret)));
        }

        let updated = ret == FC_SUCCESS && updated_count > 0;
        Ok(finish(database_dir, updated, progress))
    }
}

#[cfg(not(has_libfreshclam))]
mod process {
    use super::*;
    use crate::types::{UpdateProgress, UpdateStage};
    use std::io::Read;
    use std::process::Stdio;
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    fn drain<R: Read + Send + 'static>(mut reader: R) -> JoinHandle<String> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = reader.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    }

    pub fn update(
        database_dir: &Path,
        progress: &mut dyn FnMut(UpdateProgress),
    ) -> Result<UpdateOutcome> {
        progress(UpdateProgress {
            stage: UpdateStage::Downloading,
            percent: None,
            message: String::from("freshclam"),
        });
        let binary = freshclam_binary()
            .ok_or_else(|| CoreError::Update(String::from(FRESHCLAM_MISSING_MESSAGE)))?;
        let mut child = std::process::Command::new(&binary)
            .arg("--datadir")
            .arg(database_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| {
                CoreError::Update(format!("не удалось запустить freshclam: {error}"))
            })?;
        let stdout_handle = child.stdout.take().map(drain);
        let stderr_handle = child.stderr.take().map(drain);
        let deadline = Instant::now() + Duration::from_secs(600);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        if let Some(handle) = stdout_handle {
                            let _ = handle.join();
                        }
                        if let Some(handle) = stderr_handle {
                            let _ = handle.join();
                        }
                        return Err(CoreError::Update(String::from(
                            "freshclam не завершился за отведённое время",
                        )));
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(handle) = stdout_handle {
                        let _ = handle.join();
                    }
                    if let Some(handle) = stderr_handle {
                        let _ = handle.join();
                    }
                    return Err(CoreError::Update(error.to_string()));
                }
            }
        };
        let stdout = stdout_handle
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        let stderr = stderr_handle
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        if !status.success() {
            let message = stderr.trim();
            return Err(CoreError::Update(if message.is_empty() {
                format!("freshclam завершился со статусом {status}")
            } else {
                message.to_string()
            }));
        }
        let text = format!("{stdout}\n{stderr}").to_lowercase();
        let updated = text.contains("updated")
            && !text.contains("up to date")
            && !text.contains("up-to-date");
        Ok(finish(database_dir, updated, progress))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn missing_dir() -> PathBuf {
        std::env::temp_dir().join("rustyclam-updater-missing-xyz")
    }

    fn unique_temp_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "rustyclam-updater-{label}-{}-{:016x}",
            std::process::id(),
            rand::random::<u64>()
        ))
    }

    #[test]
    fn missing_database_dir_fails_without_network() {
        let dir = missing_dir();
        let mut events = Vec::new();
        let result = update_databases(&dir, &mut |event| events.push(event));
        assert!(matches!(result, Err(CoreError::Update(_))));
        assert!(events.is_empty());
    }

    #[test]
    fn database_dir_path_to_file_is_rejected() {
        let path = std::env::temp_dir().join(format!(
            "rustyclam-updater-file-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::write(&path, b"not a directory").expect("create temp file");
        let mut events = Vec::new();
        let result = update_databases(&path, &mut |event| events.push(event));
        let _ = std::fs::remove_file(&path);
        assert!(matches!(result, Err(CoreError::Update(_))));
        assert!(events.is_empty());
    }

    #[test]
    fn finish_reports_up_to_date() {
        let dir = missing_dir();
        let mut events = Vec::new();
        let outcome = finish(&dir, false, &mut |event| events.push(event));
        assert!(!outcome.updated);
        assert_eq!(outcome.message, "up-to-date");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].stage, UpdateStage::Done);
        assert_eq!(events[0].percent, Some(100));
        assert_eq!(events[0].message, "up-to-date");
    }

    #[test]
    fn finish_reports_updated() {
        let dir = missing_dir();
        let mut events = Vec::new();
        let outcome = finish(&dir, true, &mut |event| events.push(event));
        assert!(outcome.updated);
        assert_eq!(outcome.message, "updated");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].stage, UpdateStage::Done);
        assert_eq!(events[0].message, "updated");
    }

    #[test]
    fn resolve_database_dir_creates_configured_directory() {
        let root = unique_temp_dir("configured");
        let target = root.join("nested").join("database");
        let resolved = resolve_database_dir(Some(&target)).expect("resolve configured dir");
        assert_eq!(resolved, target);
        assert!(target.is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_database_dir_rejects_configured_file() {
        let root = unique_temp_dir("configured-file");
        std::fs::create_dir_all(&root).expect("create root");
        let target = root.join("database");
        std::fs::write(&target, b"not a directory").expect("create file");
        let result = resolve_database_dir(Some(&target));
        let _ = std::fs::remove_dir_all(&root);
        assert!(result.is_err());
    }

    #[test]
    fn resolve_database_dir_prefers_writable_default() {
        let root = unique_temp_dir("default");
        let default = root.join("default");
        let user = root.join("user");
        std::fs::create_dir_all(&default).expect("create default");
        let resolved =
            resolve_database_dir_inner(&default, &user, &[]).expect("resolve inner default");
        let user_exists = user.exists();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(resolved, default);
        assert!(!user_exists);
    }

    #[test]
    fn resolve_database_dir_falls_back_and_seeds_user_directory() {
        let root = unique_temp_dir("fallback");
        let default = root.join("missing-default");
        let user = root.join("user").join("database");
        let empty = root.join("empty");
        let system = root.join("system");
        std::fs::create_dir_all(&empty).expect("create empty");
        std::fs::create_dir_all(&system).expect("create system");
        std::fs::write(system.join("daily.cvd"), b"cvd").expect("write daily");
        std::fs::write(system.join("daily.cvd.sign"), b"sign").expect("write daily sign");
        std::fs::write(system.join("main.cld"), b"cld").expect("write main");
        std::fs::write(system.join("main.cld.sign"), b"cld-sign").expect("write main sign");
        std::fs::write(system.join("freshclam.dat"), b"dat").expect("write dat");
        std::fs::write(system.join("notes.txt"), b"ignore").expect("write notes");
        let resolved = resolve_database_dir_inner(
            &default,
            &user,
            &[root.join("missing-candidate"), empty, user.clone(), system],
        )
        .expect("resolve fallback");
        assert_eq!(resolved, user);
        assert_eq!(
            std::fs::read(user.join("daily.cvd")).expect("read daily"),
            b"cvd"
        );
        assert_eq!(
            std::fs::read(user.join("daily.cvd.sign")).expect("read daily sign"),
            b"sign"
        );
        assert_eq!(
            std::fs::read(user.join("main.cld")).expect("read main"),
            b"cld"
        );
        assert_eq!(
            std::fs::read(user.join("main.cld.sign")).expect("read main sign"),
            b"cld-sign"
        );
        assert_eq!(
            std::fs::read(user.join("freshclam.dat")).expect("read dat"),
            b"dat"
        );
        assert!(!user.join("notes.txt").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&user)
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o700);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_database_dir_keeps_existing_user_databases() {
        let root = unique_temp_dir("existing");
        let default = root.join("missing-default");
        let user = root.join("user");
        let system = root.join("system");
        std::fs::create_dir_all(&user).expect("create user");
        std::fs::create_dir_all(&system).expect("create system");
        std::fs::write(user.join("daily.cvd"), b"old").expect("write user db");
        std::fs::write(system.join("main.cvd"), b"new").expect("write system db");
        let resolved =
            resolve_database_dir_inner(&default, &user, &[system]).expect("resolve existing");
        assert_eq!(resolved, user);
        assert_eq!(
            std::fs::read(user.join("daily.cvd")).expect("read user db"),
            b"old"
        );
        assert!(!user.join("main.cvd").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_database_dir_returns_user_dir_without_seed_sources() {
        let root = unique_temp_dir("no-source");
        let default = root.join("missing-default");
        let user = root.join("user");
        let resolved =
            resolve_database_dir_inner(&default, &user, &[root.join("missing-candidate")])
                .expect("resolve without seed");
        assert_eq!(resolved, user);
        assert!(user.is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn find_freshclam_selects_first_existing_candidate() {
        let root = unique_temp_dir("freshclam");
        std::fs::create_dir_all(&root).expect("create root");
        let first = root.join("first");
        let second = root.join("second");
        std::fs::write(&second, b"binary").expect("write candidate");
        let found = find_freshclam(&[first, second.clone()]);
        let missing = find_freshclam(&[root.join("none-a"), root.join("none-b")]);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(found, Some(second));
        assert_eq!(missing, None);
    }

    #[test]
    fn file_lock_creates_regular_file_with_private_mode() {
        let dir = unique_temp_dir("lock");
        std::fs::create_dir_all(&dir).expect("create dir");
        let lock = FileLock::acquire(&dir).expect("acquire lock");
        let path = dir.join(".rustyclam-update.lock");
        let metadata = std::fs::metadata(&path).expect("lock metadata");
        assert!(metadata.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
        }
        drop(lock);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn file_lock_rejects_symlink() {
        use std::os::unix::fs::symlink;
        let dir = unique_temp_dir("lock-symlink");
        std::fs::create_dir_all(&dir).expect("create dir");
        let target = dir.join("target");
        std::fs::write(&target, b"keep").expect("write target");
        symlink(&target, dir.join(".rustyclam-update.lock")).expect("create symlink");
        let error = FileLock::acquire(&dir).expect_err("symlink must be rejected");
        let message = error.to_string();
        assert!(
            message.contains("небезопасный файл блокировки"),
            "{message}"
        );
        assert_eq!(std::fs::read(&target).expect("read target"), b"keep");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn file_lock_rejects_directory() {
        let dir = unique_temp_dir("lock-dir");
        std::fs::create_dir_all(dir.join(".rustyclam-update.lock")).expect("create dir");
        let error = FileLock::acquire(&dir).expect_err("directory must be rejected");
        assert!(
            error.to_string().contains("небезопасный файл блокировки"),
            "{error}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(has_libfreshclam)]
    #[test]
    fn fc_config_contains_non_null_certs_directory() {
        use std::ffi::{CStr, CString};
        let db_dir = CString::new("/tmp").expect("db path");
        let temp_dir = CString::new("/tmp/rustyclam-temp").expect("temp path");
        let certs = ffi::certs_directory();
        let config = ffi::build_fc_config(&db_dir, &temp_dir, &certs);
        assert!(!config.database_directory.is_null());
        assert!(!config.temp_directory.is_null());
        assert!(!config.certs_directory.is_null());
        assert_eq!(config.database_directory, db_dir.as_ptr());
        assert_eq!(config.temp_directory, temp_dir.as_ptr());
        assert_ne!(config.temp_directory, config.database_directory);
        assert_eq!(config.certs_directory, certs.as_ptr());
        let text = unsafe { CStr::from_ptr(config.certs_directory) }
            .to_str()
            .expect("utf8 certs path");
        let expected = ffi::certs_directory_candidates()
            .into_iter()
            .find(|candidate| candidate.is_dir())
            .map(|candidate| candidate.to_string_lossy().into_owned())
            .unwrap_or_default();
        assert_eq!(text, expected);
    }

    #[cfg(has_libfreshclam)]
    #[test]
    fn fc_initialize_succeeds_with_generated_config() {
        use clamav_sys::freshclam::{self as fc, FC_SUCCESS};
        use std::ffi::CString;
        let _guard = UPDATE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = unique_temp_dir("ffi-init");
        std::fs::create_dir_all(&dir).expect("create temp db dir");
        #[cfg(unix)]
        let db_dir = {
            use std::os::unix::ffi::OsStrExt;
            CString::new(dir.as_os_str().as_bytes()).expect("db path")
        };
        #[cfg(not(unix))]
        let db_dir = CString::new(dir.to_string_lossy().into_owned()).expect("db path");
        let temp = ffi::TempUpdateDir::create(&dir).expect("create temp dir");
        #[cfg(unix)]
        let temp_dir = {
            use std::os::unix::ffi::OsStrExt;
            CString::new(temp.path().as_os_str().as_bytes()).expect("temp path")
        };
        #[cfg(not(unix))]
        let temp_dir = CString::new(temp.path().to_string_lossy().into_owned()).expect("temp path");
        let certs = ffi::certs_directory();
        let mut config = ffi::build_fc_config(&db_dir, &temp_dir, &certs);
        let ret = unsafe {
            fc::fc_set_fccb_download_complete(None);
            fc::fc_initialize(&mut config)
        };
        unsafe {
            fc::fc_cleanup();
        }
        let temp_path = temp.path().to_path_buf();
        drop(temp);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!temp_path.exists());
        assert_eq!(
            ret,
            FC_SUCCESS,
            "fc_initialize failed: {}",
            ffi::error_text(ret)
        );
    }

    #[cfg(has_libfreshclam)]
    #[test]
    fn temp_update_dir_is_private_and_removed_on_drop() {
        let root = unique_temp_dir("temp-update");
        std::fs::create_dir_all(&root).expect("create root");
        let path = {
            let temp = ffi::TempUpdateDir::create(&root).expect("create temp dir");
            let path = temp.path().to_path_buf();
            assert!(path.is_dir());
            assert_ne!(path, root);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&path)
                    .expect("temp metadata")
                    .permissions()
                    .mode()
                    & 0o777;
                assert_eq!(mode, 0o700);
            }
            path
        };
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
