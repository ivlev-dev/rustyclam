use std::path::{Path, PathBuf};

const INCLUDE_DIR_CANDIDATES: &[&str] = &[
    "/usr/include",
    "/usr/include/clamav",
    "/usr/local/include",
    "/usr/local/include/clamav",
    "/opt/homebrew/include",
    "/opt/homebrew/include/clamav",
    "/opt/local/include",
    "/opt/local/include/clamav",
];

const LIB_DIR_CANDIDATES: &[&str] = &[
    "/usr/lib",
    "/usr/lib64",
    "/usr/lib/x86_64-linux-gnu",
    "/usr/lib/aarch64-linux-gnu",
    "/usr/lib/arm-linux-gnueabihf",
    "/usr/lib/i386-linux-gnu",
    "/usr/local/lib",
    "/usr/local/lib64",
    "/opt/homebrew/lib",
    "/opt/local/lib",
];

const FRESHCLAM_LIB_NAMES: &[&str] = &[
    "libfreshclam.so",
    "libfreshclam.dylib",
    "libfreshclam.a",
    "libfreshclam.dll.a",
    "freshclam.lib",
    "libfreshclam.lib",
];

#[cfg(windows)]
fn env_paths(variable: &str) -> Vec<PathBuf> {
    match std::env::var_os(variable) {
        Some(value) => std::env::split_paths(&value).collect(),
        None => Vec::new(),
    }
}

fn env_dir(variable: &str) -> Option<PathBuf> {
    let value = std::env::var_os(variable)?;
    if value.is_empty() {
        None
    } else {
        Some(PathBuf::from(value))
    }
}

fn vcpkg_prefixes() -> Vec<PathBuf> {
    let mut prefixes = Vec::new();
    let Some(root) = std::env::var_os("VCPKG_ROOT") else {
        return prefixes;
    };
    let root = PathBuf::from(root);
    for triple in [
        "x64-windows",
        "x64-windows-static",
        "x86-windows",
        "arm64-windows",
        "x64-linux",
        "x64-osx",
        "arm64-osx",
    ] {
        let installed = root.join("installed").join(triple);
        if installed.is_dir() {
            prefixes.push(installed);
        }
    }
    prefixes
}

fn include_candidates() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = INCLUDE_DIR_CANDIDATES.iter().map(PathBuf::from).collect();
    for prefix in vcpkg_prefixes() {
        dirs.push(prefix.join("include"));
        dirs.push(prefix.join("include").join("clamav"));
    }
    #[cfg(windows)]
    {
        for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(root) = std::env::var_os(variable) {
                let root = PathBuf::from(root).join("ClamAV");
                dirs.push(root.join("include"));
                dirs.push(root.join("include").join("clamav"));
            }
        }
        dirs.extend(env_paths("INCLUDE"));
    }
    dirs
}

fn lib_search_candidates() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = LIB_DIR_CANDIDATES.iter().map(PathBuf::from).collect();
    for prefix in vcpkg_prefixes() {
        dirs.push(prefix.join("lib"));
    }
    #[cfg(windows)]
    {
        for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(root) = std::env::var_os(variable) {
                let root = PathBuf::from(root).join("ClamAV");
                dirs.push(root.join("lib"));
                dirs.push(root.join("bin"));
            }
        }
        dirs.extend(env_paths("LIB"));
    }
    dirs
}

fn has_header(dirs: &[PathBuf], name: &str) -> bool {
    dirs.iter()
        .any(|dir| dir.join(name).is_file() || dir.join("clamav").join(name).is_file())
}

fn has_library(dir: &Path, names: &[&str]) -> bool {
    names.iter().any(|name| dir.join(name).exists())
}

fn custom_paths() -> Option<(PathBuf, Option<PathBuf>)> {
    let lib_dir = env_dir("CLAMAV_LIB_DIR")?;
    let include_dir = env_dir("CLAMAV_INCLUDE_DIR");
    Some((lib_dir, include_dir))
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CLAMAV_LIB_DIR");
    println!("cargo:rerun-if-env-changed=CLAMAV_INCLUDE_DIR");
    println!("cargo:rustc-check-cfg=cfg(has_libfreshclam)");

    let mut freshclam_found = false;
    let custom = custom_paths();

    if let Some((lib_dir, include_dir)) = &custom {
        if !lib_dir.is_dir() {
            println!(
                "cargo:warning=CLAMAV_LIB_DIR does not exist or is not a directory: {}",
                lib_dir.display()
            );
        } else {
            let include_dirs: Vec<PathBuf> = match include_dir {
                Some(dir) => vec![dir.clone()],
                None => {
                    let mut dirs = Vec::new();
                    if let Some(parent) = lib_dir.parent() {
                        dirs.push(parent.join("include"));
                    }
                    dirs.extend(include_candidates());
                    dirs
                }
            };
            let header_found = has_header(&include_dirs, "libfreshclam.h");
            let library_found = has_library(lib_dir, FRESHCLAM_LIB_NAMES);
            if header_found && library_found {
                println!("cargo:rustc-link-search=native={}", lib_dir.display());
                println!("cargo:rustc-link-lib=freshclam");
                freshclam_found = true;
            }
        }
    }

    if custom.is_none()
        && !freshclam_found
        && let Ok(freshclam) = pkg_config::Config::new()
            .atleast_version("1.0")
            .probe("libfreshclam")
    {
        for path in &freshclam.link_paths {
            println!("cargo:rustc-link-search=native={}", path.display());
        }
        freshclam_found = true;
    }

    if custom.is_none() && !freshclam_found {
        let include_dirs = include_candidates();
        let header_found = has_header(&include_dirs, "libfreshclam.h");
        let search_dirs = lib_search_candidates();
        if header_found
            && let Some(path) = search_dirs
                .iter()
                .find(|path| path.is_dir() && has_library(path, FRESHCLAM_LIB_NAMES))
        {
            println!("cargo:rustc-link-search=native={}", path.display());
            freshclam_found = true;
        }
    }

    if freshclam_found {
        println!("cargo:rustc-link-lib=freshclam");
        println!("cargo:rustc-cfg=has_libfreshclam");
    } else {
        println!(
            "cargo:warning=libfreshclam not found, database updates will use the freshclam binary"
        );
    }
}
