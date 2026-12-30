pub mod autostart;
pub mod client;
pub mod protocol;
pub mod server;
pub mod tray;

pub use protocol::*;

pub fn run_daemon() -> std::io::Result<()> {
    server::run_daemon()
}
