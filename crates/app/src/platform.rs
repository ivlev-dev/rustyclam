use gpui::{App, Window};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub fn should_close(allow_close: &Arc<AtomicBool>) -> bool {
    !cfg!(any(target_os = "windows", target_os = "macos")) || allow_close.load(Ordering::SeqCst)
}

pub fn hide_window(window: &Window, cx: &App) {
    #[cfg(target_os = "windows")]
    {
        let _ = cx;
        if let Some(hwnd) = window_hwnd(window) {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
                    hwnd,
                    windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE,
                );
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        cx.hide();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = (window, cx);
    }
}

pub fn show_window(window: &Window, cx: &App) {
    #[cfg(target_os = "windows")]
    {
        let _ = cx;
        if let Some(hwnd) = window_hwnd(window) {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
                    hwnd,
                    windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW,
                );
                windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
                    hwnd,
                    windows_sys::Win32::UI::WindowsAndMessaging::SW_RESTORE,
                );
                windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        cx.activate(true);
        window.activate_window();
    }
    #[cfg(target_os = "linux")]
    {
        window.activate_window();
        cx.activate(true);
    }
}

#[cfg(target_os = "windows")]
fn window_hwnd(window: &Window) -> Option<windows_sys::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = <Window as HasWindowHandle>::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => {
            Some(win32.hwnd.get() as windows_sys::Win32::Foundation::HWND)
        }
        _ => None,
    }
}
