#![allow(non_camel_case_types, non_upper_case_globals, dead_code)]

use std::ffi::{c_char, c_int, c_longlong, c_uint, c_void};

pub type cl_error_t = c_int;
pub type cl_verdict_t = c_int;
pub type cl_engine_field = c_int;

pub const CL_CLEAN: cl_error_t = 0;
pub const CL_SUCCESS: cl_error_t = 0;
pub const CL_VIRUS: cl_error_t = 1;
pub const CL_ENULLARG: cl_error_t = 2;
pub const CL_EARG: cl_error_t = 3;
pub const CL_EMALFDB: cl_error_t = 4;
pub const CL_ECVD: cl_error_t = 5;
pub const CL_EVERIFY: cl_error_t = 6;
pub const CL_EUNPACK: cl_error_t = 7;
pub const CL_EOPEN: cl_error_t = 8;
pub const CL_ECREAT: cl_error_t = 9;
pub const CL_EUNLINK: cl_error_t = 10;
pub const CL_ESTAT: cl_error_t = 11;
pub const CL_EREAD: cl_error_t = 12;
pub const CL_ESEEK: cl_error_t = 13;
pub const CL_EWRITE: cl_error_t = 14;
pub const CL_EDUP: cl_error_t = 15;
pub const CL_EACCES: cl_error_t = 16;
pub const CL_ETMPFILE: cl_error_t = 17;
pub const CL_ETMPDIR: cl_error_t = 18;
pub const CL_EMAP: cl_error_t = 19;
pub const CL_EMEM: cl_error_t = 20;
pub const CL_ETIMEOUT: cl_error_t = 21;
pub const CL_BREAK: cl_error_t = 22;
pub const CL_EMAXREC: cl_error_t = 23;
pub const CL_EMAXSIZE: cl_error_t = 24;
pub const CL_EMAXFILES: cl_error_t = 25;
pub const CL_EFORMAT: cl_error_t = 26;
pub const CL_EPARSE: cl_error_t = 27;
pub const CL_EBYTECODE: cl_error_t = 28;
pub const CL_EBYTECODE_TESTFAIL: cl_error_t = 29;
pub const CL_ELOCK: cl_error_t = 30;
pub const CL_EBUSY: cl_error_t = 31;
pub const CL_ESTATE: cl_error_t = 32;
pub const CL_VERIFIED: cl_error_t = 33;
pub const CL_ERROR: cl_error_t = 34;
pub const CL_ELAST_ERROR: cl_error_t = 35;

pub const CL_VERDICT_NOTHING_FOUND: cl_verdict_t = 0;
pub const CL_VERDICT_TRUSTED: cl_verdict_t = 1;
pub const CL_VERDICT_STRONG_INDICATOR: cl_verdict_t = 2;
pub const CL_VERDICT_POTENTIALLY_UNWANTED: cl_verdict_t = 3;

pub const CL_INIT_DEFAULT: c_uint = 0;

pub const CL_DB_PHISHING: c_uint = 0x2;
pub const CL_DB_PHISHING_URLS: c_uint = 0x8;
pub const CL_DB_PUA: c_uint = 0x10;
pub const CL_DB_CVDNOTMP: c_uint = 0x20;
pub const CL_DB_OFFICIAL: c_uint = 0x40;
pub const CL_DB_PUA_MODE: c_uint = 0x80;
pub const CL_DB_PUA_INCLUDE: c_uint = 0x100;
pub const CL_DB_PUA_EXCLUDE: c_uint = 0x200;
pub const CL_DB_COMPILED: c_uint = 0x400;
pub const CL_DB_DIRECTORY: c_uint = 0x800;
pub const CL_DB_OFFICIAL_ONLY: c_uint = 0x1000;
pub const CL_DB_BYTECODE: c_uint = 0x2000;
pub const CL_DB_SIGNED: c_uint = 0x4000;
pub const CL_DB_BYTECODE_UNSIGNED: c_uint = 0x8000;
pub const CL_DB_UNSIGNED: c_uint = 0x10000;
pub const CL_DB_BYTECODE_STATS: c_uint = 0x20000;
pub const CL_DB_ENHANCED: c_uint = 0x40000;
pub const CL_DB_PCRE_STATS: c_uint = 0x80000;
pub const CL_DB_YARA_EXCLUDE: c_uint = 0x100000;
pub const CL_DB_YARA_ONLY: c_uint = 0x200000;
pub const CL_DB_FIPS_LIMITS: c_uint = 0x400000;
pub const CL_DB_STDOPT: c_uint = CL_DB_PHISHING | CL_DB_PHISHING_URLS | CL_DB_BYTECODE;

pub const CL_COUNTSIGS_OFFICIAL: c_uint = 0x1;
pub const CL_COUNTSIGS_UNOFFICIAL: c_uint = 0x2;
pub const CL_COUNTSIGS_ALL: c_uint = CL_COUNTSIGS_OFFICIAL | CL_COUNTSIGS_UNOFFICIAL;

pub const CL_SCAN_GENERAL_ALLMATCHES: u32 = 0x1;
pub const CL_SCAN_GENERAL_COLLECT_METADATA: u32 = 0x2;
pub const CL_SCAN_GENERAL_HEURISTICS: u32 = 0x4;
pub const CL_SCAN_GENERAL_HEURISTIC_PRECEDENCE: u32 = 0x8;
pub const CL_SCAN_GENERAL_UNPRIVILEGED: u32 = 0x10;
pub const CL_SCAN_GENERAL_STORE_HTML_URIS: u32 = 0x20;
pub const CL_SCAN_GENERAL_STORE_PDF_URIS: u32 = 0x40;
pub const CL_SCAN_GENERAL_STORE_EXTRA_HASHES: u32 = 0x80;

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
pub const CL_SCAN_PARSE_IMAGE_FUZZY_HASH: u32 = 0x1000;

pub const CL_SCAN_HEURISTIC_BROKEN: u32 = 0x2;
pub const CL_SCAN_HEURISTIC_EXCEEDS_MAX: u32 = 0x4;
pub const CL_SCAN_HEURISTIC_PHISHING_SSL_MISMATCH: u32 = 0x8;
pub const CL_SCAN_HEURISTIC_PHISHING_CLOAK: u32 = 0x10;
pub const CL_SCAN_HEURISTIC_MACROS: u32 = 0x20;
pub const CL_SCAN_HEURISTIC_ENCRYPTED_ARCHIVE: u32 = 0x40;
pub const CL_SCAN_HEURISTIC_ENCRYPTED_DOC: u32 = 0x80;
pub const CL_SCAN_HEURISTIC_PARTITION_INTXN: u32 = 0x100;
pub const CL_SCAN_HEURISTIC_STRUCTURED: u32 = 0x200;
pub const CL_SCAN_HEURISTIC_STRUCTURED_SSN_NORMAL: u32 = 0x400;
pub const CL_SCAN_HEURISTIC_STRUCTURED_SSN_STRIPPED: u32 = 0x800;
pub const CL_SCAN_HEURISTIC_STRUCTURED_CC: u32 = 0x1000;
pub const CL_SCAN_HEURISTIC_BROKEN_MEDIA: u32 = 0x2000;

pub const CL_SCAN_MAIL_PARTIAL_MESSAGE: u32 = 0x1;

pub const CL_SCAN_DEV_COLLECT_SHA: u32 = 0x1;
pub const CL_SCAN_DEV_COLLECT_PERFORMANCE_INFO: u32 = 0x2;

pub const CL_ENGINE_MAX_SCANSIZE: cl_engine_field = 0;
pub const CL_ENGINE_MAX_FILESIZE: cl_engine_field = 1;
pub const CL_ENGINE_MAX_RECURSION: cl_engine_field = 2;
pub const CL_ENGINE_MAX_FILES: cl_engine_field = 3;
pub const CL_ENGINE_MIN_CC_COUNT: cl_engine_field = 4;
pub const CL_ENGINE_MIN_SSN_COUNT: cl_engine_field = 5;
pub const CL_ENGINE_PUA_CATEGORIES: cl_engine_field = 6;
pub const CL_ENGINE_DB_OPTIONS: cl_engine_field = 7;
pub const CL_ENGINE_DB_VERSION: cl_engine_field = 8;
pub const CL_ENGINE_DB_TIME: cl_engine_field = 9;
pub const CL_ENGINE_AC_ONLY: cl_engine_field = 10;
pub const CL_ENGINE_AC_MINDEPTH: cl_engine_field = 11;
pub const CL_ENGINE_AC_MAXDEPTH: cl_engine_field = 12;
pub const CL_ENGINE_TMPDIR: cl_engine_field = 13;
pub const CL_ENGINE_KEEPTMP: cl_engine_field = 14;
pub const CL_ENGINE_BYTECODE_SECURITY: cl_engine_field = 15;
pub const CL_ENGINE_BYTECODE_TIMEOUT: cl_engine_field = 16;
pub const CL_ENGINE_BYTECODE_MODE: cl_engine_field = 17;
pub const CL_ENGINE_MAX_EMBEDDEDPE: cl_engine_field = 18;
pub const CL_ENGINE_MAX_HTMLNORMALIZE: cl_engine_field = 19;
pub const CL_ENGINE_MAX_HTMLNOTAGS: cl_engine_field = 20;
pub const CL_ENGINE_MAX_SCRIPTNORMALIZE: cl_engine_field = 21;
pub const CL_ENGINE_MAX_ZIPTYPERCG: cl_engine_field = 22;
pub const CL_ENGINE_FORCETODISK: cl_engine_field = 23;
pub const CL_ENGINE_CACHE_SIZE: cl_engine_field = 24;
pub const CL_ENGINE_DISABLE_CACHE: cl_engine_field = 25;
pub const CL_ENGINE_DISABLE_PE_STATS: cl_engine_field = 26;
pub const CL_ENGINE_STATS_TIMEOUT: cl_engine_field = 27;
pub const CL_ENGINE_MAX_PARTITIONS: cl_engine_field = 28;
pub const CL_ENGINE_MAX_ICONSPE: cl_engine_field = 29;
pub const CL_ENGINE_MAX_RECHWP3: cl_engine_field = 30;
pub const CL_ENGINE_MAX_SCANTIME: cl_engine_field = 31;
pub const CL_ENGINE_PCRE_MATCH_LIMIT: cl_engine_field = 32;
pub const CL_ENGINE_PCRE_RECMATCH_LIMIT: cl_engine_field = 33;
pub const CL_ENGINE_PCRE_MAX_FILESIZE: cl_engine_field = 34;
pub const CL_ENGINE_DISABLE_PE_CERTS: cl_engine_field = 35;
pub const CL_ENGINE_PE_DUMPCERTS: cl_engine_field = 36;
pub const CL_ENGINE_CVDCERTSDIR: cl_engine_field = 37;
pub const CL_ENGINE_TMPDIR_RECURSION: cl_engine_field = 38;
pub const CL_ENGINE_FIPS_LIMITS: cl_engine_field = 39;

pub const CL_BYTECODE_TRUST_ALL: c_int = 0;
pub const CL_BYTECODE_TRUST_SIGNED: c_int = 1;
pub const CL_BYTECODE_TRUST_NOTHING: c_int = 2;

pub const CL_MSG_INFO_VERBOSE: c_int = 32;
pub const CL_MSG_WARN: c_int = 64;
pub const CL_MSG_ERROR: c_int = 128;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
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

pub type clcb_msg = Option<
    unsafe extern "C" fn(
        severity: c_int,
        fullmsg: *const c_char,
        msg: *const c_char,
        context: *mut c_void,
    ),
>;

pub type clcb_progress = Option<
    unsafe extern "C" fn(
        total_items: usize,
        now_completed: usize,
        context: *mut c_void,
    ) -> cl_error_t,
>;

pub type clcb_sigload = Option<
    unsafe extern "C" fn(
        r#type: *const c_char,
        name: *const c_char,
        custom: c_uint,
        context: *mut c_void,
    ) -> c_int,
>;

unsafe extern "C" {
    pub fn cl_init(initoptions: c_uint) -> cl_error_t;
    pub fn cl_retver() -> *const c_char;
    pub fn cl_retflevel() -> c_uint;
    pub fn cl_retdbdir() -> *const c_char;
    pub fn cl_strerror(clerror: cl_error_t) -> *const c_char;

    pub fn cl_engine_new() -> *mut cl_engine;
    pub fn cl_engine_free(engine: *mut cl_engine) -> cl_error_t;
    pub fn cl_engine_addref(engine: *mut cl_engine) -> cl_error_t;
    pub fn cl_engine_compile(engine: *mut cl_engine) -> cl_error_t;
    pub fn cl_engine_set_num(
        engine: *mut cl_engine,
        field: cl_engine_field,
        num: c_longlong,
    ) -> cl_error_t;
    pub fn cl_engine_get_num(
        engine: *const cl_engine,
        field: cl_engine_field,
        err: *mut c_int,
    ) -> c_longlong;

    pub fn cl_set_clcb_msg(callback: clcb_msg);
    pub fn cl_engine_set_clcb_sigload(
        engine: *mut cl_engine,
        callback: clcb_sigload,
        context: *mut c_void,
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

    pub fn cl_load(
        path: *const c_char,
        engine: *mut cl_engine,
        signo: *mut c_uint,
        dboptions: c_uint,
    ) -> cl_error_t;
    pub fn cl_countsigs(path: *const c_char, countoptions: c_uint, sigs: *mut c_uint)
    -> cl_error_t;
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
