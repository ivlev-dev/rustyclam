#![allow(non_camel_case_types, non_upper_case_globals, dead_code)]

use std::ffi::{c_char, c_int, c_void};

pub type fc_error_t = c_int;

pub const FC_SUCCESS: fc_error_t = 0;
pub const FC_UPTODATE: fc_error_t = 1;
pub const FC_EINIT: fc_error_t = 2;
pub const FC_EDIRECTORY: fc_error_t = 3;
pub const FC_EFILE: fc_error_t = 4;
pub const FC_ECONNECTION: fc_error_t = 5;
pub const FC_EEMPTYFILE: fc_error_t = 6;
pub const FC_EBADCVD: fc_error_t = 7;
pub const FC_ETESTFAIL: fc_error_t = 8;
pub const FC_ECONFIG: fc_error_t = 9;
pub const FC_EDBDIRACCESS: fc_error_t = 10;
pub const FC_EFAILEDGET: fc_error_t = 11;
pub const FC_EMIRRORNOTSYNC: fc_error_t = 12;
pub const FC_ELOGGING: fc_error_t = 13;
pub const FC_EFAILEDUPDATE: fc_error_t = 14;
pub const FC_EMEM: fc_error_t = 15;
pub const FC_EARG: fc_error_t = 16;
pub const FC_EFORBIDDEN: fc_error_t = 17;
pub const FC_ERETRYLATER: fc_error_t = 18;
pub const FC_ERROR: fc_error_t = 19;

pub const FC_CONFIG_MSG_DEBUG: u32 = 0x1;
pub const FC_CONFIG_MSG_VERBOSE: u32 = 0x2;
pub const FC_CONFIG_MSG_QUIET: u32 = 0x4;
pub const FC_CONFIG_MSG_NOWARN: u32 = 0x8;
pub const FC_CONFIG_MSG_STDOUT: u32 = 0x10;
pub const FC_CONFIG_MSG_SHOWPROGRESS: u32 = 0x20;

pub const FC_CONFIG_LOG_VERBOSE: u32 = 0x1;
pub const FC_CONFIG_LOG_NOWARN: u32 = 0x2;
pub const FC_CONFIG_LOG_TIME: u32 = 0x4;
pub const FC_CONFIG_LOG_ROTATE: u32 = 0x8;
pub const FC_CONFIG_LOG_SYSLOG: u32 = 0x10;

#[repr(C)]
pub struct fc_config {
    pub msg_flags: u32,
    pub log_flags: u32,
    pub max_log_size: u64,
    pub max_attempts: u32,
    pub connect_timeout: u32,
    pub request_timeout: u32,
    pub compress_local_database: u32,
    pub log_file: *const c_char,
    pub log_facility: *const c_char,
    pub local_ip: *const c_char,
    pub user_agent: *const c_char,
    pub proxy_server: *const c_char,
    pub proxy_port: u16,
    pub proxy_username: *const c_char,
    pub proxy_password: *const c_char,
    pub database_directory: *const c_char,
    pub temp_directory: *const c_char,
    pub certs_directory: *const c_char,
    pub fips_limits: bool,
}

pub type fccb_download_complete =
    Option<unsafe extern "C" fn(db_filename: *const c_char, context: *mut c_void) -> fc_error_t>;

unsafe extern "C" {
    pub fn fc_strerror(fcerror: fc_error_t) -> *const c_char;
    pub fn fc_initialize(config: *mut fc_config) -> fc_error_t;
    pub fn fc_cleanup();
    pub fn fc_prune_database_directory(
        database_list: *mut *mut c_char,
        n_databases: u32,
    ) -> fc_error_t;
    pub fn fc_test_database(db_filename: *const c_char, bytecode_enabled: c_int) -> fc_error_t;
    pub fn fc_dns_query_update_info(
        dns_update_info_server: *const c_char,
        dns_update_info: *mut *mut c_char,
        new_version: *mut *mut c_char,
    ) -> fc_error_t;
    pub fn fc_download_url_database(
        url_database: *const c_char,
        context: *mut c_void,
        updated: *mut c_int,
    ) -> fc_error_t;
    pub fn fc_download_url_databases(
        url_database_list: *mut *mut c_char,
        n_url_databases: u32,
        context: *mut c_void,
        updated: *mut u32,
    ) -> fc_error_t;
    pub fn fc_update_database(
        database: *const c_char,
        server_list: *mut *mut c_char,
        n_servers: u32,
        private_mirror: c_int,
        dns_update_info: *const c_char,
        scripted_updates: c_int,
        context: *mut c_void,
        updated: *mut c_int,
    ) -> fc_error_t;
    pub fn fc_update_databases(
        database_list: *mut *mut c_char,
        n_databases: u32,
        server_list: *mut *mut c_char,
        n_servers: u32,
        private_mirror: c_int,
        dns_update_info: *const c_char,
        scripted_updates: c_int,
        context: *mut c_void,
        n_updated: *mut u32,
    ) -> fc_error_t;
    pub fn fc_set_fccb_download_complete(callback: fccb_download_complete);
}
