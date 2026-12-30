//! Makes the game's windows fill the screen: window management only, nothing
//! is sent to the game.

use windows::Win32::UI::WindowsAndMessaging::{IsZoomed, ShowWindow, SW_MAXIMIZE};

use super::{focus_window, foreground_window};
use crate::platform::WindowId;

pub const HAS_MAXIMIZE: bool = true;

/// Maximizes those of `windows` that aren't yet, then gives the keyboard back
/// to the window that had it. On a thread: a busy game must not hang ours.
pub fn maximize_windows(windows: Vec<WindowId>) {
    std::thread::spawn(move || {
        // Twice: a client still loading may set its own size over the first.
        for wait in [0, 2] {
            std::thread::sleep(std::time::Duration::from_secs(wait));
            let back = foreground_window();
            for window in &windows {
                let hwnd = window.hwnd();
                unsafe {
                    if !IsZoomed(hwnd).as_bool() {
                        let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                    }
                }
            }
            if let Some(back) = back
                && foreground_window() != Some(back)
            {
                focus_window(back);
            }
        }
    });
}
