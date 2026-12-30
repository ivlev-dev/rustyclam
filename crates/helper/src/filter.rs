use crate::config::HelperConfig;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct PathFilters {
    watch_paths: Vec<PathBuf>,
    exclude_paths: Vec<PathBuf>,
    internal_paths: Vec<PathBuf>,
}

impl PathFilters {
    pub fn new(config: &HelperConfig, runtime_dir: &Path) -> Self {
        let internal_paths = vec![
            config.quarantine_dir.clone(),
            config.reports_dir.clone(),
            runtime_dir.to_path_buf(),
            config.resolve_database_path(),
        ];
        PathFilters {
            watch_paths: config.watch_paths.clone(),
            exclude_paths: config.exclude_paths.clone(),
            internal_paths,
        }
    }

    pub fn allows(&self, path: &Path) -> bool {
        if !is_under_any(path, &self.watch_paths) {
            return false;
        }
        if is_under_nonempty(path, &self.exclude_paths) {
            return false;
        }
        if is_under_nonempty(path, &self.internal_paths) {
            return false;
        }
        true
    }

    pub fn is_excluded_or_internal(&self, path: &Path) -> bool {
        is_under_nonempty(path, &self.exclude_paths)
            || is_under_nonempty(path, &self.internal_paths)
    }
}

pub fn is_under_any(path: &Path, roots: &[PathBuf]) -> bool {
    roots
        .iter()
        .any(|root| !root.as_os_str().is_empty() && path.starts_with(root))
}

pub fn is_under_nonempty(path: &Path, roots: &[PathBuf]) -> bool {
    is_under_any(path, roots)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventPath {
    pub path: PathBuf,
    pub filter_path: PathBuf,
    pub unlinked: bool,
}

pub fn classify_event_path(path: PathBuf) -> EventPath {
    let filter_path = strip_deleted_suffix(path.clone());
    let unlinked = filter_path != path;
    EventPath {
        path,
        filter_path,
        unlinked,
    }
}

pub fn strip_deleted_suffix(path: PathBuf) -> PathBuf {
    const SUFFIX: &[u8] = b" (deleted)";
    let bytes = path.as_os_str().as_bytes();
    if !bytes.ends_with(SUFFIX) {
        return path;
    }
    match std::fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        _ => return path,
    }
    let trimmed = &bytes[..bytes.len() - SUFFIX.len()];
    PathBuf::from(OsString::from_vec(trimmed.to_vec()))
}

pub fn file_size_in_range(size: u64, max_bytes: u64) -> bool {
    size > 0 && size <= max_bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> HelperConfig {
        HelperConfig::default()
    }

    #[test]
    fn allows_watch_paths_and_rejects_others() {
        let filters = PathFilters::new(&config(), Path::new("/run/rustyclam"));
        assert!(filters.allows(Path::new("/home/user/file.txt")));
        assert!(filters.allows(Path::new("/tmp/file.bin")));
        assert!(filters.allows(Path::new("/var/tmp/file.bin")));
        assert!(!filters.allows(Path::new("/etc/passwd")));
        assert!(!filters.allows(Path::new("/usr/bin/ls")));
        assert!(!filters.allows(Path::new("/home2/user/file")));
    }

    #[test]
    fn excludes_system_and_internal_paths() {
        let filters = PathFilters::new(&config(), Path::new("/run/rustyclam"));
        assert!(!filters.allows(Path::new("/proc/self/status")));
        assert!(!filters.allows(Path::new("/var/lib/rustyclam/quarantine/file")));
        assert!(!filters.allows(Path::new("/var/lib/rustyclam/reports/scan.json")));
        assert!(!filters.allows(Path::new("/run/rustyclam/helper.active")));
        assert!(filters.allows(Path::new("/home/user/Downloads/doc.pdf")));
    }

    #[test]
    fn custom_exclude_rejects_subtree() {
        let mut cfg = config();
        cfg.exclude_paths.push(PathBuf::from("/home/user/.cache"));
        let filters = PathFilters::new(&cfg, Path::new("/run/rustyclam"));
        assert!(!filters.allows(Path::new("/home/user/.cache/x")));
        assert!(filters.allows(Path::new("/home/user/.cache2/x")));
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-helper-filter-{}-{}-{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn deleted_suffix_is_stripped_only_for_missing_path() {
        let dir = temp_dir("deleted");
        let missing = dir.join("gone (deleted)");
        assert_eq!(strip_deleted_suffix(missing.clone()), dir.join("gone"));
        let classified = classify_event_path(missing.clone());
        assert!(classified.unlinked);
        assert_eq!(classified.path, missing);
        assert_eq!(classified.filter_path, dir.join("gone"));
        assert_eq!(strip_deleted_suffix(dir.join("a")), dir.join("a"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn real_file_with_deleted_suffix_is_not_stripped() {
        let dir = temp_dir("real-deleted");
        let path = dir.join("a (deleted)");
        std::fs::write(&path, b"data").unwrap();
        assert_eq!(strip_deleted_suffix(path.clone()), path);
        let classified = classify_event_path(path.clone());
        assert!(!classified.unlinked);
        assert_eq!(classified.path, path);
        assert_eq!(classified.filter_path, path);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn size_range_checks() {
        assert!(!file_size_in_range(0, 100));
        assert!(file_size_in_range(1, 100));
        assert!(file_size_in_range(100, 100));
        assert!(!file_size_in_range(101, 100));
    }
}
