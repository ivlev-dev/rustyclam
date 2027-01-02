pub use rustyclam_protocol::paths::*;

use std::path::PathBuf;

pub(crate) fn current_exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|parent| parent.to_path_buf()))
}

fn certs_directory_candidates_with(
    env_dir: Option<PathBuf>,
    exe_dir: Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(directory) = env_dir
        && !directory.as_os_str().is_empty()
    {
        candidates.push(directory);
    }
    if let Some(directory) = exe_dir {
        candidates.push(directory.join("certs"));
        candidates.push(directory.join("lib").join("rustyclam").join("certs"));
        candidates.push(
            directory
                .join("..")
                .join("lib")
                .join("rustyclam")
                .join("certs"),
        );
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/etc/clamav/certs"));
        candidates.push(PathBuf::from("/usr/local/etc/certs"));
        candidates.push(PathBuf::from("/usr/local/etc/clamav/certs"));
        candidates.push(PathBuf::from("/var/lib/clamav/certs"));
    }
    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/opt/homebrew/etc/clamav/certs"));
        candidates.push(PathBuf::from("/usr/local/etc/certs"));
        candidates.push(PathBuf::from("/usr/local/etc/clamav/certs"));
        candidates.push(PathBuf::from("/etc/clamav/certs"));
        candidates.push(PathBuf::from("/var/lib/clamav/certs"));
    }
    #[cfg(windows)]
    {
        for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(root) = std::env::var_os(variable) {
                candidates.push(PathBuf::from(root).join("ClamAV").join("etc").join("certs"));
            }
        }
        if let Some(root) = std::env::var_os("ProgramData") {
            candidates.push(PathBuf::from(root).join("ClamAV").join("etc").join("certs"));
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        candidates.push(PathBuf::from("/etc/clamav/certs"));
        candidates.push(PathBuf::from("/usr/local/etc/certs"));
        candidates.push(PathBuf::from("/usr/local/etc/clamav/certs"));
    }
    candidates
}

pub fn certs_directory_candidates() -> Vec<PathBuf> {
    let env_dir = std::env::var_os("CLAMAV_CERTS_DIR").map(PathBuf::from);
    certs_directory_candidates_with(env_dir, current_exe_dir())
}

fn find_existing_directory(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|path| path.is_dir()).cloned()
}

pub fn find_certs_directory() -> Option<PathBuf> {
    find_existing_directory(&certs_directory_candidates())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct EnvGuard {
        key: &'static str,
        previous: Option<std::ffi::OsString>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
            let previous = std::env::var_os(key);
            unsafe {
                std::env::set_var(key, value);
            }
            EnvGuard { key, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            unsafe {
                match &self.previous {
                    Some(value) => std::env::set_var(self.key, value),
                    None => std::env::remove_var(self.key),
                }
            }
        }
    }

    #[test]
    fn certs_candidates_read_env_var_first() {
        let fake = std::env::temp_dir().join(format!(
            "rustyclam-no-certs-{}-{:016x}",
            std::process::id(),
            rand::random::<u64>()
        ));
        let _guard = EnvGuard::set("CLAMAV_CERTS_DIR", &fake);
        let candidates = certs_directory_candidates();
        assert_eq!(candidates.first(), Some(&fake));
    }

    #[test]
    fn certs_candidates_prioritize_env_and_include_expected_locations() {
        let env_dir = PathBuf::from("/opt/custom-certs");
        let exe_dir = PathBuf::from("/opt/rustyclam/bin");
        let candidates = certs_directory_candidates_with(Some(env_dir.clone()), Some(exe_dir));
        assert_eq!(candidates.first(), Some(&env_dir));
        let expected_exe_candidates = [
            PathBuf::from("/opt/rustyclam/bin/certs"),
            PathBuf::from("/opt/rustyclam/bin/lib/rustyclam/certs"),
            PathBuf::from("/opt/rustyclam/bin/../lib/rustyclam/certs"),
        ];
        for expected in expected_exe_candidates {
            assert!(candidates.contains(&expected), "missing {expected:?}");
        }
        #[cfg(target_os = "linux")]
        {
            assert!(candidates.contains(&PathBuf::from("/etc/clamav/certs")));
            assert!(candidates.contains(&PathBuf::from("/usr/local/etc/certs")));
            assert!(candidates.contains(&PathBuf::from("/usr/local/etc/clamav/certs")));
            assert!(candidates.contains(&PathBuf::from("/var/lib/clamav/certs")));
        }
    }

    #[test]
    fn certs_candidates_skip_empty_env_value() {
        let candidates =
            certs_directory_candidates_with(Some(PathBuf::new()), Some(PathBuf::from("/opt/bin")));
        assert_eq!(candidates.first(), Some(&PathBuf::from("/opt/bin/certs")));
    }

    #[test]
    fn find_existing_directory_returns_first_existing_candidate() {
        let root = std::env::temp_dir().join(format!(
            "rustyclam-certs-test-{}-{:016x}",
            std::process::id(),
            rand::random::<u64>()
        ));
        let first = root.join("missing");
        let second = root.join("certs");
        std::fs::create_dir_all(&second).unwrap();
        let candidates = vec![first, second.clone(), root.clone()];
        assert_eq!(find_existing_directory(&candidates), Some(second));
        assert_eq!(find_existing_directory(&[root.join("none")]), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
