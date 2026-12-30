fn main() {
    println!("cargo:rerun-if-changed=src/wayland_log_shim.c");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        let objects = cc::Build::new()
            .file("src/wayland_log_shim.c")
            .compile_intermediates();
        for object in objects {
            println!("cargo:rustc-link-arg={}", object.display());
        }
    }
}
