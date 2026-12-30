use rustyclam_core::{
    AppSettings, EngineInfo, Language, ScanConfig, ScanEvent, UpdateOutcome, UpdateProgress,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    Status,
    Subscribe,
    Scan {
        id: String,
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonConfig {
    pub database_path: PathBuf,
    pub scan: ScanConfig,
    pub realtime_protection: bool,
    pub language: Language,
    pub scan_threads: u32,
    pub realtime_threads: u32,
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
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RealtimeEvent {
    Quarantined {
        path: PathBuf,
        signature: String,
        file_name: String,
    },
    QuarantineFailed {
        path: PathBuf,
        signature: String,
        error: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ServerMessage {
    Engine { status: EngineStatusWire },
    Scan { event: ScanEvent },
    UpdateProgress { progress: UpdateProgress },
    UpdateFinished { result: Result<UpdateOutcome, String> },
    Realtime { event: RealtimeEvent },
    Ack,
    Error { message: String },
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustyclam_core::{AppSettings, Detection, ScanStatus};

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
    fn server_messages_roundtrip() {
        let messages = vec![
            ServerMessage::Engine {
                status: EngineStatusWire::Loading { percent: Some(42) },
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
            report: rustyclam_core::ScanReport {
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
        assert!(matches!(decoded, ServerMessage::Scan { event: ScanEvent::Finished { .. } }));
    }

    #[test]
    fn from_settings_copies_threads_and_clamps() {
        let mut settings = AppSettings::default();
        settings.scan_threads = 6;
        settings.realtime_threads = 3;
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
    fn config_engine_differs_only_for_database_path() {
        let base = DaemonConfig {
            database_path: PathBuf::from("/var/lib/clamav"),
            scan: ScanConfig::default(),
            realtime_protection: true,
            language: Language::Ru,
            scan_threads: 4,
            realtime_threads: 2,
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
