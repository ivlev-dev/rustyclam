use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

pub struct RuntimeGuard {
    active_path: PathBuf,
    lock_file: File,
}

impl RuntimeGuard {
    pub fn active_path(&self) -> &Path {
        &self.active_path
    }
}

pub fn acquire(runtime_dir: &Path) -> io::Result<RuntimeGuard> {
    std::fs::create_dir_all(runtime_dir)?;
    set_mode(runtime_dir, 0o755)?;

    let lock_path = runtime_dir.join("helper.lock");
    let lock_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&lock_path)?;
    lock_file.set_permissions(std::fs::Permissions::from_mode(0o600))?;

    let result = unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if result != 0 {
        let error = io::Error::last_os_error();
        let kind = if error.kind() == io::ErrorKind::WouldBlock
            || error.raw_os_error() == Some(libc::EWOULDBLOCK)
            || error.raw_os_error() == Some(libc::EAGAIN)
        {
            io::ErrorKind::AlreadyExists
        } else {
            error.kind()
        };
        return Err(io::Error::new(
            kind,
            format!(
                "другой экземпляр rustyclam-helper уже запущен (lock {}: {error})",
                lock_path.display()
            ),
        ));
    }

    let active_path = runtime_dir.join("helper.active");
    let pid = std::process::id();
    let write_result = (|| -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o644)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&active_path)?;
        file.write_all(format!("{pid}\n").as_bytes())?;
        file.sync_all()?;
        file.set_permissions(std::fs::Permissions::from_mode(0o644))?;
        Ok(())
    })();
    if let Err(error) = write_result {
        if std::fs::symlink_metadata(&active_path)
            .map(|metadata| metadata.file_type().is_file())
            .unwrap_or(false)
        {
            let _ = std::fs::remove_file(&active_path);
        }
        unsafe {
            libc::flock(lock_file.as_raw_fd(), libc::LOCK_UN);
        }
        return Err(error);
    }

    Ok(RuntimeGuard {
        active_path,
        lock_file,
    })
}

impl Drop for RuntimeGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.active_path);
        unsafe {
            libc::flock(self.lock_file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "rustyclam-helper-marker-{}-{}-{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ))
    }

    #[test]
    fn acquire_creates_marker_and_holds_lock() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("ok");
        let guard = acquire(&dir).unwrap();
        let active = dir.join("helper.active");
        assert!(active.exists());
        let text = std::fs::read_to_string(&active).unwrap();
        assert_eq!(text.trim(), std::process::id().to_string());
        let runtime_mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(runtime_mode, 0o755);
        let active_mode = std::fs::metadata(&active).unwrap().permissions().mode() & 0o777;
        assert_eq!(active_mode, 0o644);

        assert!(acquire(&dir).is_err());

        drop(guard);
        assert!(!active.exists());
        let guard2 = acquire(&dir).unwrap();
        assert!(guard2.active_path().exists());
        drop(guard2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn acquire_rejects_symlink_marker() {
        let dir = temp_dir("symlink");
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("victim");
        std::fs::write(&target, b"keep").unwrap();
        std::os::unix::fs::symlink(&target, dir.join("helper.active")).unwrap();
        let result = acquire(&dir);
        assert!(result.is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"keep");
        assert!(
            std::fs::symlink_metadata(dir.join("helper.active"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
