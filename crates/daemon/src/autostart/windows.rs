use std::io;
use std::path::{Path, PathBuf};

use winreg::HKCU;
use winreg::RegKey;
use winreg::enums::KEY_SET_VALUE;

use super::build_windows_command_line;

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "RustyClamDaemon";

pub fn autostart_file() -> Option<PathBuf> {
    None
}

pub fn is_enabled() -> bool {
    is_enabled_at_value(HKCU, RUN_SUBKEY, VALUE_NAME)
}

pub fn set_enabled(program: &Path, args: &str, enabled: bool) -> io::Result<()> {
    set_enabled_at_value(HKCU, RUN_SUBKEY, VALUE_NAME, program, args, enabled)
}

fn is_enabled_at_value(root: &RegKey, subkey: &str, value_name: &str) -> bool {
    root.open_subkey(subkey)
        .and_then(|key| key.get_raw_value(value_name))
        .is_ok()
}

fn set_enabled_at_value(
    root: &RegKey,
    subkey: &str,
    value_name: &str,
    program: &Path,
    args: &str,
    enabled: bool,
) -> io::Result<()> {
    if !enabled {
        let key = match root.open_subkey_with_flags(subkey, KEY_SET_VALUE) {
            Ok(key) => key,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        return match key.delete_value(value_name) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        };
    }
    let command = build_windows_command_line(program, args)?;
    let (key, _) = root.create_subkey(subkey)?;
    key.set_value(value_name, &command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winreg::enums::REG_SZ;

    struct Cleanup {
        subkey: String,
    }

    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = HKCU.delete_subkey_all(&self.subkey);
        }
    }

    fn test_subkey(name: &str) -> String {
        format!(
            r"Software\RustyClam\AutostartTest-{name}-{}-{:016x}",
            std::process::id(),
            rand::random::<u64>()
        )
    }

    #[test]
    fn writes_and_removes_run_value() {
        let root = HKCU;
        let subkey = test_subkey("toggle");
        let _cleanup = Cleanup {
            subkey: subkey.clone(),
        };
        assert!(!is_enabled_at_value(root, &subkey, VALUE_NAME));
        set_enabled_at_value(
            root,
            &subkey,
            VALUE_NAME,
            Path::new(r"C:\Program Files\Rusty Clam\rustyclamd.exe"),
            "--daemon",
            true,
        )
        .unwrap();
        assert!(is_enabled_at_value(root, &subkey, VALUE_NAME));
        let key = root.open_subkey(&subkey).unwrap();
        let raw = key.get_raw_value(VALUE_NAME).unwrap();
        assert_eq!(raw.vtype, REG_SZ);
        let value: String = key.get_value(VALUE_NAME).unwrap();
        assert_eq!(
            value,
            r#""C:\Program Files\Rusty Clam\rustyclamd.exe" --daemon"#
        );
        set_enabled_at_value(
            root,
            &subkey,
            VALUE_NAME,
            Path::new(r"C:\x\rustyclamd.exe"),
            "",
            false,
        )
        .unwrap();
        assert!(!is_enabled_at_value(root, &subkey, VALUE_NAME));
        set_enabled_at_value(
            root,
            &subkey,
            VALUE_NAME,
            Path::new(r"C:\x\rustyclamd.exe"),
            "",
            false,
        )
        .unwrap();
    }

    #[test]
    fn disabling_missing_key_is_noop() {
        let root = HKCU;
        let subkey = test_subkey("missing");
        set_enabled_at_value(
            root,
            &subkey,
            VALUE_NAME,
            Path::new(r"C:\x\rustyclamd.exe"),
            "",
            false,
        )
        .unwrap();
    }

    #[test]
    fn rejects_newlines_and_nul_in_command() {
        let root = HKCU;
        let subkey = test_subkey("invalid");
        let _cleanup = Cleanup {
            subkey: subkey.clone(),
        };
        assert!(
            set_enabled_at_value(
                root,
                &subkey,
                VALUE_NAME,
                Path::new(r"C:\x\rustyclamd.exe"),
                "--daemon\n",
                true,
            )
            .is_err()
        );
        assert!(
            set_enabled_at_value(
                root,
                &subkey,
                VALUE_NAME,
                Path::new(r"C:\x\rustyclamd.exe"),
                "--daemon\0",
                true,
            )
            .is_err()
        );
        assert!(!is_enabled_at_value(root, &subkey, VALUE_NAME));
    }
}
