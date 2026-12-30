fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        cc::Build::new()
            .file("src/wayland_log_shim.c")
            .compile("rustyclam_wayland_log_shim");
    }
}
