use crate::error::{CoreError, Result};
use crate::fsutil::{create_temp_file, set_mode, write_private_atomic};
use crate::types::QuarantineEntry;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use chrono::Utc;
use rand::RngCore;
use rand::rngs::OsRng;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const KEY_FILE: &str = "quarantine.key";
const INDEX_FILE: &str = "index.json";
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;
const MAGIC: &[u8; 8] = b"RQTN2\0\0\0";
const CHUNK_SIZE: usize = 1024 * 1024;
const TAG_LEN: usize = 16;
const HEADER_LEN: usize = 8 + NONCE_LEN;
const CHUNK_HEADER_LEN: usize = 8;
const MAX_CIPHERTEXT_LEN: usize = CHUNK_SIZE + TAG_LEN;

#[derive(Debug, Clone)]
pub struct Quarantine {
    dir: PathBuf,
}

fn is_valid_id(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn chunk_nonce(base_nonce: &[u8; NONCE_LEN], counter: u32) -> [u8; NONCE_LEN] {
    let mut nonce = *base_nonce;
    let counter_bytes = counter.to_le_bytes();
    for (slot, byte) in nonce[4..].iter_mut().zip(counter_bytes) {
        *slot ^= byte;
    }
    nonce
}

fn chunk_aad(id: &str, counter: u32) -> Vec<u8> {
    let mut aad = Vec::with_capacity(id.len() + 4);
    aad.extend_from_slice(id.as_bytes());
    aad.extend_from_slice(&counter.to_le_bytes());
    aad
}

fn read_full_chunk(file: &mut File, buffer: &mut [u8]) -> Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match file.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(count) => filled += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(CoreError::Io(error)),
        }
    }
    Ok(filled)
}

fn read_exact_corrupt(reader: &mut impl Read, buffer: &mut [u8]) -> Result<()> {
    match reader.read_exact(buffer) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Err(CoreError::Crypto),
        Err(error) => Err(CoreError::Io(error)),
    }
}

fn read_chunk_header(reader: &mut impl Read, buffer: &mut [u8; CHUNK_HEADER_LEN]) -> Result<bool> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) => {
                if filled == 0 {
                    return Ok(false);
                }
                return Err(CoreError::Crypto);
            }
            Ok(count) => filled += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(CoreError::Io(error)),
        }
    }
    Ok(true)
}

#[cfg(unix)]
fn apply_restored_metadata(path: &Path, mode: Option<u32>, mtime: Option<i64>) -> Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    if let Some(mode) = mode {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & 0o0777))?;
    }
    if let Some(seconds) = mtime {
        let c_path = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| CoreError::Restore(format!("путь содержит NUL: {}", path.display())))?;
        let seconds = libc::time_t::try_from(seconds)
            .map_err(|_| CoreError::Restore(String::from("invalid modification time")))?;
        let time = libc::timespec {
            tv_sec: seconds,
            tv_nsec: 0,
        };
        let times = [time, time];
        let ret = unsafe {
            libc::utimensat(
                libc::AT_FDCWD,
                c_path.as_ptr(),
                times.as_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if ret != 0 {
            return Err(CoreError::Io(std::io::Error::last_os_error()));
        }
    }
    Ok(())
}

#[cfg(not(unix))]
fn apply_restored_metadata(_path: &Path, _mode: Option<u32>, _mtime: Option<i64>) -> Result<()> {
    Ok(())
}

impl Quarantine {
    pub fn new(dir: PathBuf) -> Self {
        Quarantine { dir }
    }

    pub fn directory(&self) -> &Path {
        &self.dir
    }

    fn ensure_dir(&self) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        set_mode(&self.dir, 0o700);
        Ok(())
    }

    fn key_path(&self) -> PathBuf {
        self.dir.join(KEY_FILE)
    }

    fn index_path(&self) -> PathBuf {
        self.dir.join(INDEX_FILE)
    }

    fn payload_path(&self, id: &str) -> Result<PathBuf> {
        if !is_valid_id(id) {
            return Err(CoreError::NotFound(id.to_string()));
        }
        Ok(self.dir.join(format!("{id}.qtn")))
    }

    fn temp_payload_path(&self, id: &str) -> Result<PathBuf> {
        if !is_valid_id(id) {
            return Err(CoreError::NotFound(id.to_string()));
        }
        Ok(self.dir.join(format!("{id}.qtn.tmp")))
    }

    fn load_key(&self) -> Result<[u8; KEY_LEN]> {
        self.ensure_dir()?;
        let path = self.key_path();
        match read_key_file(&path)? {
            Some(key) => Ok(key),
            None => {
                let mut key = [0u8; KEY_LEN];
                OsRng.fill_bytes(&mut key);
                let mut options = std::fs::OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
                }
                match options.open(&path) {
                    Ok(mut file) => {
                        file.write_all(&key)?;
                        file.sync_all()?;
                        set_mode(&path, 0o600);
                        Ok(key)
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        read_key_file(&path)?.ok_or(CoreError::Crypto)
                    }
                    Err(error) => Err(CoreError::Io(error)),
                }
            }
        }
    }

    fn cipher(&self) -> Result<ChaCha20Poly1305> {
        let key = self.load_key()?;
        Ok(ChaCha20Poly1305::new(Key::from_slice(&key)))
    }

    fn load_index(&self) -> Result<Vec<QuarantineEntry>> {
        let path = self.index_path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let data = std::fs::read_to_string(&path)?;
        if data.trim().is_empty() {
            return Ok(Vec::new());
        }
        let mut entries: Vec<QuarantineEntry> = serde_json::from_str(&data)?;
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.quarantined_at));
        Ok(entries)
    }

    fn save_index(&self, entries: &[QuarantineEntry]) -> Result<()> {
        self.ensure_dir()?;
        let payload = serde_json::to_vec_pretty(entries)?;
        write_private_atomic(&self.index_path(), &payload)
    }

    pub fn list(&self) -> Result<Vec<QuarantineEntry>> {
        self.load_index()
    }

    pub fn get(&self, id: &str) -> Result<QuarantineEntry> {
        if !is_valid_id(id) {
            return Err(CoreError::NotFound(id.to_string()));
        }
        self.load_index()?
            .into_iter()
            .find(|entry| entry.id == id)
            .ok_or_else(|| CoreError::NotFound(id.to_string()))
    }

    fn lock_exclusive(&self) -> Result<std::fs::File> {
        self.ensure_dir()?;
        let lock_path = self.dir.join(".lock");
        let file = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)?;
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            let ret = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
            if ret != 0 {
                return Err(CoreError::Io(std::io::Error::last_os_error()));
            }
        }
        #[cfg(not(unix))]
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock) => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(std::fs::TryLockError::Error(error)) => return Err(CoreError::Io(error)),
            }
        }
        set_mode(&lock_path, 0o600);
        Ok(file)
    }

    pub fn add(&self, original_path: &Path, signature: &str) -> Result<QuarantineEntry> {
        let _lock = self.lock_exclusive()?;
        self.add_locked(original_path, signature)
    }

    fn encrypt_file_to_payload(
        &self,
        source: &mut File,
        cipher: &ChaCha20Poly1305,
        base_nonce: &[u8; NONCE_LEN],
        id: &str,
    ) -> Result<(String, u64)> {
        let payload_path = self.payload_path(id)?;
        let temp_path = self.temp_payload_path(id)?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let mut output = options.open(&temp_path)?;
        let result = (|| -> Result<(String, u64)> {
            output.write_all(MAGIC)?;
            output.write_all(base_nonce)?;
            let mut buffer = vec![0u8; CHUNK_SIZE];
            let mut hasher = Sha256::new();
            let mut total: u64 = 0;
            let mut counter: u32 = 0;
            loop {
                let plain_len = read_full_chunk(source, &mut buffer)?;
                if plain_len == 0 {
                    break;
                }
                let nonce_bytes = chunk_nonce(base_nonce, counter);
                let aad = chunk_aad(id, counter);
                let ciphertext = cipher
                    .encrypt(
                        Nonce::from_slice(&nonce_bytes),
                        Payload {
                            msg: &buffer[..plain_len],
                            aad: &aad,
                        },
                    )
                    .map_err(|_| CoreError::Crypto)?;
                let ciphertext_len =
                    u32::try_from(ciphertext.len()).map_err(|_| CoreError::Crypto)?;
                output.write_all(&counter.to_le_bytes())?;
                output.write_all(&ciphertext_len.to_le_bytes())?;
                output.write_all(&ciphertext)?;
                hasher.update(&buffer[..plain_len]);
                total = total
                    .checked_add(plain_len as u64)
                    .ok_or(CoreError::Crypto)?;
                counter = counter.checked_add(1).ok_or(CoreError::Crypto)?;
            }
            output.sync_all()?;
            Ok((hex_encode(&hasher.finalize()), total))
        })();
        let (sha256, size) = match result {
            Ok(values) => values,
            Err(error) => {
                drop(output);
                let _ = std::fs::remove_file(&temp_path);
                return Err(error);
            }
        };
        drop(output);
        set_mode(&temp_path, 0o600);
        if let Err(error) = std::fs::rename(&temp_path, &payload_path) {
            let _ = std::fs::remove_file(&temp_path);
            return Err(CoreError::Io(error));
        }
        Ok((sha256, size))
    }

    fn add_locked(&self, original_path: &Path, signature: &str) -> Result<QuarantineEntry> {
        self.ensure_dir()?;
        let mut entries = self.load_index()?;
        let link_meta = std::fs::symlink_metadata(original_path)?;
        if link_meta.file_type().is_symlink() {
            return Err(CoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "refusing to quarantine a symbolic link",
            )));
        }
        if !link_meta.is_file() {
            return Err(CoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "quarantine target is not a regular file",
            )));
        }
        let canonical = std::fs::canonicalize(original_path)?;
        let mut file = open_read_no_follow(&canonical)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(CoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "quarantine target is not a regular file",
            )));
        }
        #[cfg(unix)]
        let (original_mode, original_mtime) = {
            use std::os::unix::fs::MetadataExt;
            (Some(metadata.mode() & 0o7777), Some(metadata.mtime()))
        };
        #[cfg(not(unix))]
        let (original_mode, original_mtime) = (None, None);

        let file_name = canonical
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| String::from("file"));
        let id = new_id();
        let payload_path = self.payload_path(&id)?;
        let cipher = self.cipher()?;
        let mut base_nonce = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut base_nonce);
        let (sha256, size_bytes) =
            self.encrypt_file_to_payload(&mut file, &cipher, &base_nonce, &id)?;
        drop(file);
        if let Err(error) = ensure_same_regular_file(&canonical, &metadata) {
            let _ = std::fs::remove_file(&payload_path);
            return Err(error);
        }

        let entry = QuarantineEntry {
            id: id.clone(),
            original_path: canonical.clone(),
            file_name,
            signature: signature.to_string(),
            quarantined_at: Utc::now(),
            size_bytes,
            sha256,
            original_mode,
            original_mtime,
        };
        entries.insert(0, entry.clone());
        if let Err(error) = self.save_index(&entries) {
            let _ = std::fs::remove_file(&payload_path);
            return Err(error);
        }

        if let Err(error) = std::fs::remove_file(&canonical) {
            let _ = std::fs::remove_file(&payload_path);
            entries.retain(|item| item.id != entry.id);
            let _ = self.save_index(&entries);
            return Err(CoreError::Io(error));
        }
        Ok(entry)
    }

    pub fn restore(&self, id: &str) -> Result<PathBuf> {
        let _lock = self.lock_exclusive()?;
        self.restore_locked(id)
    }

    fn restore_locked(&self, id: &str) -> Result<PathBuf> {
        if !is_valid_id(id) {
            return Err(CoreError::NotFound(id.to_string()));
        }
        let mut entries = self.load_index()?;
        let position = entries
            .iter()
            .position(|entry| entry.id == id)
            .ok_or_else(|| CoreError::NotFound(id.to_string()))?;
        let entry = entries[position].clone();
        let payload_path = self.payload_path(id)?;
        let mut payload = open_read_no_follow(&payload_path)?;
        if !payload.metadata()?.is_file() {
            return Err(CoreError::Crypto);
        }
        let mut header = [0u8; HEADER_LEN];
        read_exact_corrupt(&mut payload, &mut header)?;
        if &header[..MAGIC.len()] != MAGIC {
            return Err(CoreError::Crypto);
        }
        let mut base_nonce = [0u8; NONCE_LEN];
        base_nonce.copy_from_slice(&header[MAGIC.len()..]);
        let cipher = self.cipher()?;

        let (temp_path, mut output) = create_restore_file(&entry.original_path)?;
        let restore_result = (|| -> Result<()> {
            let mut hasher = Sha256::new();
            let mut total: u64 = 0;
            let mut expected_counter: u32 = 0;
            loop {
                let mut chunk_header = [0u8; CHUNK_HEADER_LEN];
                if !read_chunk_header(&mut payload, &mut chunk_header)? {
                    break;
                }
                let counter = u32::from_le_bytes(
                    chunk_header[0..4]
                        .try_into()
                        .map_err(|_| CoreError::Crypto)?,
                );
                let ciphertext_len = u32::from_le_bytes(
                    chunk_header[4..8]
                        .try_into()
                        .map_err(|_| CoreError::Crypto)?,
                );
                if counter != expected_counter {
                    return Err(CoreError::Crypto);
                }
                let ciphertext_len =
                    usize::try_from(ciphertext_len).map_err(|_| CoreError::Crypto)?;
                if !(TAG_LEN..=MAX_CIPHERTEXT_LEN).contains(&ciphertext_len) {
                    return Err(CoreError::Crypto);
                }
                let mut ciphertext = vec![0u8; ciphertext_len];
                read_exact_corrupt(&mut payload, &mut ciphertext)?;
                let nonce_bytes = chunk_nonce(&base_nonce, counter);
                let aad = chunk_aad(id, counter);
                let plain = cipher
                    .decrypt(
                        Nonce::from_slice(&nonce_bytes),
                        Payload {
                            msg: &ciphertext,
                            aad: &aad,
                        },
                    )
                    .map_err(|_| CoreError::Crypto)?;
                if plain.len() > CHUNK_SIZE {
                    return Err(CoreError::Crypto);
                }
                total = total
                    .checked_add(plain.len() as u64)
                    .ok_or(CoreError::Crypto)?;
                if total > entry.size_bytes {
                    return Err(CoreError::Crypto);
                }
                hasher.update(&plain);
                output.write_all(&plain)?;
                expected_counter = counter.checked_add(1).ok_or(CoreError::Crypto)?;
            }
            if total != entry.size_bytes || hex_encode(&hasher.finalize()) != entry.sha256 {
                return Err(CoreError::Crypto);
            }
            output.sync_all()?;
            Ok(())
        })();
        if let Err(error) = restore_result {
            drop(output);
            let _ = std::fs::remove_file(&temp_path);
            return Err(error);
        }
        drop(output);
        if let Err(error) =
            apply_restored_metadata(&temp_path, entry.original_mode, entry.original_mtime)
        {
            let _ = std::fs::remove_file(&temp_path);
            return Err(error);
        }
        let target = match publish_restored(&temp_path, &entry.original_path) {
            Ok(target) => {
                let _ = std::fs::remove_file(&temp_path);
                target
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temp_path);
                return Err(error);
            }
        };
        entries.remove(position);
        if let Err(error) = self.save_index(&entries) {
            let _ = std::fs::remove_file(&target);
            return Err(error);
        }
        let _ = std::fs::remove_file(&payload_path);
        Ok(target)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let _lock = self.lock_exclusive()?;
        self.delete_locked(id)
    }

    fn delete_locked(&self, id: &str) -> Result<()> {
        if !is_valid_id(id) {
            return Err(CoreError::NotFound(id.to_string()));
        }
        let mut entries = self.load_index()?;
        let before = entries.len();
        entries.retain(|entry| entry.id != id);
        if entries.len() == before {
            return Err(CoreError::NotFound(id.to_string()));
        }
        let payload_path = self.payload_path(id)?;
        self.save_index(&entries)?;
        if payload_path.exists() {
            let _ = std::fs::remove_file(&payload_path);
        }
        Ok(())
    }

    pub fn purge_file(&self, id: &str) -> Result<()> {
        self.delete(id)
    }
}

fn open_read_no_follow(path: &Path) -> Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    Ok(options.open(path)?)
}

#[cfg(unix)]
fn ensure_same_regular_file(path: &Path, opened: &std::fs::Metadata) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let current = std::fs::symlink_metadata(path)?;
    if current.file_type().is_symlink()
        || !current.is_file()
        || current.dev() != opened.dev()
        || current.ino() != opened.ino()
    {
        return Err(CoreError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "quarantine target changed before removal",
        )));
    }
    Ok(())
}

#[cfg(not(unix))]
fn ensure_same_regular_file(path: &Path, _opened: &std::fs::Metadata) -> Result<()> {
    let current = std::fs::symlink_metadata(path)?;
    if current.file_type().is_symlink() || !current.is_file() {
        return Err(CoreError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "quarantine target changed before removal",
        )));
    }
    Ok(())
}

fn read_key_file(path: &Path) -> Result<Option<[u8; KEY_LEN]>> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.file_type().is_file() => return Err(CoreError::Crypto),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(CoreError::Io(error)),
    }
    let bytes = std::fs::read(path)?;
    if bytes.len() != KEY_LEN {
        return Err(CoreError::Crypto);
    }
    let mut key = [0u8; KEY_LEN];
    key.copy_from_slice(&bytes);
    Ok(Some(key))
}

fn new_id() -> String {
    format!(
        "{:016x}{:016x}{:08x}",
        rand::random::<u64>(),
        rand::random::<u64>(),
        rand::random::<u32>()
    )
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

fn restore_candidates(original: &Path) -> Vec<PathBuf> {
    let parent = original.parent().unwrap_or_else(|| Path::new("."));
    let stem = original
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("file"));
    let extension = original
        .extension()
        .map(|value| value.to_string_lossy().into_owned());
    let mut candidates = Vec::with_capacity(64);
    candidates.push(original.to_path_buf());
    for counter in 1..=256u32 {
        let suffix = if counter == 1 {
            String::from(".restored")
        } else {
            format!(".restored.{counter}")
        };
        let name = match &extension {
            Some(ext) => format!("{stem}{suffix}.{ext}"),
            None => format!("{stem}{suffix}"),
        };
        candidates.push(parent.join(name));
    }
    candidates
}

fn create_restore_file(original: &Path) -> Result<(PathBuf, std::fs::File)> {
    let parent = original
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .map_err(|error| CoreError::Restore(format!("{}: {error}", parent.display())))?;
    let file_name = original
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("file"));
    create_temp_file(parent, &format!("restore-{file_name}"))
}

fn publish_restored(temp: &Path, original: &Path) -> Result<PathBuf> {
    let parent = original
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let stem = original
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("file"));
    let mut candidates = restore_candidates(original);
    candidates.push(parent.join(format!("{stem}.restored.{}", rand::random::<u32>())));
    for candidate in candidates {
        match std::fs::hard_link(temp, &candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(CoreError::Io(error)),
        }
    }
    Err(CoreError::Restore(format!(
        "cannot choose a free name for {}",
        original.display()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-quarantine-{}-{}-{}",
            name,
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn parse_payload_chunks(blob: &[u8]) -> Vec<(u32, usize)> {
        assert!(blob.len() >= HEADER_LEN);
        assert_eq!(&blob[..MAGIC.len()], MAGIC);
        let mut offset = HEADER_LEN;
        let mut chunks = Vec::new();
        while offset < blob.len() {
            assert!(offset + CHUNK_HEADER_LEN <= blob.len());
            let counter = u32::from_le_bytes(blob[offset..offset + 4].try_into().unwrap());
            let len = u32::from_le_bytes(blob[offset + 4..offset + 8].try_into().unwrap()) as usize;
            offset += CHUNK_HEADER_LEN;
            assert!(offset + len <= blob.len());
            chunks.push((counter, len));
            offset += len;
        }
        assert_eq!(offset, blob.len());
        chunks
    }

    #[test]
    fn add_moves_file_into_encrypted_storage() {
        let root = temp_root("add");
        let original = root.join("virus.bin");
        let payload = b"malicious payload bytes";
        std::fs::write(&original, payload).unwrap();

        let quarantine = Quarantine::new(root.join("quarantine"));
        let entry = quarantine.add(&original, "Test-Signature").unwrap();

        assert!(!original.exists());
        assert_eq!(entry.file_name, "virus.bin");
        assert_eq!(entry.signature, "Test-Signature");
        assert_eq!(entry.size_bytes, payload.len() as u64);
        assert_eq!(entry.sha256.len(), 64);
        assert_eq!(entry.original_path, original);
        assert_eq!(entry.sha256, hex_encode(&Sha256::digest(payload)));

        let stored = std::fs::read(quarantine.payload_path(&entry.id).unwrap()).unwrap();
        assert_eq!(&stored[..MAGIC.len()], MAGIC);
        assert_ne!(&stored[HEADER_LEN + CHUNK_HEADER_LEN..], payload);
        assert!(!String::from_utf8_lossy(&stored).contains("malicious"));
        let chunks = parse_payload_chunks(&stored);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].0, 0);
        assert_eq!(chunks[0].1, payload.len() + TAG_LEN);

        let listed = quarantine.list().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0], entry);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_recovers_content_and_removes_entry() {
        let root = temp_root("restore");
        let original = root.join("doc.pdf");
        let payload = b"%PDF-1.4 fake infected document";
        std::fs::write(&original, payload).unwrap();

        let quarantine = Quarantine::new(root.join("quarantine"));
        let entry = quarantine.add(&original, "Pdf-Signature").unwrap();
        let restored = quarantine.restore(&entry.id).unwrap();

        assert_eq!(restored, original);
        assert_eq!(std::fs::read(&restored).unwrap(), payload);
        assert!(quarantine.list().unwrap().is_empty());
        assert!(!quarantine.payload_path(&entry.id).unwrap().exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn large_multichunk_roundtrip_preserves_content_and_metadata() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let root = temp_root("large");
        let original = root.join("large.bin");
        let data: Vec<u8> = (0..(3 * 1024 * 1024 + 12_345))
            .map(|index| ((index * 31 + 7) % 251) as u8)
            .collect();
        std::fs::write(&original, &data).unwrap();
        std::fs::set_permissions(&original, std::fs::Permissions::from_mode(0o640)).unwrap();
        let fixed_mtime: i64 = 1_600_000_000;
        let c_path = std::ffi::CString::new(original.to_str().unwrap()).unwrap();
        let time = libc::timespec {
            tv_sec: fixed_mtime as libc::time_t,
            tv_nsec: 0,
        };
        let times = [time, time];
        let ret = unsafe {
            libc::utimensat(
                libc::AT_FDCWD,
                c_path.as_ptr(),
                times.as_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        assert_eq!(ret, 0);

        let quarantine = Quarantine::new(root.join("quarantine"));
        let entry = quarantine.add(&original, "Large-Sig").unwrap();
        assert_eq!(entry.size_bytes, data.len() as u64);
        assert_eq!(entry.original_mode, Some(0o640));
        assert_eq!(entry.original_mtime, Some(fixed_mtime));
        assert_eq!(entry.sha256, hex_encode(&Sha256::digest(&data)));
        assert!(!original.exists());

        let payload_path = quarantine.payload_path(&entry.id).unwrap();
        let stored = std::fs::read(&payload_path).unwrap();
        let chunks = parse_payload_chunks(&stored);
        assert!(chunks.len() >= 4);
        for (index, (counter, len)) in chunks.iter().enumerate() {
            assert_eq!(*counter as usize, index);
            if index + 1 < chunks.len() {
                assert_eq!(*len, CHUNK_SIZE + TAG_LEN);
            }
        }

        let restored = quarantine.restore(&entry.id).unwrap();
        assert_eq!(restored, original);
        assert_eq!(std::fs::read(&restored).unwrap(), data);
        let metadata = std::fs::metadata(&restored).unwrap();
        assert_eq!(metadata.permissions().mode() & 0o7777, 0o640);
        assert_eq!(metadata.mtime(), fixed_mtime);
        assert!(quarantine.list().unwrap().is_empty());
        assert!(!payload_path.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_does_not_overwrite_existing_file() {
        let root = temp_root("conflict");
        let original = root.join("report.txt");
        std::fs::write(&original, b"infected").unwrap();

        let quarantine = Quarantine::new(root.join("quarantine"));
        let entry = quarantine.add(&original, "Sig").unwrap();
        std::fs::write(&original, b"new clean content").unwrap();

        let restored = quarantine.restore(&entry.id).unwrap();
        assert_ne!(restored, original);
        assert_eq!(
            restored.file_name().unwrap().to_string_lossy(),
            "report.restored.txt"
        );
        assert_eq!(std::fs::read(&restored).unwrap(), b"infected");
        assert_eq!(std::fs::read(&original).unwrap(), b"new clean content");
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .collect();
        entries.sort();
        let mut expected = vec![root.join("quarantine"), original.clone(), restored.clone()];
        expected.sort();
        assert_eq!(entries, expected);
        assert!(quarantine.list().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn restored_metadata_masks_special_mode_bits() {
        use std::os::unix::fs::PermissionsExt;
        let root = temp_root("mode-mask");
        let path = root.join("restored.bin");
        std::fs::write(&path, b"data").unwrap();
        apply_restored_metadata(&path, Some(0o6755), None).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode, 0o755);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn restore_rejects_symlinked_payload() {
        use std::os::unix::fs::symlink;
        let root = temp_root("symlink-payload");
        let original = root.join("report.txt");
        std::fs::write(&original, b"infected").unwrap();
        let quarantine = Quarantine::new(root.join("quarantine"));
        let entry = quarantine.add(&original, "Sig").unwrap();
        let payload_path = quarantine.payload_path(&entry.id).unwrap();
        let decoy = root.join("decoy.bin");
        std::fs::write(&decoy, b"decoy").unwrap();
        std::fs::remove_file(&payload_path).unwrap();
        symlink(&decoy, &payload_path).unwrap();

        assert!(quarantine.restore(&entry.id).is_err());
        assert_eq!(std::fs::read(&decoy).unwrap(), b"decoy");
        assert!(!original.exists());
        assert_eq!(quarantine.list().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn restore_does_not_follow_symlinks() {
        use std::os::unix::fs::symlink;
        let root = temp_root("symlink-restore");
        let original = root.join("report.txt");
        std::fs::write(&original, b"infected").unwrap();
        let quarantine = Quarantine::new(root.join("quarantine"));
        let entry = quarantine.add(&original, "Sig").unwrap();
        let decoy = root.join("decoy.txt");
        std::fs::write(&decoy, b"decoy").unwrap();
        symlink(&decoy, &original).unwrap();

        let restored = quarantine.restore(&entry.id).unwrap();
        assert_ne!(restored, original);
        assert_eq!(std::fs::read(&decoy).unwrap(), b"decoy");
        assert_eq!(
            restored.file_name().unwrap().to_string_lossy(),
            "report.restored.txt"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn add_refuses_symlinks() {
        use std::os::unix::fs::symlink;
        let root = temp_root("symlink-add");
        let target = root.join("real.bin");
        std::fs::write(&target, b"data").unwrap();
        let link = root.join("link.bin");
        symlink(&target, &link).unwrap();
        let quarantine = Quarantine::new(root.join("quarantine"));
        assert!(quarantine.add(&link, "Sig").is_err());
        assert!(target.exists());
        assert!(quarantine.list().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn delete_removes_entry_and_payload() {
        let root = temp_root("delete");
        let original = root.join("drop.exe");
        std::fs::write(&original, b"evil").unwrap();
        let quarantine = Quarantine::new(root.join("quarantine"));
        let entry = quarantine.add(&original, "Sig").unwrap();

        quarantine.delete(&entry.id).unwrap();
        assert!(quarantine.list().unwrap().is_empty());
        assert!(!quarantine.payload_path(&entry.id).unwrap().exists());
        assert!(matches!(
            quarantine.delete(&entry.id),
            Err(CoreError::NotFound(_))
        ));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn list_is_sorted_newest_first() {
        let root = temp_root("sorted");
        let quarantine = Quarantine::new(root.join("quarantine"));
        let first = root.join("first.txt");
        let second = root.join("second.txt");
        std::fs::write(&first, b"one").unwrap();
        let first_entry = quarantine.add(&first, "Sig-A").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(&second, b"two").unwrap();
        let second_entry = quarantine.add(&second, "Sig-B").unwrap();
        let listed = quarantine.list().unwrap();
        assert_eq!(listed[0].id, second_entry.id);
        assert_eq!(listed[1].id, first_entry.id);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupted_blob_fails_restore_and_keeps_entry() {
        let root = temp_root("corrupted");
        let original = root.join("file.bin");
        std::fs::write(&original, b"data").unwrap();
        let quarantine = Quarantine::new(root.join("quarantine"));
        let entry = quarantine.add(&original, "Sig").unwrap();

        let payload_path = quarantine.payload_path(&entry.id).unwrap();
        let mut blob = std::fs::read(&payload_path).unwrap();
        let last = blob.len() - 1;
        blob[last] ^= 0xff;
        std::fs::write(&payload_path, blob).unwrap();

        assert!(quarantine.restore(&entry.id).is_err());
        assert_eq!(quarantine.list().unwrap().len(), 1);
        assert!(!original.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupted_second_chunk_removes_partial_restore() {
        let root = temp_root("corrupted-chunk");
        let original = root.join("file.bin");
        let data = vec![7u8; CHUNK_SIZE + 1024];
        std::fs::write(&original, &data).unwrap();
        let quarantine = Quarantine::new(root.join("quarantine"));
        let entry = quarantine.add(&original, "Sig").unwrap();

        let payload_path = quarantine.payload_path(&entry.id).unwrap();
        let mut blob = std::fs::read(&payload_path).unwrap();
        let second_chunk = HEADER_LEN + CHUNK_HEADER_LEN + CHUNK_SIZE + TAG_LEN;
        let target = second_chunk + CHUNK_HEADER_LEN + 4;
        blob[target] ^= 0xff;
        std::fs::write(&payload_path, blob).unwrap();

        assert!(quarantine.restore(&entry.id).is_err());
        assert_eq!(quarantine.list().unwrap().len(), 1);
        assert!(!original.exists());
        assert!(payload_path.exists());
        let entries: Vec<PathBuf> = std::fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .collect();
        assert_eq!(entries, vec![root.join("quarantine")]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn absurd_chunk_length_is_rejected() {
        let root = temp_root("absurd-length");
        let original = root.join("file.bin");
        std::fs::write(&original, b"data").unwrap();
        let quarantine = Quarantine::new(root.join("quarantine"));
        let entry = quarantine.add(&original, "Sig").unwrap();

        let payload_path = quarantine.payload_path(&entry.id).unwrap();
        let mut blob = std::fs::read(&payload_path).unwrap();
        blob[HEADER_LEN + 4..HEADER_LEN + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        std::fs::write(&payload_path, blob).unwrap();

        assert!(quarantine.restore(&entry.id).is_err());
        assert_eq!(quarantine.list().unwrap().len(), 1);
        assert!(!original.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupted_index_is_not_overwritten() {
        let root = temp_root("corrupt-index");
        let original = root.join("file.bin");
        std::fs::write(&original, b"data").unwrap();
        let dir = root.join("quarantine");
        let quarantine = Quarantine::new(dir.clone());
        let entry = quarantine.add(&original, "Sig").unwrap();
        let index_path = dir.join("index.json");
        std::fs::write(&index_path, b"{ broken json").unwrap();

        let another = root.join("another.bin");
        std::fs::write(&another, b"more data").unwrap();
        assert!(quarantine.add(&another, "Sig").is_err());
        assert_eq!(
            std::fs::read_to_string(&index_path).unwrap(),
            "{ broken json"
        );
        assert!(another.exists());
        assert!(quarantine.payload_path(&entry.id).unwrap().exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn invalid_ids_are_rejected() {
        let root = temp_root("ids");
        let quarantine = Quarantine::new(root.join("quarantine"));
        assert!(matches!(
            quarantine.restore("../evil"),
            Err(CoreError::NotFound(_))
        ));
        assert!(matches!(
            quarantine.delete("../../etc/passwd"),
            Err(CoreError::NotFound(_))
        ));
        assert!(matches!(
            quarantine.get("short"),
            Err(CoreError::NotFound(_))
        ));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_entry_operations_return_not_found() {
        let root = temp_root("missing");
        let quarantine = Quarantine::new(root.join("quarantine"));
        assert!(matches!(
            quarantine.restore("nope"),
            Err(CoreError::NotFound(_))
        ));
        assert!(matches!(
            quarantine.delete("nope"),
            Err(CoreError::NotFound(_))
        ));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn concurrent_adds_keep_all_entries() {
        let root = temp_root("concurrent");
        let quarantine = std::sync::Arc::new(Quarantine::new(root.join("quarantine")));
        let mut handles = Vec::new();
        for index in 0..6 {
            let quarantine = quarantine.clone();
            let dir = root.clone();
            handles.push(std::thread::spawn(move || {
                let path = dir.join(format!("file-{index}.bin"));
                std::fs::write(&path, format!("payload-{index}")).unwrap();
                quarantine.add(&path, "Test-Sig").unwrap();
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        let listed = quarantine.list().unwrap();
        assert_eq!(listed.len(), 6);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn storage_permissions_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let root = temp_root("perms");
        let original = root.join("secret.bin");
        std::fs::write(&original, b"data").unwrap();
        std::fs::set_permissions(&original, std::fs::Permissions::from_mode(0o640)).unwrap();
        let dir = root.join("quarantine");
        let quarantine = Quarantine::new(dir.clone());
        let entry = quarantine.add(&original, "Sig").unwrap();
        assert_eq!(entry.original_mode, Some(0o640));
        let dir_mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);
        let key_mode = std::fs::metadata(quarantine.key_path())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(key_mode, 0o600);
        let payload_mode = std::fs::metadata(quarantine.payload_path(&entry.id).unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(payload_mode, 0o600);
        let restored = quarantine.restore(&entry.id).unwrap();
        let restored_mode = std::fs::metadata(&restored).unwrap().permissions().mode() & 0o7777;
        assert_eq!(restored_mode, 0o640);
        let _ = std::fs::remove_dir_all(&root);
    }
}
