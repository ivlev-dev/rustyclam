use crate::types::ScanEvent;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const HELPER_SOCKET_DEFAULT: &str = "/run/rustyclam/helper.sock";

/// Область привилегированного скана, которую помощник определяет сам:
/// домашний каталог пользователя-клиента или весь диск.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivilegedScanScope {
    Home,
    System,
}

/// Запрос к привилегированному помощнику по Unix-сокету `/run/rustyclam/helper.sock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HelperRequest {
    Scan {
        id: String,
        scope: PrivilegedScanScope,
        #[serde(with = "crate::path_serde::vec")]
        exclude_paths: Vec<PathBuf>,
        max_file_size_mb: u64,
        scan_archives: bool,
        heuristic: bool,
        follow_symlinks: bool,
    },
    Cancel {
        id: String,
    },
    Ping,
}

/// Ответ/событие помощника по тому же соединению (JSON-строки).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HelperMessage {
    Ack,
    Pong,
    Event { event: ScanEvent },
    Error { message: String },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ScanConfig, ScanEvent};

    #[test]
    fn helper_request_roundtrip() {
        let request = HelperRequest::Scan {
            id: String::from("scan-1"),
            scope: PrivilegedScanScope::Home,
            exclude_paths: vec![PathBuf::from("/home/user/.cache")],
            max_file_size_mb: 4096,
            scan_archives: true,
            heuristic: true,
            follow_symlinks: false,
        };
        let json = serde_json::to_string(&request).unwrap();
        let parsed: HelperRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, request);
    }

    #[test]
    fn helper_message_roundtrip() {
        let message = HelperMessage::Event {
            event: ScanEvent::Started {
                total_files: 42,
                targets: vec![PathBuf::from("/")],
            },
        };
        let json = serde_json::to_string(&message).unwrap();
        let parsed: HelperMessage = serde_json::from_str(&json).unwrap();
        match parsed {
            HelperMessage::Event {
                event: ScanEvent::Started { total_files, .. },
            } => assert_eq!(total_files, 42),
            other => panic!("unexpected message: {other:?}"),
        }
        let _ = ScanConfig::default();
    }
}
