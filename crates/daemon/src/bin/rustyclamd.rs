fn main() {
    if let Err(error) = rustyclam_daemon::run_daemon() {
        eprintln!("rustyclamd: {error}");
        std::process::exit(1);
    }
}
