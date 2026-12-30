use crate::error::{CoreError, Result};
use crate::fsutil::{set_mode, write_private_atomic};
use crate::types::QuarantineEntry;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use chrono::Utc;
use rand::RngCore;
use rand::rngs::OsRng;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const KEY_FILE: &str = "quarantine.key";
const INDEX_FILE: &str = "index.json";
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;

#[derive(Debug, Clone)]
pub struct Quarantine {
    dir: PathBuf,
}

fn is_valid_id(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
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
        set_mode(&lock_path, 0o600);
        Ok(file)
    }

    pub fn add(&self, original_path: &Path, signature: &str) -> Result<QuarantineEntry> {
        let _lock = self.lock_exclusive()?;
        self.add_locked(original_path, signature)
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
        let mut file = std::fs::File::open(&canonical)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(CoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "quarantine target is not a regular file",
            )));
        }
        let mut data = Vec::with_capacity((metadata.len() as usize).min(16 * 1024 * 1024));
        file.read_to_end(&mut data)?;
        drop(file);

        let sha256 = hex_encode(&Sha256::digest(&data));
        let file_name = canonical
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| String::from("file"));
        let id = new_id();
        let cipher = self.cipher()?;
        let mut nonce_bytes = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce_bytes);
        let ciphertext = cipher
            .encrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &data,
                    aad: id.as_bytes(),
                },
            )
            .map_err(|_| CoreError::Crypto)?;

        let mut blob = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        blob.extend_from_slice(&nonce_bytes);
        blob.extend_from_slice(&ciphertext);

        let payload_path = self.payload_path(&id)?;
        write_private_new(&payload_path, &blob)?;

        let entry = QuarantineEntry {
            id: id.clone(),
            original_path: canonical.clone(),
            file_name,
            signature: signature.to_string(),
            quarantined_at: Utc::now(),
            size_bytes: data.len() as u64,
            sha256,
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
        let blob = std::fs::read(&payload_path)?;
        if blob.len() <= NONCE_LEN {
            return Err(CoreError::Crypto);
        }
        let (nonce_bytes, ciphertext) = blob.split_at(NONCE_LEN);
        let cipher = self.cipher()?;
        let plain = cipher
            .decrypt(
                Nonce::from_slice(nonce_bytes),
                Payload {
                    msg: ciphertext,
                    aad: id.as_bytes(),
                },
            )
            .map_err(|_| CoreError::Crypto)?;

        let (target, mut output) = create_restore_file(&entry.original_path)?;
        if let Err(error) = output.write_all(&plain).and_then(|_| output.sync_all()) {
            drop(output);
            let _ = std::fs::remove_file(&target);
            return Err(CoreError::Io(error));
        }
        drop(output);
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
    if let Some(parent) = original.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|error| CoreError::Restore(format!("{}: {error}", parent.display())))?;
        }
    }
    let mut candidates = restore_candidates(original);
    let parent = original.parent().unwrap_or_else(|| Path::new("."));
    let stem = original
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("file"));
    candidates.push(parent.join(format!("{stem}.restored.{}", rand::random::<u32>())));
    for candidate in candidates {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        match options.open(&candidate) {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(CoreError::Io(error)),
        }
    }
    Err(CoreError::Restore(format!(
        "cannot choose a free name for {}",
        original.display()
    )))
}

fn write_private_new(path: &Path, data: &[u8]) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = options.open(path)?;
    file.write_all(data)?;
    file.sync_all()?;
    set_mode(path, 0o600);
    Ok(())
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

        let stored = std::fs::read(quarantine.payload_path(&entry.id).unwrap()).unwrap();
        assert_ne!(&stored[NONCE_LEN..], payload);
        assert!(!String::from_utf8_lossy(&stored).contains("malicious"));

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
        assert_eq!(restored.file_name().unwrap().to_string_lossy(), "report.restored.txt");
        assert_eq!(std::fs::read(&restored).unwrap(), b"infected");
        assert_eq!(std::fs::read(&original).unwrap(), b"new clean content");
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
        assert_eq!(restored.file_name().unwrap().to_string_lossy(), "report.restored.txt");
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
        assert!(matches!(quarantine.delete(&entry.id), Err(CoreError::NotFound(_))));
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
        assert_eq!(std::fs::read_to_string(&index_path).unwrap(), "{ broken json");
        assert!(another.exists());
        assert!(quarantine.payload_path(&entry.id).unwrap().exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn invalid_ids_are_rejected() {
        let root = temp_root("ids");
        let quarantine = Quarantine::new(root.join("quarantine"));
        assert!(matches!(quarantine.restore("../evil"), Err(CoreError::NotFound(_))));
        assert!(matches!(quarantine.delete("../../etc/passwd"), Err(CoreError::NotFound(_))));
        assert!(matches!(quarantine.get("short"), Err(CoreError::NotFound(_))));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_entry_operations_return_not_found() {
        let root = temp_root("missing");
        let quarantine = Quarantine::new(root.join("quarantine"));
        assert!(matches!(quarantine.restore("nope"), Err(CoreError::NotFound(_))));
        assert!(matches!(quarantine.delete("nope"), Err(CoreError::NotFound(_))));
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
        let dir = root.join("quarantine");
        let quarantine = Quarantine::new(dir.clone());
        let entry = quarantine.add(&original, "Sig").unwrap();
        let dir_mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);
        let key_mode = std::fs::metadata(quarantine.key_path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(key_mode, 0o600);
        let payload_mode = std::fs::metadata(quarantine.payload_path(&entry.id).unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(payload_mode, 0o600);
        let restored = quarantine.restore(&entry.id).unwrap();
        let restored_mode = std::fs::metadata(&restored).unwrap().permissions().mode() & 0o777;
        assert_eq!(restored_mode, 0o600);
        let _ = std::fs::remove_dir_all(&root);
    }
}
