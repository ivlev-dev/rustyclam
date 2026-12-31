use std::io;
use std::path::Path;

#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::io::Write;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::path::PathBuf;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{autostart_file, is_enabled, set_enabled, set_enabled_at};
#[cfg(target_os = "macos")]
pub use macos::{autostart_file, is_enabled, set_enabled, set_enabled_at};
#[cfg(target_os = "windows")]
pub use windows::{autostart_file, is_enabled, set_enabled};

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod unsupported {
    use std::io;
    use std::path::{Path, PathBuf};

    pub fn autostart_file() -> Option<PathBuf> {
        None
    }

    pub fn is_enabled() -> bool {
        false
    }

    pub fn set_enabled(_program: &Path, _args: &str, _enabled: bool) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub use unsupported::{autostart_file, is_enabled, set_enabled};

#[cfg(any(target_os = "windows", target_os = "macos", test))]
fn validate_command_text(text: &str) -> io::Result<()> {
    if text.contains(['\n', '\r', '\0']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid autostart command",
        ));
    }
    Ok(())
}

#[cfg(any(target_os = "windows", test))]
fn windows_quote(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    let mut backslashes = 0usize;
    for ch in value.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..(backslashes * 2 + 1) {
                    output.push('\\');
                }
                output.push('"');
                backslashes = 0;
            }
            _ => {
                for _ in 0..backslashes {
                    output.push('\\');
                }
                backslashes = 0;
                output.push(ch);
            }
        }
    }
    for _ in 0..(backslashes * 2) {
        output.push('\\');
    }
    output.push('"');
    output
}

#[cfg(any(target_os = "windows", test))]
fn build_windows_command_line(program: &Path, args: &str) -> io::Result<String> {
    let program_text = program.to_string_lossy();
    validate_command_text(&program_text)?;
    validate_command_text(args)?;
    let quoted = windows_quote(&program_text);
    if args.trim().is_empty() {
        Ok(quoted)
    } else {
        Ok(format!("{quoted} {args}"))
    }
}

#[cfg(any(target_os = "macos", test))]
fn xml_escape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            _ => output.push(ch),
        }
    }
    output
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn temp_path_for(file: &Path) -> PathBuf {
    file.with_extension(format!("tmp-{}-{:016x}", std::process::id(), random_u64()))
}

#[cfg(target_os = "linux")]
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

#[cfg(target_os = "macos")]
fn random_u64() -> u64 {
    fallback_random_u64()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_command_line_quotes_program_and_appends_args() {
        let command = build_windows_command_line(
            Path::new(r"C:\Program Files\Rusty Clam\rustyclamd.exe"),
            "--daemon",
        )
        .unwrap();
        assert_eq!(
            command,
            r#""C:\Program Files\Rusty Clam\rustyclamd.exe" --daemon"#
        );
    }

    #[test]
    fn windows_command_line_without_args_has_no_trailing_space() {
        let command =
            build_windows_command_line(Path::new(r"C:\RustyClam\rustyclamd.exe"), "   ").unwrap();
        assert_eq!(command, r#""C:\RustyClam\rustyclamd.exe""#);
    }

    #[test]
    fn windows_command_line_escapes_quotes_and_trailing_backslashes() {
        assert_eq!(windows_quote(r#"a"b"#), r#""a\"b""#);
        assert_eq!(windows_quote(r"C:\dir\"), r#""C:\dir\\""#);
        assert_eq!(windows_quote(r#"C:\dir\"#), r#""C:\dir\\""#);
        assert_eq!(windows_quote(r#"a\"b"#), r#""a\\\"b""#);
        assert_eq!(windows_quote(r#"a\\"b"#), r#""a\\\\\"b""#);
    }

    #[test]
    fn windows_command_line_rejects_control_characters() {
        assert!(build_windows_command_line(Path::new(r"C:\x"), "--daemon\n").is_err());
        assert!(build_windows_command_line(Path::new(r"C:\x"), "--daemon\r").is_err());
        assert!(build_windows_command_line(Path::new(r"C:\x"), "--daemon\0").is_err());
        assert!(build_windows_command_line(Path::new("C:\\x\n"), "").is_err());
    }

    #[test]
    fn xml_escape_replaces_special_characters() {
        assert_eq!(
            xml_escape(r#"a&b<c>d"e'f"#),
            "a&amp;b&lt;c&gt;d&quot;e&apos;f"
        );
        assert_eq!(
            xml_escape("/opt/Rusty Clam/rustyclamd"),
            "/opt/Rusty Clam/rustyclamd"
        );
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn temp_paths_are_unique() {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-autostart-unique-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("rustyclamd.desktop");
        let first = temp_path_for(&file);
        let second = temp_path_for(&file);
        assert_ne!(first, second);
        assert_ne!(first, file);
        let name = first.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.contains(&std::process::id().to_string()));
        assert!(!name.ends_with("tmp-0"));
    }
}
