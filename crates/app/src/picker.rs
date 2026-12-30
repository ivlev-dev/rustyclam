use crate::format::format_bytes;
use crate::i18n::Strings;
use rustyclam_protocol::types::Language;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickerPurpose {
    ScanFolder,
    ScanFile,
    ExcludeFolder,
    DatabaseFolder,
}

impl PickerPurpose {
    pub fn is_file_mode(self) -> bool {
        matches!(self, PickerPurpose::ScanFile)
    }

    pub fn title(self, s: &Strings) -> &'static str {
        match self {
            PickerPurpose::ScanFile => s.picker_file_title,
            _ => s.picker_folder_title,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Clone)]
pub struct PickerState {
    pub purpose: PickerPurpose,
    pub current_dir: PathBuf,
    pub entries: Vec<PickerEntry>,
    pub selected_file: Option<PathBuf>,
    pub error: Option<String>,
    pub loading: bool,
    load_id: u64,
}

pub struct PickerLoad {
    pub id: u64,
    pub purpose: PickerPurpose,
    pub dir: PathBuf,
}

pub fn load_entries(
    purpose: PickerPurpose,
    dir: &std::path::Path,
) -> Result<Vec<PickerEntry>, String> {
    let read = std::fs::read_dir(dir).map_err(|error| error.to_string())?;
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        let is_dir = metadata.is_dir();
        if !is_dir && !metadata.is_file() {
            continue;
        }
        if !purpose.is_file_mode() && !is_dir {
            continue;
        }
        let item = PickerEntry {
            name,
            path,
            is_dir,
            size: if is_dir { 0 } else { metadata.len() },
        };
        if is_dir {
            dirs.push(item);
        } else {
            files.push(item);
        }
    }
    dirs.sort_by_key(|a| a.name.to_lowercase());
    files.sort_by_key(|a| a.name.to_lowercase());
    dirs.extend(files);
    Ok(dirs)
}

#[allow(dead_code)]
impl PickerState {
    pub fn pending(purpose: PickerPurpose, current_dir: PathBuf) -> Self {
        PickerState {
            purpose,
            current_dir,
            entries: Vec::new(),
            selected_file: None,
            error: None,
            loading: true,
            load_id: 0,
        }
    }

    pub fn open(purpose: PickerPurpose, start_dir: PathBuf) -> Self {
        let start = if start_dir.is_dir() {
            start_dir
        } else {
            home_dir()
        };
        let mut state = PickerState::pending(purpose, start);
        state.reload();
        state
    }

    pub fn begin_reload(&mut self) -> PickerLoad {
        self.load_id = self.load_id.wrapping_add(1);
        self.entries.clear();
        self.selected_file = None;
        self.error = None;
        self.loading = true;
        PickerLoad {
            id: self.load_id,
            purpose: self.purpose,
            dir: self.current_dir.clone(),
        }
    }

    pub fn apply_reload(&mut self, load_id: u64, result: Result<Vec<PickerEntry>, String>) {
        if load_id != self.load_id {
            return;
        }
        self.loading = false;
        match result {
            Ok(entries) => self.entries = entries,
            Err(error) => self.error = Some(error),
        }
    }

    pub fn reload(&mut self) {
        self.load_id = self.load_id.wrapping_add(1);
        self.entries.clear();
        self.selected_file = None;
        self.error = None;
        self.loading = false;
        match load_entries(self.purpose, &self.current_dir) {
            Ok(entries) => self.entries = entries,
            Err(error) => self.error = Some(error),
        }
    }

    pub fn navigate(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.current_dir = dir;
            self.reload();
        }
    }

    pub fn go_up(&mut self) {
        if let Some(parent) = self.current_dir.parent() {
            self.current_dir = parent.to_path_buf();
            self.reload();
        }
    }

    pub fn go_home(&mut self) {
        self.navigate(home_dir());
    }

    pub fn select(&mut self, path: PathBuf) {
        self.selected_file = Some(path);
    }

    pub fn can_confirm(&self) -> bool {
        if self.purpose.is_file_mode() {
            self.selected_file.is_some()
        } else {
            true
        }
    }

    pub fn confirm_path(&self) -> Option<PathBuf> {
        if self.purpose.is_file_mode() {
            self.selected_file.clone()
        } else {
            Some(self.current_dir.clone())
        }
    }
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn picker_confirm_label(purpose: PickerPurpose, s: &Strings) -> &'static str {
    if purpose.is_file_mode() {
        s.picker_select_file
    } else {
        s.picker_select_folder
    }
}

pub fn entry_size_label(entry: &PickerEntry, language: Language) -> String {
    if entry.is_dir {
        String::new()
    } else {
        format_bytes(entry.size, language)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rustyclam-picker-{}-{}-{}",
            name,
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn folder_mode_lists_only_directories_sorted() {
        let root = work_dir("folders");
        std::fs::create_dir(root.join("beta")).unwrap();
        std::fs::create_dir(root.join("Alpha")).unwrap();
        std::fs::write(root.join("file.txt"), b"data").unwrap();
        std::fs::write(root.join(".hidden"), b"data").unwrap();
        let picker = PickerState::open(PickerPurpose::ScanFolder, root.clone());
        let names: Vec<&str> = picker
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(names, vec!["Alpha", "beta"]);
        assert!(picker.entries.iter().all(|entry| entry.is_dir));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn file_mode_lists_directories_before_files() {
        let root = work_dir("files");
        std::fs::create_dir(root.join("zeta")).unwrap();
        std::fs::write(root.join("a.txt"), b"hello").unwrap();
        std::fs::write(root.join("b.bin"), b"hello").unwrap();
        let picker = PickerState::open(PickerPurpose::ScanFile, root.clone());
        let names: Vec<&str> = picker
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(names, vec!["zeta", "a.txt", "b.bin"]);
        assert_eq!(picker.entries[1].size, 5);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn navigation_changes_directory_and_selection() {
        let root = work_dir("nav");
        let nested = root.join("nested");
        std::fs::create_dir(&nested).unwrap();
        std::fs::write(nested.join("target.txt"), b"x").unwrap();

        let mut picker = PickerState::open(PickerPurpose::ScanFile, root.clone());
        picker.navigate(nested.clone());
        assert_eq!(picker.current_dir, nested);
        assert!(!picker.can_confirm());
        let file = nested.join("target.txt");
        picker.select(file.clone());
        assert!(picker.can_confirm());
        assert_eq!(picker.confirm_path(), Some(file));
        picker.go_up();
        assert_eq!(picker.current_dir, root);
        assert!(picker.selected_file.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn folder_mode_is_always_confirmable() {
        let root = work_dir("folder-confirm");
        let picker = PickerState::open(PickerPurpose::ExcludeFolder, root.clone());
        assert!(picker.can_confirm());
        assert_eq!(picker.confirm_path(), Some(root.clone()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unreadable_directory_sets_error() {
        let root = work_dir("error");
        let missing = root.join("does-not-exist");
        let mut picker = PickerState {
            purpose: PickerPurpose::ScanFolder,
            current_dir: missing,
            entries: Vec::new(),
            selected_file: None,
            error: None,
            loading: false,
            load_id: 0,
        };
        picker.reload();
        assert!(picker.error.is_some());
        assert!(picker.entries.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn open_falls_back_to_home_for_missing_directory() {
        let root = work_dir("fallback");
        let missing = root.join("nope");
        let picker = PickerState::open(PickerPurpose::ScanFolder, missing);
        assert!(picker.current_dir.is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }
}
