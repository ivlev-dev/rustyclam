#![allow(non_camel_case_types, non_upper_case_globals, dead_code)]

use crate::error::{CoreError, Result};
use crate::types::{EngineInfo, ScanConfig};
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};

pub mod sys {
    use super::*;

    pub type cl_error_t = c_int;
    pub type cl_verdict_t = c_int;

    pub const CL_SUCCESS: cl_error_t = 0;
    pub const CL_CLEAN: cl_error_t = 0;
    pub const CL_VIRUS: cl_error_t = 1;
    pub const CL_BREAK: cl_error_t = 22;

    pub const CL_VERDICT_NOTHING_FOUND: cl_verdict_t = 0;
    pub const CL_VERDICT_TRUSTED: cl_verdict_t = 1;
    pub const CL_VERDICT_STRONG_INDICATOR: cl_verdict_t = 2;
    pub const CL_VERDICT_POTENTIALLY_UNWANTED: cl_verdict_t = 3;

    pub const CL_INIT_DEFAULT: c_uint = 0;

    pub const CL_DB_PHISHING: c_uint = 0x2;
    pub const CL_DB_PHISHING_URLS: c_uint = 0x8;
    pub const CL_DB_BYTECODE: c_uint = 0x2000;
    pub const CL_DB_STDOPT: c_uint = CL_DB_PHISHING | CL_DB_PHISHING_URLS | CL_DB_BYTECODE;

    pub const CL_COUNTSIGS_ALL: c_uint = 0x3;

    pub const CL_ENGINE_MAX_SCANSIZE: c_int = 0;
    pub const CL_ENGINE_MAX_FILESIZE: c_int = 1;
    pub const CL_ENGINE_MAX_RECURSION: c_int = 2;
    pub const CL_ENGINE_MAX_FILES: c_int = 3;
    pub const CL_ENGINE_DB_VERSION: c_int = 8;
    pub const CL_ENGINE_DB_TIME: c_int = 9;
    pub const CL_ENGINE_TMPDIR: c_int = 13;
    pub const CL_ENGINE_MAX_SCANTIME: c_int = 31;
    pub const CL_ENGINE_CVDCERTSDIR: c_int = 37;

    pub const CL_SCAN_GENERAL_ALLMATCHES: u32 = 0x1;
    pub const CL_SCAN_GENERAL_HEURISTICS: u32 = 0x4;
    pub const CL_SCAN_CALLBACK_PRE_SCAN: c_int = 1;

    pub const CL_SCAN_PARSE_ARCHIVE: u32 = 0x1;
    pub const CL_SCAN_PARSE_ELF: u32 = 0x2;
    pub const CL_SCAN_PARSE_PDF: u32 = 0x4;
    pub const CL_SCAN_PARSE_SWF: u32 = 0x8;
    pub const CL_SCAN_PARSE_HWP3: u32 = 0x10;
    pub const CL_SCAN_PARSE_XMLDOCS: u32 = 0x20;
    pub const CL_SCAN_PARSE_MAIL: u32 = 0x40;
    pub const CL_SCAN_PARSE_OLE2: u32 = 0x80;
    pub const CL_SCAN_PARSE_HTML: u32 = 0x100;
    pub const CL_SCAN_PARSE_PE: u32 = 0x200;
    pub const CL_SCAN_PARSE_ONENOTE: u32 = 0x400;
    pub const CL_SCAN_PARSE_IMAGE: u32 = 0x800;

    pub const CL_SCAN_HEURISTIC_BROKEN: u32 = 0x2;
    pub const CL_SCAN_HEURISTIC_EXCEEDS_MAX: u32 = 0x4;
    pub const CL_SCAN_HEURISTIC_PHISHING_SSL_MISMATCH: u32 = 0x8;
    pub const CL_SCAN_HEURISTIC_PHISHING_CLOAK: u32 = 0x10;
    pub const CL_SCAN_HEURISTIC_MACROS: u32 = 0x20;
    pub const CL_SCAN_HEURISTIC_ENCRYPTED_ARCHIVE: u32 = 0x40;
    pub const CL_SCAN_HEURISTIC_ENCRYPTED_DOC: u32 = 0x80;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct cl_scan_options {
        pub general: u32,
        pub parse: u32,
        pub heuristic: u32,
        pub mail: u32,
        pub dev: u32,
    }

    #[repr(C)]
    pub struct cl_engine {
        _private: [u8; 0],
    }

    pub type clcb_progress = Option<
        unsafe extern "C" fn(
            total_items: usize,
            now_completed: usize,
            context: *mut c_void,
        ) -> cl_error_t,
    >;

    pub type clcb_scan =
        Option<unsafe extern "C" fn(layer: *mut c_void, context: *mut c_void) -> cl_error_t>;

    unsafe extern "C" {
        pub fn cl_init(initoptions: c_uint) -> cl_error_t;
        pub fn cl_retver() -> *const c_char;
        pub fn cl_strerror(clerror: cl_error_t) -> *const c_char;
        pub fn cl_engine_new() -> *mut cl_engine;
        pub fn cl_engine_free(engine: *mut cl_engine) -> cl_error_t;
        pub fn cl_engine_addref(engine: *mut cl_engine) -> cl_error_t;
        pub fn cl_engine_compile(engine: *mut cl_engine) -> cl_error_t;
        pub fn cl_engine_set_num(engine: *mut cl_engine, field: c_int, num: i64) -> cl_error_t;
        pub fn cl_engine_set_str(
            engine: *mut cl_engine,
            field: c_int,
            value: *const c_char,
        ) -> cl_error_t;
        pub fn cl_engine_get_num(engine: *const cl_engine, field: c_int, err: *mut c_int) -> i64;
        pub fn cl_set_clcb_msg(
            callback: Option<
                unsafe extern "C" fn(
                    severity: c_int,
                    fullmsg: *const c_char,
                    msg: *const c_char,
                    context: *mut c_void,
                ),
            >,
        );
        pub fn cl_engine_set_clcb_sigload_progress(
            engine: *mut cl_engine,
            callback: clcb_progress,
            context: *mut c_void,
        );
        pub fn cl_engine_set_clcb_engine_compile_progress(
            engine: *mut cl_engine,
            callback: clcb_progress,
            context: *mut c_void,
        );
        pub fn cl_engine_set_scan_callback(
            engine: *mut cl_engine,
            callback: clcb_scan,
            location: c_int,
        );
        pub fn cl_load(
            path: *const c_char,
            engine: *mut cl_engine,
            signo: *mut c_uint,
            dboptions: c_uint,
        ) -> cl_error_t;
        pub fn cl_countsigs(
            path: *const c_char,
            countoptions: c_uint,
            sigs: *mut c_uint,
        ) -> cl_error_t;
        pub fn cl_scanfile_ex(
            filename: *const c_char,
            verdict_out: *mut cl_verdict_t,
            last_alert_out: *mut *const c_char,
            scanned_out: *mut u64,
            engine: *const cl_engine,
            scanoptions: *mut cl_scan_options,
            context: *mut c_void,
            hash_hint: *const c_char,
            hash_out: *mut *mut c_char,
            hash_alg: *const c_char,
            file_type_hint: *const c_char,
            file_type_out: *mut *mut c_char,
        ) -> cl_error_t;
    }
}

static CLAMAV_INIT: OnceLock<std::result::Result<(), String>> = OnceLock::new();
pub(crate) static DATABASE_LOCK: RwLock<()> = RwLock::new(());

unsafe extern "C" fn ignore_log_message(
    _severity: c_int,
    _fullmsg: *const c_char,
    _msg: *const c_char,
    _context: *mut c_void,
) {
}

fn ensure_initialized() -> Result<()> {
    let result = CLAMAV_INIT.get_or_init(|| unsafe {
        sys::cl_set_clcb_msg(Some(ignore_log_message));
        let ret = sys::cl_init(sys::CL_INIT_DEFAULT);
        if ret == sys::CL_SUCCESS {
            Ok(())
        } else {
            Err(format!(
                "не удалось инициализировать ClamAV: {}",
                error_text(ret)
            ))
        }
    });
    match result {
        Ok(()) => Ok(()),
        Err(message) => Err(CoreError::ClamAv(message.clone())),
    }
}

fn error_text(code: sys::cl_error_t) -> String {
    unsafe {
        let ptr = sys::cl_strerror(code);
        if ptr.is_null() {
            format!("code {code}")
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }
}

fn path_to_cstring(path: &Path) -> Result<CString> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        CString::new(path.as_os_str().as_bytes())
            .map_err(|_| CoreError::ClamAv(format!("путь содержит NUL: {}", path.display())))
    }
    #[cfg(not(unix))]
    {
        CString::new(path.to_string_lossy().into_owned())
            .map_err(|_| CoreError::ClamAv(format!("путь содержит NUL: {}", path.display())))
    }
}

pub fn library_version() -> String {
    unsafe {
        let ptr = sys::cl_retver();
        if ptr.is_null() {
            String::from("unknown")
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }
}

pub fn count_signatures(database_path: &Path) -> Result<u64> {
    ensure_initialized()?;
    let c_path = path_to_cstring(database_path)?;
    let mut sigs: c_uint = 0;
    let ret = unsafe { sys::cl_countsigs(c_path.as_ptr(), sys::CL_COUNTSIGS_ALL, &mut sigs) };
    if ret != sys::CL_SUCCESS {
        return Err(CoreError::ClamAv(error_text(ret)));
    }
    Ok(u64::from(sigs))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileScanResult {
    pub infected: bool,
    pub signature: Option<String>,
    pub scanned_bytes: u64,
}

struct ProgressContext<'a> {
    progress: &'a mut dyn FnMut(f32),
    start: f32,
    span: f32,
}

unsafe extern "C" fn on_engine_progress(
    total_items: usize,
    now_completed: usize,
    context: *mut c_void,
) -> sys::cl_error_t {
    if context.is_null() {
        return sys::CL_SUCCESS;
    }
    let context = unsafe { &mut *(context as *mut ProgressContext<'_>) };
    let fraction = if total_items == 0 {
        0.0
    } else {
        (now_completed as f32 / total_items as f32).clamp(0.0, 1.0)
    };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        (context.progress)(context.start + fraction * context.span);
    }));
    sys::CL_SUCCESS
}

unsafe extern "C" fn scan_cancel_callback(
    _layer: *mut c_void,
    context: *mut c_void,
) -> sys::cl_error_t {
    if context.is_null() {
        return sys::CL_SUCCESS;
    }
    let cancel = unsafe { &*(context as *const AtomicBool) };
    if cancel.load(Ordering::Relaxed) {
        sys::CL_BREAK
    } else {
        sys::CL_SUCCESS
    }
}

pub(crate) struct PreparedScan {
    options: sys::cl_scan_options,
}

pub struct ClamEngine {
    raw: *mut sys::cl_engine,
    info: EngineInfo,
    scan_options: sys::cl_scan_options,
}

unsafe impl Send for ClamEngine {}

unsafe impl Sync for ClamEngine {}

pub struct ThreadRef<'a> {
    engine: &'a ClamEngine,
}

impl Drop for ThreadRef<'_> {
    fn drop(&mut self) {
        if !self.engine.raw.is_null() {
            unsafe {
                sys::cl_engine_free(self.engine.raw);
            }
        }
    }
}

impl ClamEngine {
    pub fn thread_ref(&self) -> Result<ThreadRef<'_>> {
        let ret = unsafe { sys::cl_engine_addref(self.raw) };
        if ret != sys::CL_SUCCESS {
            return Err(CoreError::ClamAv(error_text(ret)));
        }
        Ok(ThreadRef { engine: self })
    }

    pub fn load(database_path: &Path, config: &ScanConfig) -> Result<Self> {
        Self::load_with_progress(database_path, config, &mut |_| {})
    }

    pub fn load_with_progress(
        database_path: &Path,
        config: &ScanConfig,
        progress: &mut dyn FnMut(f32),
    ) -> Result<Self> {
        Self::load_with_progress_and_tmpdir(database_path, config, None, progress)
    }

    pub fn load_with_progress_and_tmpdir(
        database_path: &Path,
        config: &ScanConfig,
        temp_dir: Option<&Path>,
        progress: &mut dyn FnMut(f32),
    ) -> Result<Self> {
        ensure_initialized()?;
        let _database_guard = DATABASE_LOCK
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let config = config.sanitized();
        if !database_path.exists() {
            return Err(CoreError::ClamAv(format!(
                "каталог баз данных не найден: {}",
                database_path.display()
            )));
        }
        let c_path = path_to_cstring(database_path)?;
        let raw = unsafe { sys::cl_engine_new() };
        if raw.is_null() {
            return Err(CoreError::ClamAv("cl_engine_new вернул NULL".to_string()));
        }

        let engine = ClamEngine {
            raw,
            info: EngineInfo {
                clamav_version: library_version(),
                database_version: String::new(),
                signatures: 0,
                database_path: database_path.to_path_buf(),
                databases_loaded: false,
            },
            scan_options: build_scan_options(&config),
        };

        if let Some(certs_dir) = crate::paths::find_certs_directory() {
            let c_certs = path_to_cstring(&certs_dir)?;
            let ret = unsafe {
                sys::cl_engine_set_str(engine.raw, sys::CL_ENGINE_CVDCERTSDIR, c_certs.as_ptr())
            };
            if ret != sys::CL_SUCCESS {
                return Err(CoreError::ClamAv(format!(
                    "не удалось задать каталог сертификатов ClamAV {}: {}",
                    certs_dir.display(),
                    error_text(ret)
                )));
            }
        }

        if let Some(temp_dir) = temp_dir {
            ensure_private_temp_dir(temp_dir)?;
            let c_tmp = path_to_cstring(temp_dir)?;
            let ret = unsafe {
                sys::cl_engine_set_str(engine.raw, sys::CL_ENGINE_TMPDIR, c_tmp.as_ptr())
            };
            if ret != sys::CL_SUCCESS {
                return Err(CoreError::ClamAv(format!(
                    "не удалось задать временный каталог ClamAV {}: {}",
                    temp_dir.display(),
                    error_text(ret)
                )));
            }
        }

        const GIB: i64 = 1024 * 1024 * 1024;
        set_num(engine.raw, sys::CL_ENGINE_MAX_FILESIZE, 4 * GIB)?;
        set_num(engine.raw, sys::CL_ENGINE_MAX_SCANSIZE, 8 * GIB)?;
        set_num(
            engine.raw,
            sys::CL_ENGINE_MAX_RECURSION,
            i64::try_from(config.max_recursion).unwrap_or(i64::MAX),
        )?;
        let max_files = if config.max_file_count == 0 {
            i64::MAX
        } else {
            i64::try_from(config.max_file_count).unwrap_or(i64::MAX)
        };
        set_num(engine.raw, sys::CL_ENGINE_MAX_FILES, max_files)?;
        set_num(engine.raw, sys::CL_ENGINE_MAX_SCANTIME, 120_000)?;

        let mut signo: c_uint = 0;
        let load_ret = {
            let mut context = ProgressContext {
                progress,
                start: 0.0,
                span: 0.85,
            };
            unsafe {
                sys::cl_engine_set_clcb_sigload_progress(
                    engine.raw,
                    Some(on_engine_progress),
                    (&mut context as *mut ProgressContext<'_>).cast(),
                );
            }
            let ret =
                unsafe { sys::cl_load(c_path.as_ptr(), engine.raw, &mut signo, sys::CL_DB_STDOPT) };
            unsafe {
                sys::cl_engine_set_clcb_sigload_progress(engine.raw, None, std::ptr::null_mut());
            }
            ret
        };
        if load_ret != sys::CL_SUCCESS || signo == 0 {
            return Err(CoreError::ClamAv(format!(
                "не удалось загрузить базы: {}",
                error_text(load_ret)
            )));
        }

        let compile_ret = {
            let mut context = ProgressContext {
                progress,
                start: 0.85,
                span: 0.15,
            };
            unsafe {
                sys::cl_engine_set_clcb_engine_compile_progress(
                    engine.raw,
                    Some(on_engine_progress),
                    (&mut context as *mut ProgressContext<'_>).cast(),
                );
            }
            let ret = unsafe { sys::cl_engine_compile(engine.raw) };
            unsafe {
                sys::cl_engine_set_clcb_engine_compile_progress(
                    engine.raw,
                    None,
                    std::ptr::null_mut(),
                );
            }
            ret
        };
        if compile_ret != sys::CL_SUCCESS {
            return Err(CoreError::ClamAv(format!(
                "не удалось скомпилировать базы: {}",
                error_text(compile_ret)
            )));
        }
        unsafe {
            sys::cl_engine_set_scan_callback(
                engine.raw,
                Some(scan_cancel_callback),
                sys::CL_SCAN_CALLBACK_PRE_SCAN,
            );
        }

        let mut err: c_int = 0;
        let db_version =
            unsafe { sys::cl_engine_get_num(engine.raw, sys::CL_ENGINE_DB_VERSION, &mut err) };
        let db_time =
            unsafe { sys::cl_engine_get_num(engine.raw, sys::CL_ENGINE_DB_TIME, &mut err) };

        let mut engine = engine;
        engine.info.signatures = u64::from(signo);
        engine.info.databases_loaded = true;
        engine.info.database_version = if db_version > 0 {
            format!("{db_version} ({})", format_timestamp(db_time))
        } else {
            format!("{} сигнатур", signo)
        };
        Ok(engine)
    }

    pub fn info(&self) -> &EngineInfo {
        &self.info
    }

    pub fn scan_file(&self, path: &Path) -> Result<FileScanResult> {
        self.scan_file_with_options(path, self.scan_options, None)
    }

    pub fn scan_file_with_config(
        &self,
        path: &Path,
        config: &ScanConfig,
    ) -> Result<FileScanResult> {
        self.scan_file_with_options(path, build_scan_options(&config.sanitized()), None)
    }

    pub(crate) fn prepare_scan(&self, config: &ScanConfig) -> PreparedScan {
        PreparedScan {
            options: build_scan_options(&config.sanitized()),
        }
    }

    pub(crate) fn scan_file_prepared_cancellable(
        &self,
        path: &Path,
        prepared: &PreparedScan,
        cancel: Option<&AtomicBool>,
    ) -> Result<FileScanResult> {
        self.scan_file_with_options(path, prepared.options, cancel)
    }

    fn scan_file_with_options(
        &self,
        path: &Path,
        mut options: sys::cl_scan_options,
        cancel: Option<&AtomicBool>,
    ) -> Result<FileScanResult> {
        let c_path = path_to_cstring(path)?;
        let mut verdict: sys::cl_verdict_t = sys::CL_VERDICT_NOTHING_FOUND;
        let mut alert: *const c_char = std::ptr::null();
        let mut scanned: u64 = 0;
        let cancel_context = match cancel {
            Some(flag) => (flag as *const AtomicBool).cast_mut().cast::<c_void>(),
            None => std::ptr::null_mut(),
        };
        let ret = unsafe {
            sys::cl_scanfile_ex(
                c_path.as_ptr(),
                &mut verdict,
                &mut alert,
                &mut scanned,
                self.raw,
                &mut options as *mut sys::cl_scan_options,
                cancel_context,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
            )
        };

        let infected = ret == sys::CL_VIRUS
            || matches!(
                verdict,
                sys::CL_VERDICT_STRONG_INDICATOR | sys::CL_VERDICT_POTENTIALLY_UNWANTED
            );

        if infected {
            let signature = if alert.is_null() {
                String::from("Unknown")
            } else {
                unsafe { CStr::from_ptr(alert) }
                    .to_string_lossy()
                    .into_owned()
            };
            return Ok(FileScanResult {
                infected: true,
                signature: Some(signature),
                scanned_bytes: scanned,
            });
        }

        if ret != sys::CL_SUCCESS {
            return Err(CoreError::ClamAv(error_text(ret)));
        }

        Ok(FileScanResult {
            infected: false,
            signature: None,
            scanned_bytes: scanned,
        })
    }
}

impl Drop for ClamEngine {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                sys::cl_engine_free(self.raw);
            }
        }
    }
}

fn ensure_private_temp_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).map_err(|error| {
        CoreError::ClamAv(format!(
            "не удалось создать временный каталог ClamAV {}: {error}",
            path.display()
        ))
    })?;
    let metadata = std::fs::symlink_metadata(path).map_err(|error| {
        CoreError::ClamAv(format!(
            "не удалось проверить временный каталог ClamAV {}: {error}",
            path.display()
        ))
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(CoreError::ClamAv(format!(
            "временный каталог ClamAV должен быть обычным каталогом: {}",
            path.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).map_err(
            |error| {
                CoreError::ClamAv(format!(
                    "не удалось ограничить права временного каталога ClamAV {}: {error}",
                    path.display()
                ))
            },
        )?;
    }
    Ok(())
}

fn set_num(engine: *mut sys::cl_engine, field: c_int, value: i64) -> Result<()> {
    let ret = unsafe { sys::cl_engine_set_num(engine, field, value) };
    if ret != sys::CL_SUCCESS {
        return Err(CoreError::ClamAv(error_text(ret)));
    }
    Ok(())
}

fn format_timestamp(seconds: i64) -> String {
    if seconds <= 0 {
        return String::from("неизвестно");
    }
    chrono::DateTime::from_timestamp(seconds, 0)
        .map(|dt| dt.format("%d.%m.%Y").to_string())
        .unwrap_or_else(|| seconds.to_string())
}

fn build_scan_options(config: &ScanConfig) -> sys::cl_scan_options {
    let mut options = sys::cl_scan_options {
        parse: sys::CL_SCAN_PARSE_ELF
            | sys::CL_SCAN_PARSE_PDF
            | sys::CL_SCAN_PARSE_SWF
            | sys::CL_SCAN_PARSE_HWP3
            | sys::CL_SCAN_PARSE_XMLDOCS
            | sys::CL_SCAN_PARSE_MAIL
            | sys::CL_SCAN_PARSE_OLE2
            | sys::CL_SCAN_PARSE_HTML
            | sys::CL_SCAN_PARSE_PE
            | sys::CL_SCAN_PARSE_ONENOTE
            | sys::CL_SCAN_PARSE_IMAGE,
        ..sys::cl_scan_options::default()
    };
    if config.scan_archives {
        options.parse |= sys::CL_SCAN_PARSE_ARCHIVE;
    }
    if config.heuristic {
        options.general = sys::CL_SCAN_GENERAL_HEURISTICS;
        options.heuristic = sys::CL_SCAN_HEURISTIC_BROKEN
            | sys::CL_SCAN_HEURISTIC_EXCEEDS_MAX
            | sys::CL_SCAN_HEURISTIC_PHISHING_SSL_MISMATCH
            | sys::CL_SCAN_HEURISTIC_PHISHING_CLOAK
            | sys::CL_SCAN_HEURISTIC_MACROS
            | sys::CL_SCAN_HEURISTIC_ENCRYPTED_ARCHIVE
            | sys::CL_SCAN_HEURISTIC_ENCRYPTED_DOC;
    }
    options
}

#[cfg(test)]
pub(crate) const EICAR_SIGNATURE: &[u8] =
    b"X5O!P%@AP[4\\PZX54(P^)7CC)7}$EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::database_path_candidates;
    use std::path::PathBuf;

    pub(crate) fn test_database_path() -> Option<PathBuf> {
        let path = database_path_candidates()
            .into_iter()
            .find(|candidate| has_signatures(candidate))?;
        Some(path)
    }

    fn has_signatures(candidate: &Path) -> bool {
        if !candidate.is_dir() {
            return false;
        }
        std::fs::read_dir(candidate)
            .map(|entries| {
                entries.flatten().any(|entry| {
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    name.ends_with(".cvd") || name.ends_with(".cld")
                })
            })
            .unwrap_or(false)
    }

    #[test]
    fn library_version_is_reported() {
        let version = library_version();
        assert!(
            !version.is_empty() && version != "unknown",
            "version: {version}"
        );
    }

    #[test]
    fn missing_database_directory_is_an_error() {
        let config = ScanConfig::default();
        let path = std::env::temp_dir().join("rustyclam-no-such-db-dir-xyz");
        let result = ClamEngine::load(&path, &config);
        assert!(matches!(result, Err(CoreError::ClamAv(_))));
    }

    #[test]
    fn engine_information_is_populated() {
        let Some(db) = test_database_path() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let engine =
            ClamEngine::load(&db, &ScanConfig::default()).expect("движок должен загрузиться");
        let info = engine.info();
        assert!(info.databases_loaded);
        assert!(info.signatures > 0);
        assert_eq!(info.database_path, db);
        assert!(!info.clamav_version.is_empty());
    }

    #[test]
    fn clean_file_is_clean_and_eicar_is_detected() {
        let Some(db) = test_database_path() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let engine =
            ClamEngine::load(&db, &ScanConfig::default()).expect("движок должен загрузиться");
        let dir =
            std::env::temp_dir().join(format!("rustyclam-clamav-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let clean_path = dir.join("clean.txt");
        std::fs::write(&clean_path, b"hello, this is a plain text file").unwrap();
        let clean = engine.scan_file(&clean_path).unwrap();
        assert!(!clean.infected);
        assert_eq!(clean.signature, None);

        let eicar_path = dir.join("eicar.com");
        std::fs::write(&eicar_path, EICAR_SIGNATURE).unwrap();
        let infected = engine.scan_file(&eicar_path).unwrap();
        assert!(infected.infected);
        assert_eq!(infected.signature.as_deref(), Some("Eicar-Test-Signature"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cancelled_scan_skips_detection() {
        let Some(db) = test_database_path() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let engine =
            ClamEngine::load(&db, &ScanConfig::default()).expect("движок должен загрузиться");
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-clamav-cancel-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let eicar_path = dir.join("eicar.com");
        std::fs::write(&eicar_path, EICAR_SIGNATURE).unwrap();
        let prepared = engine.prepare_scan(&ScanConfig::default());
        let cancel = AtomicBool::new(true);
        let result = engine.scan_file_prepared_cancellable(&eicar_path, &prepared, Some(&cancel));
        let not_infected = match result {
            Ok(value) => !value.infected,
            Err(_) => true,
        };
        assert!(not_infected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn engine_load_uses_private_tmpdir() {
        let Some(db) = test_database_path() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let tmp = std::env::temp_dir().join(format!(
            "rustyclam-clamav-tmp-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        let engine = ClamEngine::load_with_progress_and_tmpdir(
            &db,
            &ScanConfig::default(),
            Some(&tmp),
            &mut |_| {},
        )
        .expect("движок должен загрузиться с отдельным tmpdir");
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&tmp).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        assert!(engine.info().databases_loaded);
        drop(engine);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn scanning_missing_file_returns_error() {
        let Some(db) = test_database_path() else {
            eprintln!("пропуск: базы ClamAV не найдены");
            return;
        };
        let engine = ClamEngine::load(&db, &ScanConfig::default()).unwrap();
        let missing = std::env::temp_dir().join("rustyclam-missing-file-xyz.bin");
        assert!(engine.scan_file(&missing).is_err());
    }
}
