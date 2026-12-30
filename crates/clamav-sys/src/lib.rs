pub mod clamav;
pub mod freshclam;

pub use clamav::*;
pub use freshclam::*;

pub const HAS_LIBFRESHCLAM: bool = cfg!(has_libfreshclam);

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    #[test]
    fn clamav_constants_match_headers() {
        assert_eq!(CL_CLEAN, 0);
        assert_eq!(CL_SUCCESS, 0);
        assert_eq!(CL_VIRUS, 1);
        assert_eq!(CL_ENULLARG, 2);
        assert_eq!(CL_EOPEN, 8);
        assert_eq!(CL_EMEM, 20);
        assert_eq!(CL_ETIMEOUT, 21);
        assert_eq!(CL_VERIFIED, 33);
        assert_eq!(CL_ERROR, 34);
        assert_eq!(CL_ELAST_ERROR, 35);
        assert_eq!(CL_VERDICT_NOTHING_FOUND, 0);
        assert_eq!(CL_VERDICT_TRUSTED, 1);
        assert_eq!(CL_VERDICT_STRONG_INDICATOR, 2);
        assert_eq!(CL_VERDICT_POTENTIALLY_UNWANTED, 3);
        assert_eq!(CL_INIT_DEFAULT, 0);
        assert_eq!(CL_DB_STDOPT, 8202);
        assert_eq!(CL_COUNTSIGS_ALL, 3);
        assert_eq!(CL_ENGINE_MAX_SCANTIME, 31);
        assert_eq!(CL_ENGINE_FIPS_LIMITS, 39);
        assert_eq!(CL_SCAN_GENERAL_ALLMATCHES, 0x1);
        assert_eq!(CL_SCAN_GENERAL_HEURISTICS, 0x4);
        assert_eq!(CL_SCAN_HEURISTIC_BROKEN_MEDIA, 0x2000);
        assert_eq!(std::mem::size_of::<cl_scan_options>(), 20);
    }

    #[test]
    fn freshclam_constants_match_headers() {
        assert_eq!(FC_SUCCESS, 0);
        assert_eq!(FC_UPTODATE, 1);
        assert_eq!(FC_EINIT, 2);
        assert_eq!(FC_ECONNECTION, 5);
        assert_eq!(FC_EDBDIRACCESS, 10);
        assert_eq!(FC_EFAILEDUPDATE, 14);
        assert_eq!(FC_ERROR, 19);
        assert_eq!(FC_CONFIG_MSG_DEBUG, 0x1);
        assert_eq!(FC_CONFIG_MSG_VERBOSE, 0x2);
        assert_eq!(FC_CONFIG_MSG_QUIET, 0x4);
        assert_eq!(FC_CONFIG_MSG_NOWARN, 0x8);
        assert_eq!(FC_CONFIG_MSG_STDOUT, 0x10);
        assert_eq!(FC_CONFIG_MSG_SHOWPROGRESS, 0x20);
        assert_eq!(FC_CONFIG_LOG_SYSLOG, 0x10);
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn fc_config_layout_matches_header() {
        assert_eq!(std::mem::size_of::<fc_config>(), 128);
        assert_eq!(offset_of!(fc_config, msg_flags), 0);
        assert_eq!(offset_of!(fc_config, log_flags), 4);
        assert_eq!(offset_of!(fc_config, max_log_size), 8);
        assert_eq!(offset_of!(fc_config, max_attempts), 16);
        assert_eq!(offset_of!(fc_config, connect_timeout), 20);
        assert_eq!(offset_of!(fc_config, request_timeout), 24);
        assert_eq!(offset_of!(fc_config, compress_local_database), 28);
        assert_eq!(offset_of!(fc_config, log_file), 32);
        assert_eq!(offset_of!(fc_config, log_facility), 40);
        assert_eq!(offset_of!(fc_config, local_ip), 48);
        assert_eq!(offset_of!(fc_config, user_agent), 56);
        assert_eq!(offset_of!(fc_config, proxy_server), 64);
        assert_eq!(offset_of!(fc_config, proxy_port), 72);
        assert_eq!(offset_of!(fc_config, proxy_username), 80);
        assert_eq!(offset_of!(fc_config, proxy_password), 88);
        assert_eq!(offset_of!(fc_config, database_directory), 96);
        assert_eq!(offset_of!(fc_config, temp_directory), 104);
        assert_eq!(offset_of!(fc_config, certs_directory), 112);
        assert_eq!(offset_of!(fc_config, fips_limits), 120);
    }
}
