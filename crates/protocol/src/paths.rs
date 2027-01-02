use directories::ProjectDirs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub runtime_dir: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Option<Self> {
        if let Some(root) = std::env::var_os("RUSTYCLAM_HOME") {
            return Some(Self::with_root(PathBuf::from(root)));
        }
        let dirs = ProjectDirs::from("", "", "rustyclam")?;
        let data_dir = dirs.data_dir().to_path_buf();
        let runtime_dir = match std::env::var_os("XDG_RUNTIME_DIR") {
            Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("rustyclam"),
            _ => data_dir.join("run"),
        };
        Some(AppPaths {
            config_dir: dirs.config_dir().to_path_buf(),
            data_dir,
            runtime_dir,
        })
    }

    pub fn with_root(root: PathBuf) -> Self {
        AppPaths {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
            runtime_dir: root.join("run"),
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }

    pub fn history_file(&self) -> PathBuf {
        self.data_dir.join("history.json")
    }

    pub fn quarantine_dir(&self) -> PathBuf {
        self.data_dir.join("quarantine")
    }

    pub fn socket_path(&self) -> PathBuf {
        self.runtime_dir.join("daemon.sock")
    }

    pub fn ui_socket_path(&self) -> PathBuf {
        self.runtime_dir.join("ui.sock")
    }

    pub fn ui_lock_path(&self) -> PathBuf {
        self.runtime_dir.join("ui.lock")
    }

    pub fn log_file(&self) -> PathBuf {
        self.data_dir.join("rustyclamd.log")
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        for dir in [&self.config_dir, &self.data_dir, &self.runtime_dir] {
            std::fs::create_dir_all(dir)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            }
        }
        Ok(())
    }
}

pub fn default_database_path() -> PathBuf {
    database_path_candidates()
        .into_iter()
        .find(|path| path.is_dir())
        .unwrap_or_else(fallback_database_path)
}

fn fallback_database_path() -> PathBuf {
    if cfg!(any(target_os = "windows", target_os = "macos"))
        && let Some(dirs) = ProjectDirs::from("", "", "rustyclam")
    {
        return dirs.data_dir().join("database");
    }
    PathBuf::from("/var/lib/clamav")
}

pub fn database_path_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if cfg!(target_os = "windows") {
        candidates.push(PathBuf::from(r"C:\Program Files\ClamAV\database"));
    }
    if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from("/opt/homebrew/var/lib/clamav"));
        candidates.push(PathBuf::from("/usr/local/var/lib/clamav"));
    }
    candidates.push(PathBuf::from("/var/lib/clamav"));
    candidates.push(PathBuf::from("/usr/local/share/clamav"));
    if let Some(dirs) = ProjectDirs::from("", "", "rustyclam") {
        candidates.push(dirs.data_dir().join("database"));
    }
    candidates
}

fn dedup_existing_dirs(candidates: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut targets: Vec<PathBuf> = Vec::new();
    for candidate in candidates {
        if candidate.is_dir() && !targets.iter().any(|existing| existing == &candidate) {
            targets.push(candidate);
        }
    }
    targets
}

fn user_scan_dirs() -> Vec<PathBuf> {
    let Some(dirs) = directories::UserDirs::new() else {
        return vec![std::env::temp_dir()];
    };
    let home = dirs.home_dir();
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut push = |path: Option<PathBuf>| {
        if let Some(path) = path {
            candidates.push(path);
        }
    };
    push(dirs.download_dir().map(Path::to_path_buf));
    push(dirs.document_dir().map(Path::to_path_buf));
    push(dirs.desktop_dir().map(Path::to_path_buf));
    push(dirs.audio_dir().map(Path::to_path_buf));
    push(dirs.video_dir().map(Path::to_path_buf));
    push(dirs.picture_dir().map(Path::to_path_buf));
    push(dirs.public_dir().map(Path::to_path_buf));
    push(dirs.template_dir().map(Path::to_path_buf));
    for name in [
        "Downloads",
        "Documents",
        "Desktop",
        "Music",
        "Videos",
        "Pictures",
        "Public",
        "Templates",
        "Загрузки",
        "Документы",
        "Рабочий стол",
        "Музыка",
        "Видео",
        "Изображения",
        "Картинки",
        "Общедоступные",
        "Шаблоны",
    ] {
        candidates.push(home.join(name));
    }
    dedup_existing_dirs(candidates)
}

pub fn quick_scan_targets() -> Vec<PathBuf> {
    let mut targets = user_scan_dirs();
    let temp = std::env::temp_dir();
    if temp.is_dir() && !targets.iter().any(|existing| existing == &temp) {
        targets.push(temp);
    }
    if targets.is_empty() {
        let Some(dirs) = directories::UserDirs::new() else {
            return vec![std::env::temp_dir()];
        };
        targets.push(dirs.home_dir().to_path_buf());
    }
    targets
}

pub fn realtime_watch_targets() -> Vec<PathBuf> {
    let mut dirs = user_scan_dirs();
    if let Some(user) = directories::UserDirs::new() {
        let home = user.home_dir();
        for extra in [
            home.join(".config/autostart"),
            home.join(".config/systemd/user"),
            home.join(".local/bin"),
            home.join(".bashrc"),
            home.join(".profile"),
            home.join(".bash_profile"),
            home.join(".zshrc"),
        ] {
            if extra.exists() && !dirs.contains(&extra) {
                dirs.push(extra);
            }
        }
    }
    if dirs.is_empty() {
        let Some(user) = directories::UserDirs::new() else {
            return vec![std::env::temp_dir()];
        };
        return vec![user.home_dir().to_path_buf()];
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedup_existing_dirs_keeps_existing_unique_directories() {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-paths-test-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        let music = dir.join("Music");
        std::fs::create_dir_all(&music).unwrap();
        let targets = dedup_existing_dirs(vec![
            music.clone(),
            music.clone(),
            dir.join("missing"),
            dir.clone(),
        ]);
        assert_eq!(targets, vec![music, dir.clone()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn with_root_places_files_under_root() {
        let root = PathBuf::from("/tmp/rustyclam-test-root");
        let paths = AppPaths::with_root(root.clone());
        assert_eq!(paths.settings_file(), root.join("config/settings.json"));
        assert_eq!(paths.history_file(), root.join("data/history.json"));
        assert_eq!(paths.quarantine_dir(), root.join("data/quarantine"));
        assert_eq!(paths.socket_path(), root.join("run/daemon.sock"));
        assert_eq!(paths.ui_socket_path(), root.join("run/ui.sock"));
        assert_eq!(paths.ui_lock_path(), root.join("run/ui.lock"));
    }
}
