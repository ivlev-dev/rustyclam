use std::io;
use std::path::{Path, PathBuf};

use super::{create_temp_file, validate_command_text, xml_escape};

const LABEL: &str = "org.rustyclam.daemon";

pub fn autostart_file() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("LaunchAgents")
                .join("org.rustyclam.daemon.plist")
        })
}

pub fn is_enabled() -> bool {
    autostart_file().is_some_and(|file| file.exists())
}

pub fn set_enabled(program: &Path, args: &str, enabled: bool) -> io::Result<()> {
    let file = autostart_file()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))?;
    set_enabled_at(&file, program, args, enabled)
}

pub fn set_enabled_at(file: &Path, program: &Path, args: &str, enabled: bool) -> io::Result<()> {
    if !enabled {
        return match std::fs::remove_file(file) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        };
    }
    let program_text = program.to_string_lossy();
    validate_command_text(&program_text)?;
    validate_command_text(args)?;
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let contents = plist_contents(&program_text, args);
    let tmp = create_temp_file(file, contents.as_bytes())?;
    if let Err(error) = std::fs::rename(&tmp, file) {
        let _ = std::fs::remove_file(&tmp);
        return Err(error);
    }
    Ok(())
}

fn plist_contents(program: &str, args: &str) -> String {
    let mut arguments = String::new();
    arguments.push_str(&format!(
        "        <string>{}</string>\n",
        xml_escape(program)
    ));
    for arg in args.split_whitespace() {
        arguments.push_str(&format!("        <string>{}</string>\n", xml_escape(arg)));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n    <key>Label</key>\n    <string>{LABEL}</string>\n    <key>ProgramArguments</key>\n    <array>\n{arguments}    </array>\n    <key>RunAtLoad</key>\n    <true/>\n    <key>ProcessType</key>\n    <string>Background</string>\n    <key>LimitLoadToSessionType</key>\n    <string>Aqua</string>\n    <key>KeepAlive</key>\n    <false/>\n</dict>\n</plist>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-autostart-{name}-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn creates_and_removes_launch_agent() {
        let dir = temp_dir("toggle");
        let file = dir.join("org.rustyclam.daemon.plist");
        set_enabled_at(
            &file,
            Path::new("/Applications/Rusty Clam.app/Contents/MacOS/rustyclamd"),
            "--daemon --foreground",
            true,
        )
        .unwrap();
        let contents = std::fs::read_to_string(&file).unwrap();
        assert!(contents.contains("<string>org.rustyclam.daemon</string>"));
        assert!(
            contents.contains(
                "<string>/Applications/Rusty Clam.app/Contents/MacOS/rustyclamd</string>"
            )
        );
        assert!(contents.contains("<string>--daemon</string>"));
        assert!(contents.contains("<string>--foreground</string>"));
        assert!(contents.contains("<key>RunAtLoad</key>\n    <true/>"));
        assert!(contents.contains("<key>ProcessType</key>\n    <string>Background</string>"));
        assert!(contents.contains("<key>LimitLoadToSessionType</key>\n    <string>Aqua</string>"));
        assert!(contents.contains("<key>KeepAlive</key>\n    <false/>"));

        set_enabled_at(&file, Path::new("/Applications/x"), "", false).unwrap();
        assert!(!file.exists());
        set_enabled_at(&file, Path::new("/Applications/x"), "", false).unwrap();
    }

    #[test]
    fn creates_plist_with_private_permissions_and_no_leftover_tmp() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("perms");
        let file = dir.join("org.rustyclam.daemon.plist");
        set_enabled_at(&file, Path::new("/opt/rustyclamd"), "--daemon", true).unwrap();
        let metadata = std::fs::metadata(&file).unwrap();
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
        let entries: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec![String::from("org.rustyclam.daemon.plist")]);
    }

    #[test]
    fn escapes_xml_characters_in_program_and_args() {
        let dir = temp_dir("escape");
        let file = dir.join("org.rustyclam.daemon.plist");
        set_enabled_at(
            &file,
            Path::new("/opt/a&b<c>d\"e'f/rustyclamd"),
            "--arg=1&2",
            true,
        )
        .unwrap();
        let contents = std::fs::read_to_string(&file).unwrap();
        assert!(
            contents.contains("<string>/opt/a&amp;b&lt;c&gt;d&quot;e&apos;f/rustyclamd</string>")
        );
        assert!(contents.contains("<string>--arg=1&amp;2</string>"));
    }

    #[test]
    fn rejects_newlines_and_nul_in_command() {
        let dir = temp_dir("injection");
        let file = dir.join("org.rustyclam.daemon.plist");
        assert!(
            set_enabled_at(&file, Path::new("/opt/rustyclamd"), "--daemon\nEvil", true).is_err()
        );
        assert!(
            set_enabled_at(&file, Path::new("/opt/rustyclamd"), "--daemon\rEvil", true).is_err()
        );
        assert!(
            set_enabled_at(&file, Path::new("/opt/rustyclamd"), "--daemon\0Evil", true).is_err()
        );
        assert!(set_enabled_at(&file, Path::new("/opt/bad\npath"), "", true).is_err());
        assert!(!file.exists());
    }

    #[test]
    fn autostart_file_is_under_launch_agents() {
        let Some(file) = autostart_file() else {
            return;
        };
        assert!(file.ends_with("Library/LaunchAgents/org.rustyclam.daemon.plist"));
    }
}
