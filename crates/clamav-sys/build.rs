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

const CLAMAV_LIB_NAMES: &[&str] = &[
    "libclamav.so",
    "libclamav.dylib",
    "libclamav.a",
    "libclamav.dll.a",
    "clamav.lib",
    "libclamav.lib",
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

fn emit_extra_link_search(known: &[PathBuf]) {
    for dir in lib_search_candidates() {
        if dir.is_dir() && !known.contains(&dir) {
            println!("cargo:rustc-link-search=native={}", dir.display());
        }
    }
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

    if let Some((lib_dir, include_dir)) = custom_paths() {
        if !lib_dir.is_dir() {
            panic!(
                "CLAMAV_LIB_DIR does not exist or is not a directory: {}",
                lib_dir.display()
            );
        }
        let include_dirs: Vec<PathBuf> = match include_dir {
            Some(dir) => vec![dir],
            None => {
                let mut dirs = Vec::new();
                if let Some(parent) = lib_dir.parent() {
                    dirs.push(parent.join("include"));
                }
                dirs.extend(include_candidates());
                dirs
            }
        };
        if !has_header(&include_dirs, "clamav.h") {
            panic!("clamav.h not found (set CLAMAV_INCLUDE_DIR to the ClamAV include directory)");
        }
        if !has_library(&lib_dir, CLAMAV_LIB_NAMES) {
            panic!(
                "libclamav not found in CLAMAV_LIB_DIR: {}",
                lib_dir.display()
            );
        }
        println!("cargo:rustc-link-search=native={}", lib_dir.display());
        println!("cargo:rustc-link-lib=clamav");
        for (name, files) in [
            (
                "clammspack",
                &[
                    "libclammspack.so",
                    "libclammspack.dylib",
                    "libclammspack.a",
                    "libclammspack.dll.a",
                    "clammspack.lib",
                ][..],
            ),
            (
                "clamunrar",
                &[
                    "libclamunrar.so",
                    "libclamunrar.dylib",
                    "libclamunrar.a",
                    "libclamunrar.dll.a",
                    "clamunrar.lib",
                ][..],
            ),
        ] {
            if has_library(&lib_dir, files) {
                println!("cargo:rustc-link-lib={name}");
            }
        }
        let freshclam_found = has_library(&lib_dir, FRESHCLAM_LIB_NAMES)
            && has_header(&include_dirs, "libfreshclam.h");
        if freshclam_found {
            println!("cargo:rustc-link-lib=freshclam");
            println!("cargo:rustc-cfg=has_libfreshclam");
        } else {
            println!(
                "cargo:warning=libfreshclam not found, database updates will use the freshclam binary"
            );
        }
        return;
    }

    let libclamav_probe = pkg_config::Config::new()
        .atleast_version("1.0")
        .probe("libclamav")
        .ok();

    let libclamav_link_paths = match &libclamav_probe {
        Some(libclamav) => {
            emit_extra_link_search(&libclamav.link_paths);
            libclamav.link_paths.clone()
        }
        None => {
            let include_dirs = include_candidates();
            let link_dirs = lib_search_candidates();
            let header_found = has_header(&include_dirs, "clamav.h");
            let library_dir = link_dirs
                .iter()
                .find(|dir| dir.is_dir() && has_library(dir, CLAMAV_LIB_NAMES));
            match (header_found, library_dir) {
                (true, Some(dir)) => {
                    println!("cargo:rustc-link-search=native={}", dir.display());
                    println!("cargo:rustc-link-lib=clamav");
                    vec![dir.clone()]
                }
                (false, _) => panic!(
                    "libclamav development files not found (install libclamav-dev / clamav-devel, set PKG_CONFIG_PATH, or set CLAMAV_LIB_DIR and CLAMAV_INCLUDE_DIR)"
                ),
                (true, None) => panic!(
                    "libclamav library not found (install libclamav, set PKG_CONFIG_PATH, or set CLAMAV_LIB_DIR)"
                ),
            }
        }
    };

    let mut freshclam_search: Vec<PathBuf> = Vec::new();
    let mut freshclam_found = false;

    if let Ok(freshclam) = pkg_config::Config::new()
        .atleast_version("1.0")
        .probe("libfreshclam")
    {
        for path in &freshclam.link_paths {
            println!("cargo:rustc-link-search=native={}", path.display());
        }
        freshclam_found = true;
    }

    if !freshclam_found {
        let include_dirs = include_candidates();
        let header_found = has_header(&include_dirs, "libfreshclam.h");
        freshclam_search.extend(libclamav_link_paths.iter().cloned());
        for path in lib_search_candidates() {
            if !freshclam_search.contains(&path) {
                freshclam_search.push(path);
            }
        }
        if header_found
            && let Some(path) = freshclam_search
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
