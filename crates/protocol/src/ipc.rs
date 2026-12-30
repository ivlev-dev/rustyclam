use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::path::Path;
use std::time::Duration;

#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};

#[cfg(windows)]
use std::net::{TcpListener, TcpStream};

#[cfg(unix)]
pub struct Listener {
    inner: UnixListener,
}

#[cfg(unix)]
pub struct Stream {
    inner: UnixStream,
}

#[cfg(unix)]
impl Listener {
    pub fn bind(path: &Path) -> io::Result<Self> {
        Ok(Self {
            inner: UnixListener::bind(path)?,
        })
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.inner.set_nonblocking(nonblocking)
    }

    pub fn accept(&self) -> io::Result<Stream> {
        let (inner, _) = self.inner.accept()?;
        Ok(Stream { inner })
    }
}

#[cfg(unix)]
impl Stream {
    pub fn connect(path: &Path) -> io::Result<Self> {
        Ok(Self {
            inner: UnixStream::connect(path)?,
        })
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            inner: self.inner.try_clone()?,
        })
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.inner.set_read_timeout(timeout)
    }

    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.inner.set_write_timeout(timeout)
    }

    pub fn peer_authorized(&self) -> bool {
        let uid = peer_uid(&self.inner);
        uid == Some(unsafe { libc::geteuid() })
    }

    pub fn peer_closed(&self) -> bool {
        use std::os::unix::io::AsRawFd;
        let mut descriptor = libc::pollfd {
            fd: self.inner.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let result = unsafe { libc::poll(&mut descriptor, 1, 0) };
        if result <= 0 {
            return false;
        }
        if descriptor.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
            return true;
        }
        if descriptor.revents & libc::POLLIN != 0 {
            let mut byte = 0u8;
            let received = unsafe {
                libc::recv(
                    self.inner.as_raw_fd(),
                    (&mut byte as *mut u8).cast(),
                    1,
                    libc::MSG_PEEK | libc::MSG_DONTWAIT,
                )
            };
            if received == 0 {
                return true;
            }
            if received < 0 {
                let error = io::Error::last_os_error();
                return !matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                );
            }
            return false;
        }
        false
    }

    pub fn shutdown(&self, how: Shutdown) -> io::Result<()> {
        self.inner.shutdown(how)
    }
}

#[cfg(unix)]
#[cfg(target_os = "linux")]
fn peer_uid(stream: &UnixStream) -> Option<libc::uid_t> {
    use std::os::unix::io::AsRawFd;
    let mut credentials: libc::ucred = unsafe { std::mem::zeroed() };
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut credentials as *mut libc::ucred).cast(),
            &mut length,
        )
    };
    if result == 0 {
        Some(credentials.uid)
    } else {
        None
    }
}

#[cfg(unix)]
#[cfg(not(target_os = "linux"))]
fn peer_uid(stream: &UnixStream) -> Option<libc::uid_t> {
    use std::os::unix::io::AsRawFd;
    let mut uid: libc::uid_t = 0;
    let mut gid: libc::gid_t = 0;
    let result = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    if result == 0 { Some(uid) } else { None }
}

#[cfg(windows)]
pub struct Listener {
    inner: TcpListener,
    token: String,
}

#[cfg(windows)]
pub struct Stream {
    inner: TcpStream,
}

#[cfg(windows)]
fn token_path(path: &Path) -> std::path::PathBuf {
    path.with_extension("token")
}

#[cfg(windows)]
fn remove_existing(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(windows)]
fn random_token() -> String {
    use rand::RngCore;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let mut token = String::with_capacity(64);
    for byte in bytes {
        token.push(HEX[(byte >> 4) as usize] as char);
        token.push(HEX[(byte & 0x0f) as usize] as char);
    }
    token
}

#[cfg(windows)]
fn read_token_line(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut token = Vec::with_capacity(64);
    let mut byte = [0u8; 1];
    loop {
        let count = stream.read(&mut byte)?;
        if count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "ipc handshake closed",
            ));
        }
        if byte[0] == b'\n' {
            break;
        }
        if token.len() >= 256 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "ipc token too long",
            ));
        }
        token.push(byte[0]);
    }
    Ok(token)
}

#[cfg(windows)]
impl Listener {
    pub fn bind(path: &Path) -> io::Result<Self> {
        let token_file = token_path(path);
        remove_existing(path)?;
        remove_existing(&token_file)?;
        let inner = TcpListener::bind("127.0.0.1:0")?;
        let port = inner.local_addr()?.port();
        let token = random_token();
        std::fs::write(&token_file, token.as_bytes())?;
        if let Err(error) = std::fs::write(path, port.to_string()) {
            let _ = std::fs::remove_file(&token_file);
            return Err(error);
        }
        Ok(Self { inner, token })
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        self.inner.set_nonblocking(nonblocking)
    }

    pub fn accept(&self) -> io::Result<Stream> {
        let (mut inner, _) = self.inner.accept()?;
        let received = read_token_line(&mut inner)?;
        if received.as_slice() != self.token.as_bytes() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "invalid ipc token",
            ));
        }
        Ok(Stream { inner })
    }
}

#[cfg(windows)]
impl Stream {
    pub fn connect(path: &Path) -> io::Result<Self> {
        let port_text = std::fs::read_to_string(path)?;
        let port = port_text
            .trim()
            .parse::<u16>()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let token = std::fs::read_to_string(token_path(path))?;
        let mut inner = TcpStream::connect(("127.0.0.1", port))?;
        inner.write_all(token.trim().as_bytes())?;
        inner.write_all(b"\n")?;
        inner.flush()?;
        Ok(Self { inner })
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            inner: self.inner.try_clone()?,
        })
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.inner.set_read_timeout(timeout)
    }

    pub fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.inner.set_write_timeout(timeout)
    }

    pub fn peer_authorized(&self) -> bool {
        true
    }

    pub fn peer_closed(&self) -> bool {
        let Ok(clone) = self.inner.try_clone() else {
            return true;
        };
        if clone.set_nonblocking(true).is_err() {
            return true;
        }
        let mut byte = [0u8; 1];
        match clone.peek(&mut byte) {
            Ok(0) => true,
            Ok(_) => false,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
            Err(_) => true,
        }
    }

    pub fn shutdown(&self, how: Shutdown) -> io::Result<()> {
        self.inner.shutdown(how)
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
