use std::sync::OnceLock;

pub const APP_ID: &str = "org.rustyclam.RustyClam";

const AUMID_KEY_PREFIX: &str = r"Software\Classes\AppUserModelId";

pub fn aumid_subkey(app_id: &str) -> String {
    format!(r"{AUMID_KEY_PREFIX}\{app_id}")
}

pub fn prepare() {
    static PREPARED: OnceLock<()> = OnceLock::new();
    PREPARED.get_or_init(|| {
        #[cfg(target_os = "windows")]
        {
            let icon_path = default_icon_path();
            let _ = register_aumid(winreg::HKCU, &aumid_subkey(APP_ID), &icon_path);
        }
    });
}

#[cfg(target_os = "windows")]
fn default_icon_path() -> String {
    let current = std::env::current_exe().ok();
    if let Some(directory) = current.as_ref().and_then(|path| path.parent()) {
        let sibling = directory.join("rustyclam.exe");
        if sibling.is_file() {
            return sibling.to_string_lossy().into_owned();
        }
    }
    current
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("rustyclam.exe"))
}

#[cfg(target_os = "windows")]
fn register_aumid(root: &winreg::RegKey, subkey: &str, icon_path: &str) -> std::io::Result<()> {
    let (key, _) = root.create_subkey(subkey)?;
    key.set_value("DisplayName", &"RustyClam")?;
    key.set_value("IconBackgroundColor", &"0")?;
    key.set_value("IconUri", &icon_path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_id_and_subkey_path_are_stable() {
        assert_eq!(APP_ID, "org.rustyclam.RustyClam");
        assert_eq!(
            aumid_subkey(APP_ID),
            r"Software\Classes\AppUserModelId\org.rustyclam.RustyClam"
        );
        assert_eq!(
            aumid_subkey("example.App"),
            r"Software\Classes\AppUserModelId\example.App"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn registers_aumid_values_in_isolated_key() {
        use winreg::HKCU;
        use winreg::enums::REG_SZ;

        struct Cleanup {
            subkey: String,
        }

        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = HKCU.delete_subkey_all(&self.subkey);
            }
        }

        let subkey = format!(
            r"Software\RustyClam\AumidTest-{}-{:016x}",
            std::process::id(),
            rand::random::<u64>()
        );
        let _cleanup = Cleanup {
            subkey: subkey.clone(),
        };
        register_aumid(HKCU, &subkey, r"C:\Program Files\RustyClam\rustyclam.exe").unwrap();
        let key = HKCU.open_subkey(&subkey).unwrap();
        let display_name: String = key.get_value("DisplayName").unwrap();
        let background: String = key.get_value("IconBackgroundColor").unwrap();
        let icon: String = key.get_value("IconUri").unwrap();
        assert_eq!(display_name, "RustyClam");
        assert_eq!(background, "0");
        assert_eq!(icon, r"C:\Program Files\RustyClam\rustyclam.exe");
        for value in ["DisplayName", "IconBackgroundColor", "IconUri"] {
            assert_eq!(key.get_raw_value(value).unwrap().vtype, REG_SZ);
        }
    }
}
