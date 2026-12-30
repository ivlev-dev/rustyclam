use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub fn autostart_file() -> Option<PathBuf> {
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        })?;
    Some(config_home.join("autostart").join("rustyclamd.desktop"))
}

pub fn is_enabled() -> bool {
    autostart_file().is_some_and(|file| file.exists())
}

pub fn set_enabled(program: &Path, args: &str, enabled: bool) -> io::Result<()> {
    if cfg!(not(target_os = "linux")) {
        let _ = (program, args, enabled);
        return Ok(());
    }
    let file = autostart_file().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "neither HOME nor XDG_CONFIG_HOME is set",
        )
    })?;
    set_enabled_at(&file, program, args, enabled)
}

pub fn set_enabled_at(file: &Path, program: &Path, args: &str, enabled: bool) -> io::Result<()> {
    if cfg!(not(target_os = "linux")) {
        let _ = (file, program, args, enabled);
        return Ok(());
    }
    if !enabled {
        if file.exists() {
            std::fs::remove_file(file)?;
        }
        return Ok(());
    }
    let program_text = program.to_string_lossy();
    if program_text.contains('\n')
        || program_text.contains('\r')
        || args.contains('\n')
        || args.contains('\r')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid autostart command",
        ));
    }
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let exec = if args.trim().is_empty() {
        desktop_quote(&program_text)
    } else {
        format!(
            "{} {}",
            desktop_quote(&program_text),
            args.replace('%', "%%")
        )
    };
    let contents = format!(
        "[Desktop Entry]\nType=Application\nName=RustyClam Daemon\nComment=RustyClam background protection\nExec={exec}\nIcon=rustyclam\nTerminal=false\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n"
    );
    let tmp = create_temp_file(file, contents.as_bytes())?;
    if let Err(error) = std::fs::rename(&tmp, file) {
        let _ = std::fs::remove_file(&tmp);
        return Err(error);
    }
    Ok(())
}

fn temp_path_for(file: &Path) -> PathBuf {
    file.with_extension(format!("tmp-{}-{:016x}", std::process::id(), random_u64()))
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn random_u64() -> u64 {
    let mut value: u64 = 0;
    let filled = unsafe {
        libc::getrandom(
            (&mut value as *mut u64).cast(),
            std::mem::size_of::<u64>(),
            0,
        )
    };
    if filled == std::mem::size_of::<u64>() as isize {
        return value;
    }
    fallback_random_u64()
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn random_u64() -> u64 {
    fallback_random_u64()
}

fn fallback_random_u64() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut state = nanos ^ (u64::from(std::process::id()) << 32) ^ counter;
    state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    state = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    state = (state ^ (state >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    state ^ (state >> 31)
}

fn create_temp_file(file: &Path, contents: &[u8]) -> io::Result<PathBuf> {
    let mut last_error = None;
    for _ in 0..16 {
        let candidate = temp_path_for(file);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
            options.custom_flags(libc::O_NOFOLLOW);
        }
        let mut handle = match options.open(&candidate) {
            Ok(handle) => handle,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                last_error = Some(error);
                continue;
            }
            Err(error) => return Err(error),
        };
        let write_result = handle.write_all(contents).and_then(|()| handle.sync_all());
        if let Err(error) = write_result {
            let _ = std::fs::remove_file(&candidate);
            return Err(error);
        }
        return Ok(candidate);
    }
    Err(last_error.unwrap_or_else(|| {
        io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not create temporary autostart file",
        )
    }))
}

fn desktop_quote(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for ch in value.chars() {
        if matches!(ch, '"' | '\\' | '$' | '`') {
            output.push('\\');
        }
        if ch == '%' {
            output.push('%');
        }
        output.push(ch);
    }
    output.push('"');
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-autostart-{name}-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("rustyclamd.desktop")
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn creates_and_removes_desktop_entry() {
        let file = temp_file("toggle");
        set_enabled_at(
            &file,
            Path::new("/opt/Rusty Clam/rustyclamd"),
            "--daemon",
            true,
        )
        .unwrap();
        let contents = std::fs::read_to_string(&file).unwrap();
        assert!(contents.contains("Type=Application"));
        assert!(contents.contains("Exec=\"/opt/Rusty Clam/rustyclamd\" --daemon"));
        assert!(contents.contains("X-GNOME-Autostart-enabled=true"));

        set_enabled_at(
            &file,
            Path::new("/opt/Rusty Clam/rustyclamd"),
            "--daemon",
            false,
        )
        .unwrap();
        assert!(!file.exists());
        set_enabled_at(&file, Path::new("/opt/x"), "", false).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rejects_newlines_in_command() {
        let file = temp_file("injection");
        let result = set_enabled_at(
            &file,
            Path::new("/opt/rustyclam"),
            "--daemon\nExec=evil",
            true,
        );
        assert!(result.is_err());
        assert!(!file.exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn escapes_field_codes_in_program_path() {
        let file = temp_file("percent");
        set_enabled_at(&file, Path::new("/opt/100%/rustyclam"), "", true).unwrap();
        let contents = std::fs::read_to_string(&file).unwrap();
        assert!(contents.contains("Exec=\"/opt/100%%/rustyclam\""));
    }

    #[test]
    fn autostart_file_is_under_xdg_config() {
        let Some(file) = autostart_file() else {
            return;
        };
        assert!(file.ends_with("autostart/rustyclamd.desktop"));
    }

    #[test]
    fn temp_paths_are_unique() {
        let file = temp_file("unique").join("rustyclamd.desktop");
        let first = temp_path_for(&file);
        let second = temp_path_for(&file);
        assert_ne!(first, second);
        assert_ne!(first, file);
        let name = first.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.contains(&std::process::id().to_string()));
        assert!(!name.ends_with("tmp-0"));
    }

    #[cfg(all(unix, target_os = "linux"))]
    #[test]
    fn creates_file_with_private_permissions_and_no_leftover_tmp() {
        use std::os::unix::fs::PermissionsExt;
        let file = temp_file("perms");
        set_enabled_at(
            &file,
            Path::new("/opt/Rusty Clam/rustyclamd"),
            "--daemon",
            true,
        )
        .unwrap();
        let metadata = std::fs::metadata(&file).unwrap();
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
        let dir = file.parent().unwrap();
        let entries: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec![String::from("rustyclamd.desktop")]);
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn set_enabled_at_is_noop() {
        let file = temp_file("stub");
        set_enabled_at(&file, Path::new("/opt/rustyclamd"), "--daemon", true).unwrap();
        assert!(!file.exists());
        set_enabled_at(&file, Path::new("/opt/rustyclamd"), "--daemon", false).unwrap();
        assert!(!file.exists());
    }
}
