use std::io;
use std::path::{Path, PathBuf};

use super::create_temp_file;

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
    let file = autostart_file().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "neither HOME nor XDG_CONFIG_HOME is set",
        )
    })?;
    set_enabled_at(&file, program, args, enabled)
}

pub fn set_enabled_at(file: &Path, program: &Path, args: &str, enabled: bool) -> io::Result<()> {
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
}
