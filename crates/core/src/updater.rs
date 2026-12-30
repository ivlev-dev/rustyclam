use crate::clamav::count_signatures;
use crate::error::{CoreError, Result};
use crate::types::{UpdateOutcome, UpdateProgress, UpdateStage};
use std::path::Path;
use std::sync::Mutex;

static UPDATE_LOCK: Mutex<()> = Mutex::new(());

pub fn update_databases(
    database_dir: &Path,
    progress: &mut dyn FnMut(UpdateProgress),
) -> Result<UpdateOutcome> {
    let _guard = UPDATE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !database_dir.is_dir() {
        return Err(CoreError::Update(format!(
            "каталог баз данных не найден: {}",
            database_dir.display()
        )));
    }
    progress(UpdateProgress {
        stage: UpdateStage::Checking,
        percent: None,
        message: String::from("database.clamav.net"),
    });
    #[cfg(has_libfreshclam)]
    {
        ffi::update(database_dir, progress)
    }
    #[cfg(not(has_libfreshclam))]
    {
        process::update(database_dir, progress)
    }
}

fn finish(
    database_dir: &Path,
    updated: bool,
    progress: &mut dyn FnMut(UpdateProgress),
) -> UpdateOutcome {
    let signatures = count_signatures(database_dir).ok();
    progress(UpdateProgress {
        stage: UpdateStage::Done,
        percent: Some(100),
        message: if updated {
            String::from("updated")
        } else {
            String::from("up-to-date")
        },
    });
    UpdateOutcome {
        updated,
        database_version: None,
        signatures,
        message: if updated {
            String::from("updated")
        } else {
            String::from("up-to-date")
        },
    }
}

#[cfg(has_libfreshclam)]
mod ffi {
    #![allow(non_camel_case_types, non_upper_case_globals, dead_code)]

    use super::*;
    use crate::types::{UpdateProgress, UpdateStage};
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::path::Path;

    pub type fc_error_t = c_int;

    pub const FC_SUCCESS: fc_error_t = 0;
    pub const FC_UPTODATE: fc_error_t = 1;

    pub const FC_CONFIG_MSG_QUIET: u32 = 0x4;
    pub const FC_CONFIG_MSG_NOWARN: u32 = 0x8;

    #[repr(C)]
    pub struct fc_config {
        pub msg_flags: u32,
        pub log_flags: u32,
        pub max_log_size: u64,
        pub max_attempts: u32,
        pub connect_timeout: u32,
        pub request_timeout: u32,
        pub compress_local_database: u32,
        pub log_file: *const c_char,
        pub log_facility: *const c_char,
        pub local_ip: *const c_char,
        pub user_agent: *const c_char,
        pub proxy_server: *const c_char,
        pub proxy_port: u16,
        pub proxy_username: *const c_char,
        pub proxy_password: *const c_char,
        pub database_directory: *const c_char,
        pub temp_directory: *const c_char,
        pub certs_directory: *const c_char,
        pub fips_limits: bool,
    }

    pub type fccb_download_complete =
        Option<unsafe extern "C" fn(db_filename: *const c_char, context: *mut c_void) -> fc_error_t>;

    unsafe extern "C" {
        pub fn fc_strerror(fcerror: fc_error_t) -> *const c_char;
        pub fn fc_initialize(config: *mut fc_config) -> fc_error_t;
        pub fn fc_cleanup();
        pub fn fc_set_fccb_download_complete(callback: fccb_download_complete);
        pub fn fc_update_databases(
            database_list: *mut *mut c_char,
            n_databases: u32,
            server_list: *mut *mut c_char,
            n_servers: u32,
            private_mirror: c_int,
            dns_update_info: *const c_char,
            scripted_updates: c_int,
            context: *mut c_void,
            n_updated: *mut u32,
        ) -> fc_error_t;
    }

    struct CallbackContext<'a> {
        progress: &'a mut dyn FnMut(UpdateProgress),
    }

    unsafe extern "C" fn on_download_complete(
        db_filename: *const c_char,
        context: *mut c_void,
    ) -> fc_error_t {
        if context.is_null() {
            return FC_SUCCESS;
        }
        let context = unsafe { &mut *(context as *mut CallbackContext<'_>) };
        let name = if db_filename.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(db_filename) }
                .to_string_lossy()
                .into_owned()
        };
        let short_name = Path::new(&name)
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or(name);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            (context.progress)(UpdateProgress {
                stage: UpdateStage::Downloading,
                percent: None,
                message: short_name,
            });
        }));
        FC_SUCCESS
    }

    fn error_text(code: fc_error_t) -> String {
        unsafe {
            let ptr = fc_strerror(code);
            if ptr.is_null() {
                format!("freshclam code {code}")
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    pub fn update(
        database_dir: &Path,
        progress: &mut dyn FnMut(UpdateProgress),
    ) -> Result<UpdateOutcome> {
        #[cfg(unix)]
        let db_dir = {
            use std::os::unix::ffi::OsStrExt;
            CString::new(database_dir.as_os_str().as_bytes())
                .map_err(|_| CoreError::Update(String::from("invalid database path")))?
        };
        #[cfg(not(unix))]
        let db_dir = CString::new(database_dir.to_string_lossy().into_owned())
            .map_err(|_| CoreError::Update(String::from("invalid database path")))?;

        let mut config = fc_config {
            msg_flags: FC_CONFIG_MSG_QUIET | FC_CONFIG_MSG_NOWARN,
            log_flags: 0,
            max_log_size: 0,
            max_attempts: 3,
            connect_timeout: 15,
            request_timeout: 30,
            compress_local_database: 0,
            log_file: std::ptr::null(),
            log_facility: std::ptr::null(),
            local_ip: std::ptr::null(),
            user_agent: std::ptr::null(),
            proxy_server: std::ptr::null(),
            proxy_port: 0,
            proxy_username: std::ptr::null(),
            proxy_password: std::ptr::null(),
            database_directory: db_dir.as_ptr(),
            temp_directory: std::ptr::null(),
            certs_directory: std::ptr::null(),
            fips_limits: false,
        };

        let mut context = CallbackContext { progress };

        let database_names: Vec<CString> = ["daily", "main", "bytecode"]
            .iter()
            .map(|name| CString::new(*name).expect("static name"))
            .collect();
        let mut database_ptrs: Vec<*mut c_char> = database_names
            .iter()
            .map(|name| name.as_ptr() as *mut c_char)
            .collect();

        let server_names: Vec<CString> = vec![CString::new("database.clamav.net").expect("static server")];
        let mut server_ptrs: Vec<*mut c_char> = server_names
            .iter()
            .map(|name| name.as_ptr() as *mut c_char)
            .collect();

        let init_ret = unsafe {
            fc_set_fccb_download_complete(Some(on_download_complete));
            fc_initialize(&mut config)
        };
        if init_ret != FC_SUCCESS {
            return Err(CoreError::Update(error_text(init_ret)));
        }

        let mut updated_count: u32 = 0;
        let ret = unsafe {
            fc_update_databases(
                database_ptrs.as_mut_ptr(),
                database_ptrs.len() as u32,
                server_ptrs.as_mut_ptr(),
                server_ptrs.len() as u32,
                0,
                std::ptr::null(),
                1,
                (&mut context as *mut CallbackContext<'_>).cast::<c_void>(),
                &mut updated_count,
            )
        };
        unsafe {
            fc_set_fccb_download_complete(None);
            fc_cleanup();
        }

        if ret != FC_SUCCESS && ret != FC_UPTODATE {
            return Err(CoreError::Update(error_text(ret)));
        }

        let updated = ret == FC_SUCCESS && updated_count > 0;
        Ok(finish(database_dir, updated, progress))
    }
}

#[cfg(not(has_libfreshclam))]
mod process {
    use super::*;
    use crate::types::{UpdateProgress, UpdateStage};

    pub fn update(
        database_dir: &Path,
        progress: &mut dyn FnMut(UpdateProgress),
    ) -> Result<UpdateOutcome> {
        progress(UpdateProgress {
            stage: UpdateStage::Downloading,
            percent: None,
            message: String::from("freshclam"),
        });
        let mut child = std::process::Command::new("freshclam")
            .arg(format!("--datadir={}", database_dir.display()))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|error| CoreError::Update(format!("не удалось запустить freshclam: {error}")))?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if std::time::Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(CoreError::Update(String::from(
                            "freshclam не завершился за отведённое время",
                        )));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                Err(error) => return Err(CoreError::Update(error.to_string())),
            }
        };
        let mut stdout = String::new();
        let mut stderr = String::new();
        if let Some(mut pipe) = child.stdout.take() {
            use std::io::Read;
            let _ = pipe.read_to_string(&mut stdout);
        }
        if let Some(mut pipe) = child.stderr.take() {
            use std::io::Read;
            let _ = pipe.read_to_string(&mut stderr);
        }
        if !status.success() {
            return Err(CoreError::Update(stderr.trim().to_string()));
        }
        let text = format!("{stdout}\n{stderr}").to_lowercase();
        let updated = text.contains("updated") && !text.contains("up to date") && !text.contains("up-to-date");
        Ok(finish(database_dir, updated, progress))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_database_dir_fails_without_network() {
        let dir = std::env::temp_dir().join("rustyclam-updater-missing-xyz");
        let mut events = Vec::new();
        let result = update_databases(&dir, &mut |event| events.push(event));
        assert!(matches!(result, Err(CoreError::Update(_))));
        assert!(events.is_empty());
    }
}
