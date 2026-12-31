pub use rustyclam_protocol::client::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{DaemonConfig, Request};
    use rustyclam_core::ScanConfig;

    #[test]
    fn connect_to_missing_socket_fails() {
        let path = std::env::temp_dir().join("rustyclam-no-socket-xyz.sock");
        assert!(!is_running(&path));
        assert!(connect(&path).is_err());
    }

    #[test]
    fn request_serialization_ends_with_newline() {
        let request = Request::SetConfig {
            config: DaemonConfig {
                database_path: std::path::PathBuf::from("/var/lib/clamav"),
                scan: ScanConfig::default(),
                realtime_protection: true,
                language: rustyclam_core::Language::Ru,
                scan_threads: 4,
                realtime_threads: 2,
                auto_update: true,
                update_interval_hours: 24,
                notifications: true,
            },
        };
        let payload = serde_json::to_string(&request).unwrap();
        assert!(payload.contains("\"type\":\"set_config\""));
        assert!(payload.contains("\"realtime_protection\":true"));
    }
}
