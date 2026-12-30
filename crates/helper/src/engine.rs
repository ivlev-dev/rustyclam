use rustyclam_core::{ClamEngine, ScanConfig};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LOAD_RETRY_BACKOFF: Duration = Duration::from_secs(30);

pub struct EngineProvider {
    database_path: std::path::PathBuf,
    engine: Mutex<Option<Arc<ClamEngine>>>,
    load_lock: Mutex<()>,
    last_failure: Mutex<Option<(Instant, String)>>,
}

impl EngineProvider {
    pub fn new(database_path: std::path::PathBuf) -> Self {
        EngineProvider {
            database_path,
            engine: Mutex::new(None),
            load_lock: Mutex::new(()),
            last_failure: Mutex::new(None),
        }
    }

    pub fn try_get(&self) -> Option<Arc<ClamEngine>> {
        let guard = self
            .engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.clone()
    }

    pub fn get(&self) -> Result<Arc<ClamEngine>, String> {
        if let Some(engine) = self.try_get() {
            return Ok(engine);
        }
        let _load_guard = self
            .load_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(engine) = self.try_get() {
            return Ok(engine);
        }
        {
            let failure = self
                .last_failure
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some((timestamp, message)) = failure.as_ref()
                && timestamp.elapsed() < LOAD_RETRY_BACKOFF
            {
                return Err(message.clone());
            }
        }
        crate::log::info(&format!(
            "загрузка базы ClamAV из {}",
            self.database_path.display()
        ));
        let load_config = ScanConfig {
            max_file_size_mb: 100,
            scan_archives: true,
            heuristic: true,
            ..ScanConfig::default()
        };
        let mut last_percent: i32 = -25;
        let mut progress = |fraction: f32| {
            let percent = (fraction.clamp(0.0, 1.0) * 100.0).round() as i32;
            if percent >= 100 || percent - last_percent >= 25 {
                last_percent = percent;
                crate::log::info(&format!("загрузка базы ClamAV: {percent}%"));
            }
        };
        match ClamEngine::load_with_progress(&self.database_path, &load_config, &mut progress) {
            Ok(engine) => {
                let engine = Arc::new(engine);
                let mut guard = self
                    .engine
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *guard = Some(engine.clone());
                let mut failure = self
                    .last_failure
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *failure = None;
                let info = engine.info();
                crate::log::info(&format!(
                    "движок ClamAV загружен: версия {}, база {}, сигнатур {}",
                    info.clamav_version, info.database_version, info.signatures
                ));
                Ok(engine)
            }
            Err(error) => {
                let message = error.to_string();
                let now = Instant::now();
                let mut failure = self
                    .last_failure
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let should_log = match failure.as_ref() {
                    Some((timestamp, previous)) => {
                        previous != &message
                            || now.saturating_duration_since(*timestamp) >= Duration::from_secs(60)
                    }
                    None => true,
                };
                *failure = Some((now, message.clone()));
                drop(failure);
                if should_log {
                    crate::log::error(&format!("не удалось загрузить базу ClamAV: {message}"));
                }
                Err(message)
            }
        }
    }
}
