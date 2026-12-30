use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub static SHUTDOWN: AtomicBool = AtomicBool::new(false);

pub unsafe extern "C" fn handle_signal(_signal: libc::c_int) {
    SHUTDOWN.store(true, Ordering::SeqCst);
}

pub fn install() {
    let handler = handle_signal as *const () as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGINT, handler);
        libc::signal(libc::SIGHUP, handler);
    }
}

pub fn stop_flag() -> &'static AtomicBool {
    &SHUTDOWN
}

pub fn is_stopping() -> bool {
    SHUTDOWN.load(Ordering::SeqCst)
}

pub fn sleep_interruptible(duration: Duration) -> bool {
    let deadline = std::time::Instant::now() + duration;
    loop {
        if is_stopping() {
            return false;
        }
        let now = std::time::Instant::now();
        if now >= deadline {
            return true;
        }
        let remaining = deadline.saturating_duration_since(now);
        std::thread::sleep(remaining.min(Duration::from_millis(250)));
    }
}
