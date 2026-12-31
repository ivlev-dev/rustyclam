#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    if let Err(error) = rustyclam_daemon::run_daemon() {
        eprintln!("rustyclamd: {error}");
        std::process::exit(1);
    }
}
