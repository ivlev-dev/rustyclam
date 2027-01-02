use crate::types::{
    ActiveScanInfo, AppSettings, EngineInfo, Language, QuarantineEntry, ScanConfig, ScanEvent,
    ScanReport, UpdateOutcome, UpdateProgress,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    Status,
    Subscribe,
    Scan {
        id: String,
        #[serde(with = "crate::path_serde::vec")]
        targets: Vec<PathBuf>,
        config: ScanConfig,
    },
    Cancel {
        id: String,
    },
    Update,
    SetConfig {
        config: DaemonConfig,
    },
    GetSettings,
    SaveSettings {
        settings: AppSettings,
    },
    QuarantineList,
    QuarantineAdd {
        #[serde(with = "crate::path_serde")]
        path: PathBuf,
        signature: String,
    },
    QuarantineRestore {
        id: String,
    },
    QuarantineDelete {
        id: String,
    },
    HistoryList,
    HistoryDelete {
        id: String,
    },
    HistoryClear,
    ScanPath {
        #[serde(with = "crate::path_serde")]
        path: PathBuf,
        config: Option<ScanConfig>,
    },
    SystemReports,
}

fn default_notifications() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonConfig {
    #[serde(with = "crate::path_serde")]
    pub database_path: PathBuf,
    pub scan: ScanConfig,
    pub realtime_protection: bool,
    pub language: Language,
    pub scan_threads: u32,
    pub realtime_threads: u32,
    pub auto_update: bool,
    pub update_interval_hours: u32,
    #[serde(default = "default_notifications")]
    pub notifications: bool,
}

impl DaemonConfig {
    pub fn from_settings(settings: &AppSettings, database_path: PathBuf) -> Self {
        DaemonConfig {
            database_path,
            scan: ScanConfig::from(&settings.scan),
            realtime_protection: settings.realtime_protection,
            language: settings.language,
            scan_threads: settings.scan_threads.clamp(1, 32),
            realtime_threads: settings.realtime_threads.clamp(1, 16),
            auto_update: settings.auto_update,
            update_interval_hours: settings.update_interval_hours.clamp(1, 168),
            notifications: settings.notifications,
        }
    }

    pub fn engine_differs(&self, other: &DaemonConfig) -> bool {
        self.database_path != other.database_path
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum EngineStatusWire {
    Loading { percent: Option<u8> },
    Ready { info: EngineInfo },
    Unavailable { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemStatus {
    pub helper_active: bool,
    pub updating: bool,
    pub auto_update: bool,
    pub update_interval_hours: u32,
    pub last_update_check: Option<DateTime<Utc>>,
    pub database_age_secs: Option<u64>,
}

impl Default for SystemStatus {
    fn default() -> Self {
        SystemStatus {
            helper_active: false,
            updating: false,
            auto_update: true,
            update_interval_hours: 24,
            last_update_check: None,
            database_age_secs: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RealtimeEvent {
    Quarantined {
        #[serde(with = "crate::path_serde")]
        path: PathBuf,
        signature: String,
        file_name: String,
    },
    QuarantineFailed {
        #[serde(with = "crate::path_serde")]
        path: PathBuf,
        signature: String,
        error: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    pub infected: bool,
    pub signature: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ServerMessage {
    Engine {
        status: EngineStatusWire,
    },
    Status {
        engine: EngineStatusWire,
        system: SystemStatus,
    },
    Scan {
        event: ScanEvent,
    },
    ScanState {
        scan: Option<ActiveScanInfo>,
    },
    UpdateProgress {
        progress: UpdateProgress,
    },
    UpdateFinished {
        result: Result<UpdateOutcome, String>,
    },
    Realtime {
        event: RealtimeEvent,
    },
    Settings {
        settings: AppSettings,
    },
    QuarantineList {
        entries: Vec<QuarantineEntry>,
    },
    QuarantineAdded {
        entry: QuarantineEntry,
    },
    QuarantineRestored {
        #[serde(with = "crate::path_serde")]
        path: PathBuf,
    },
    History {
        reports: Vec<ScanReport>,
    },
    Reports {
        reports: Vec<ScanReport>,
    },
    Verdict {
        verdict: Verdict,
    },
    Ack,
    Error {
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ActiveScanInfo, AppSettings, Detection, ScanStatus};

    #[test]
    fn request_roundtrip() {
        let request = Request::Scan {
            id: "scan-1".to_string(),
            targets: vec![PathBuf::from("/tmp")],
            config: ScanConfig::default(),
        };
        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains("\"type\":\"scan\""));
        let decoded: Request = serde_json::from_str(&json).unwrap();
        match decoded {
            Request::Scan { id, targets, .. } => {
                assert_eq!(id, "scan-1");
                assert_eq!(targets, vec![PathBuf::from("/tmp")]);
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn new_requests_roundtrip() {
        let requests = vec![
            Request::GetSettings,
            Request::SaveSettings {
                settings: AppSettings::default(),
            },
            Request::QuarantineList,
            Request::QuarantineAdd {
                path: PathBuf::from("/tmp/bad"),
                signature: String::from("Sig"),
            },
            Request::QuarantineRestore {
                id: String::from("id"),
            },
            Request::QuarantineDelete {
                id: String::from("id"),
            },
            Request::HistoryList,
            Request::HistoryDelete {
                id: String::from("id"),
            },
            Request::HistoryClear,
            Request::ScanPath {
                path: PathBuf::from("/tmp/file"),
                config: None,
            },
            Request::SystemReports,
        ];
        for request in requests {
            let json = serde_json::to_string(&request).unwrap();
            let decoded: Request = serde_json::from_str(&json).unwrap();
            assert_eq!(
                serde_json::to_string(&decoded).unwrap(),
                json,
                "roundtrip mismatch for {json}"
            );
        }
    }

    #[test]
    fn server_messages_roundtrip() {
        let messages = vec![
            ServerMessage::Engine {
                status: EngineStatusWire::Loading { percent: Some(42) },
            },
            ServerMessage::Status {
                engine: EngineStatusWire::Unavailable {
                    message: String::from("no db"),
                },
                system: SystemStatus::default(),
            },
            ServerMessage::Ack,
            ServerMessage::Realtime {
                event: RealtimeEvent::Quarantined {
                    path: PathBuf::from("/home/user/Downloads/bad.exe"),
                    signature: "Win.Test".to_string(),
                    file_name: "bad.exe".to_string(),
                },
            },
            ServerMessage::Scan {
                event: ScanEvent::Detected {
                    detection: Detection {
                        path: PathBuf::from("/tmp/eicar.com"),
                        signature: "Eicar-Test-Signature".to_string(),
                    },
                },
            },
            ServerMessage::ScanState { scan: None },
            ServerMessage::ScanState {
                scan: Some(ActiveScanInfo {
                    id: String::from("scan-1"),
                    targets: vec![PathBuf::from("/tmp")],
                    total_files: Some(10),
                    done: 4,
                    bytes: 1024,
                    current: PathBuf::from("/tmp/file"),
                    detections: vec![Detection {
                        path: PathBuf::from("/tmp/eicar.com"),
                        signature: "Eicar-Test-Signature".to_string(),
                    }],
                    errors: 1,
                }),
            },
            ServerMessage::UpdateFinished {
                result: Err("network down".to_string()),
            },
            ServerMessage::UpdateFinished {
                result: Ok(UpdateOutcome {
                    updated: true,
                    database_version: None,
                    signatures: Some(10),
                    message: "updated".to_string(),
                }),
            },
            ServerMessage::Verdict {
                verdict: Verdict {
                    infected: true,
                    signature: Some(String::from("Eicar-Test-Signature")),
                    error: None,
                },
            },
            ServerMessage::Settings {
                settings: AppSettings::default(),
            },
            ServerMessage::QuarantineList { entries: vec![] },
            ServerMessage::History { reports: vec![] },
            ServerMessage::Reports { reports: vec![] },
        ];
        for message in messages {
            let json = serde_json::to_string(&message).unwrap();
            let decoded: ServerMessage = serde_json::from_str(&json).unwrap();
            assert_eq!(
                serde_json::to_string(&decoded).unwrap(),
                json,
                "roundtrip mismatch for {json}"
            );
        }
    }

    #[test]
    fn scan_event_status_serializes() {
        let event = ScanEvent::Finished {
            report: ScanReport {
                id: "x".to_string(),
                started_at: chrono::Utc::now(),
                finished_at: chrono::Utc::now(),
                duration_ms: 1,
                targets: vec![PathBuf::from("/tmp")],
                files_scanned: 0,
                bytes_scanned: 0,
                detections: Vec::new(),
                errors: 0,
                status: ScanStatus::Clean,
                engine_version: "1.5.5".to_string(),
                database_version: "1".to_string(),
                signatures: 1,
            },
        };
        let message = ServerMessage::Scan { event };
        let json = serde_json::to_string(&message).unwrap();
        let decoded: ServerMessage = serde_json::from_str(&json).unwrap();
        assert!(matches!(
            decoded,
            ServerMessage::Scan {
                event: ScanEvent::Finished { .. }
            }
        ));
    }

    #[test]
    fn from_settings_copies_threads_and_clamps() {
        let mut settings = AppSettings {
            scan_threads: 6,
            realtime_threads: 3,
            ..AppSettings::default()
        };
        let config = DaemonConfig::from_settings(&settings, PathBuf::from("/var/lib/clamav"));
        assert_eq!(config.scan_threads, 6);
        assert_eq!(config.realtime_threads, 3);

        settings.scan_threads = 0;
        settings.realtime_threads = 999;
        let config = DaemonConfig::from_settings(&settings, PathBuf::from("/var/lib/clamav"));
        assert_eq!(config.scan_threads, 1);
        assert_eq!(config.realtime_threads, 16);
    }

    #[test]
    fn from_settings_copies_notifications() {
        let mut settings = AppSettings {
            notifications: false,
            ..AppSettings::default()
        };
        let config = DaemonConfig::from_settings(&settings, PathBuf::from("/var/lib/clamav"));
        assert!(!config.notifications);
        settings.notifications = true;
        let config = DaemonConfig::from_settings(&settings, PathBuf::from("/var/lib/clamav"));
        assert!(config.notifications);
    }

    #[test]
    fn config_without_notifications_deserializes_as_enabled() {
        let json = r#"{
            "database_path": "/var/lib/clamav",
            "scan": {
                "max_file_size_mb": 100,
                "max_file_count": 1000,
                "max_recursion": 10,
                "scan_archives": true,
                "heuristic": true,
                "follow_symlinks": false,
                "exclude_paths": []
            },
            "realtime_protection": true,
            "language": "ru",
            "scan_threads": 4,
            "realtime_threads": 2,
            "auto_update": true,
            "update_interval_hours": 24
        }"#;
        let config: DaemonConfig = serde_json::from_str(json).unwrap();
        assert!(config.notifications);

        let serialized = serde_json::to_string(&config).unwrap();
        assert!(serialized.contains("\"notifications\":true"));
        let roundtrip: DaemonConfig = serde_json::from_str(&serialized).unwrap();
        assert_eq!(roundtrip, config);
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_paths_roundtrip_and_legacy_strings_still_parse() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        let raw = PathBuf::from(OsString::from_vec(vec![b'/', b't', b'm', b'p', b'/', 0xff]));
        let request = Request::ScanPath {
            path: raw.clone(),
            config: None,
        };
        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains("unix_bytes"));
        let decoded: Request = serde_json::from_str(&json).unwrap();
        match decoded {
            Request::ScanPath { path, .. } => assert_eq!(path, raw),
            other => panic!("unexpected: {other:?}"),
        }
        let legacy: Request =
            serde_json::from_str(r#"{"type":"scan_path","path":"/tmp/file"}"#).unwrap();
        match legacy {
            Request::ScanPath { path, .. } => assert_eq!(path, PathBuf::from("/tmp/file")),
            other => panic!("unexpected: {other:?}"),
        }
        let settings = AppSettings {
            database_path: Some(raw.clone()),
            scan: crate::types::ScanSettings {
                exclude_paths: vec![raw.clone()],
                ..crate::types::ScanSettings::default()
            },
            ..AppSettings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let decoded: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, settings);
        let legacy_settings: AppSettings = serde_json::from_str(
            r#"{"database_path":"/var/lib/clamav","scan":{"exclude_paths":["/tmp/x"]}}"#,
        )
        .unwrap();
        assert_eq!(
            legacy_settings.database_path,
            Some(PathBuf::from("/var/lib/clamav"))
        );
        assert_eq!(
            legacy_settings.scan.exclude_paths,
            vec![PathBuf::from("/tmp/x")]
        );
    }

    #[test]
    fn config_engine_differs_only_for_database_path() {
        let base = DaemonConfig {
            database_path: PathBuf::from("/var/lib/clamav"),
            scan: ScanConfig::default(),
            realtime_protection: true,
            language: Language::Ru,
            scan_threads: 4,
            realtime_threads: 2,
            auto_update: true,
            update_interval_hours: 24,
            notifications: true,
        };
        let mut other = base.clone();
        other.realtime_protection = false;
        other.language = Language::En;
        other.scan_threads = 8;
        other.realtime_threads = 4;
        other.scan.scan_archives = !other.scan.scan_archives;
        other.scan.heuristic = !other.scan.heuristic;
        other.scan.follow_symlinks = !other.scan.follow_symlinks;
        other.scan.max_file_size_mb += 1;
        other.scan.exclude_paths.push(PathBuf::from("/tmp/skip"));
        assert!(!base.engine_differs(&other));

        let mut third = base.clone();
        third.database_path = PathBuf::from("/tmp/db");
        assert!(base.engine_differs(&third));
    }
}
