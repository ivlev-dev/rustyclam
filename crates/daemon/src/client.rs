use crate::protocol::{Request, ServerMessage};
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn connect(socket_path: &Path) -> io::Result<UnixStream> {
    UnixStream::connect(socket_path)
}

pub fn is_running(socket_path: &Path) -> bool {
    UnixStream::connect(socket_path).is_ok()
}

pub fn send_request(stream: &mut UnixStream, request: &Request) -> io::Result<()> {
    let mut payload = serde_json::to_vec(request).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    payload.push(b'\n');
    stream.write_all(&payload)?;
    stream.flush()
}

pub fn read_message(reader: &mut BufReader<UnixStream>) -> io::Result<Option<ServerMessage>> {
    let mut line = String::new();
    let bytes = reader.read_line(&mut line)?;
    if bytes == 0 {
        return Ok(None);
    }
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let message = serde_json::from_str(trimmed).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(Some(message))
}

pub fn spawn_detached(program: &Path, arg: Option<&str>) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    let mut command = Command::new(program);
    if let Some(arg) = arg {
        command.arg(arg);
    }
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    command.spawn().map(|_| ())
}

pub fn ensure_running(socket_path: &Path, daemon_program: &Path, daemon_arg: Option<&str>) -> io::Result<()> {
    if is_running(socket_path) {
        return Ok(());
    }
    spawn_detached(daemon_program, daemon_arg)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if is_running(socket_path) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "daemon did not start"));
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

pub fn request_once(socket_path: &Path, request: &Request) -> io::Result<ServerMessage> {
    let mut stream = connect(socket_path)?;
    send_request(&mut stream, request)?;
    let mut reader = BufReader::new(stream);
    loop {
        match read_message(&mut reader)? {
            Some(ServerMessage::Ack) => return Ok(ServerMessage::Ack),
            Some(ServerMessage::Error { ref message }) => {
                return Ok(ServerMessage::Error {
                    message: message.clone(),
                });
            }
            Some(ServerMessage::Engine { status } ) => return Ok(ServerMessage::Engine { status }),
            Some(_) => continue,
            None => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "daemon closed the connection",
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::DaemonConfig;
    use rustyclam_core::ScanConfig;

    #[test]
    fn connect_to_missing_socket_fails() {
        let path = std::env::temp_dir().join("rustyclam-no-socket-xyz.sock");
        assert!(!is_running(&path));
        assert!(connect(&path).is_err());
    }

    #[test]
    fn request_serialization_ends_with_newline() {
        let request = Request::SetConfig {
            config: DaemonConfig {
                database_path: std::path::PathBuf::from("/var/lib/clamav"),
                scan: ScanConfig::default(),
                realtime_protection: true,
                language: rustyclam_core::Language::Ru,
                scan_threads: 4,
                realtime_threads: 2,
            },
        };
        let payload = serde_json::to_string(&request).unwrap();
        assert!(payload.contains("\"type\":\"set_config\""));
        assert!(payload.contains("\"realtime_protection\":true"));
    }
}
