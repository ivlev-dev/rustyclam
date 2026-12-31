use crate::ipc::Stream;
use crate::protocol::{Request, ServerMessage};
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn connect(socket_path: &Path) -> io::Result<Stream> {
    Stream::connect(socket_path)
}

pub fn is_running(socket_path: &Path) -> bool {
    Stream::connect(socket_path).is_ok()
}

pub fn send_request(stream: &mut Stream, request: &Request) -> io::Result<()> {
    let mut payload = serde_json::to_vec(request)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    payload.push(b'\n');
    stream.write_all(&payload)?;
    stream.flush()
}

pub fn read_message(reader: &mut BufReader<Stream>) -> io::Result<Option<ServerMessage>> {
    let mut line = String::new();
    let bytes = reader.read_line(&mut line)?;
    if bytes == 0 {
        return Ok(None);
    }
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let message = serde_json::from_str(trimmed)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(Some(message))
}

pub fn spawn_detached(program: &Path, arg: Option<&str>) -> io::Result<()> {
    let mut command = Command::new(program);
    if let Some(arg) = arg {
        command.arg(arg);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            command.pre_exec(|| {
                let _ = libc::setsid();
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    let mut child = command.spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn ensure_running(
    socket_path: &Path,
    daemon_program: &Path,
    daemon_arg: Option<&str>,
) -> io::Result<()> {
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
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "daemon did not start",
            ));
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

pub fn request_once(socket_path: &Path, request: &Request) -> io::Result<ServerMessage> {
    request_once_timeout(socket_path, request, Duration::from_secs(30))
}

pub fn request_once_timeout(
    socket_path: &Path,
    request: &Request,
    timeout: Duration,
) -> io::Result<ServerMessage> {
    let mut stream = connect(socket_path)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    send_request(&mut stream, request)?;
    let mut reader = BufReader::new(stream);
    loop {
        match read_message(&mut reader)? {
            Some(message @ ServerMessage::Ack)
            | Some(message @ ServerMessage::Error { .. })
            | Some(message @ ServerMessage::Status { .. })
            | Some(message @ ServerMessage::Settings { .. })
            | Some(message @ ServerMessage::QuarantineList { .. })
            | Some(message @ ServerMessage::QuarantineAdded { .. })
            | Some(message @ ServerMessage::QuarantineRestored { .. })
            | Some(message @ ServerMessage::History { .. })
            | Some(message @ ServerMessage::Reports { .. })
            | Some(message @ ServerMessage::Verdict { .. })
            | Some(message @ ServerMessage::UpdateFinished { .. }) => return Ok(message),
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
    use crate::types::ScanConfig;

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
                language: crate::types::Language::Ru,
                scan_threads: 4,
                realtime_threads: 2,
                auto_update: true,
                update_interval_hours: 24,
                notifications: true,
            },
        };
        let payload = serde_json::to_string(&request).unwrap();
        assert!(payload.contains("\"type\":\"set_config\""));
        assert!(payload.contains("\"realtime_protection\":true"));
    }

    #[test]
    fn request_once_returns_update_finished() {
        use crate::ipc::Listener;
        use crate::types::UpdateOutcome;

        let path = std::env::temp_dir().join(format!(
            "rustyclam-proto-update-{}-{}.sock",
            std::process::id(),
            rand::random::<u64>()
        ));
        let listener = Listener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let request: Request = serde_json::from_str(line.trim()).unwrap();
            assert!(matches!(request, Request::Update));
            let finished = ServerMessage::UpdateFinished {
                result: Ok(UpdateOutcome {
                    updated: true,
                    database_version: Some(String::from("1")),
                    signatures: Some(10),
                    message: String::from("updated"),
                }),
            };
            let mut payload = serde_json::to_vec(&finished).unwrap();
            payload.push(b'\n');
            stream.write_all(&payload).unwrap();
            stream.flush().unwrap();
        });

        let message =
            request_once_timeout(&path, &Request::Update, Duration::from_secs(5)).unwrap();
        match message {
            ServerMessage::UpdateFinished {
                result: Ok(outcome),
            } => {
                assert!(outcome.updated);
                assert_eq!(outcome.signatures, Some(10));
            }
            other => panic!("unexpected response: {other:?}"),
        }
        server.join().unwrap();
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("token"));
    }
}
