use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("ClamAV error: {0}")]
    ClamAv(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("file already exists: {}", .0.display())]
    AlreadyExists(PathBuf),
    #[error("entry not found: {0}")]
    NotFound(String),
    #[error("operation cancelled")]
    Cancelled,
    #[error("could not determine application directories")]
    NoProjectDirs,
    #[error("cryptography error")]
    Crypto,
    #[error("database update failed: {0}")]
    Update(String),
    #[error("cannot restore entry: {0}")]
    Restore(String),
    #[error("settings file is corrupted; backup saved to {}", .0.display())]
    CorruptedSettings(PathBuf),
}

pub type Result<T> = std::result::Result<T, CoreError>;
