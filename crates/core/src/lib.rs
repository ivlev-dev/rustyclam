pub mod clamav;
pub mod error;
mod fsutil;
pub mod history;
pub mod notify;
pub mod paths;
pub mod quarantine;
pub mod scanner;
pub mod settings;
pub mod types;
pub mod updater;

pub use clamav::{ClamEngine, FileScanResult, count_signatures, library_version};
pub use error::{CoreError, Result};
pub use history::{HistoryStore, MAX_HISTORY_ENTRIES};
pub use notify::{DesktopNotifier, NoopNotifier, Notifier};
pub use paths::{
    AppPaths, certs_directory_candidates, database_path_candidates, default_database_path,
    find_certs_directory, quick_scan_targets, realtime_watch_targets,
};
pub use quarantine::Quarantine;
pub use scanner::{
    ScanRequest, collect_files, collect_files_cancellable, new_scan_id, scan, scan_with_engine,
    scan_with_engine_parallel,
};
pub use settings::SettingsStore;
pub use types::*;
pub use updater::update_databases;
