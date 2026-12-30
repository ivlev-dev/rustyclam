fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(has_libfreshclam)");

    let lib = pkg_config::Config::new()
        .atleast_version("0.100")
        .probe("libclamav")
        .expect("libclamav development files not found (install libclamav-dev / clamav-devel)");

    for path in &lib.link_paths {
        println!("cargo:rustc-link-search=native={}", path.display());
    }
    println!("cargo:rustc-link-lib=clamav");

    let mut freshclam_found = false;
    for path in [
        "/usr/lib",
        "/usr/lib64",
        "/usr/local/lib",
        "/opt/homebrew/lib",
        "/opt/local/lib",
    ] {
        if std::path::Path::new(path).join("libfreshclam.so").exists()
            || std::path::Path::new(path).join("libfreshclam.dylib").exists()
            || std::path::Path::new(path).join("libfreshclam.a").exists()
        {
            println!("cargo:rustc-link-search=native={}", path);
            freshclam_found = true;
        }
    }
    if freshclam_found {
        println!("cargo:rustc-link-lib=freshclam");
        println!("cargo:rustc-cfg=has_libfreshclam");
    } else {
        println!("cargo:warning=libfreshclam not found, database updates will use the freshclam binary");
    }
}
