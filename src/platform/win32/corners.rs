//! Round corners cut by Windows 11 itself, smooth on every computer: a corner
//! the interface leaves transparent is black on some.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};

static ROUNDS: AtomicBool = AtomicBool::new(false);

/// Whether Windows rounds the windows given to `round_corners`. Not on 10.
pub fn rounds_corners() -> bool {
    ROUNDS.load(Ordering::Relaxed)
}

/// Rounds a window, without the thin border Windows 11 adds to each.
pub(super) fn round_corners(hwnd: HWND) {
    let corner = DWMWCP_ROUND;
    let none = DWMWA_COLOR_NONE;
    // SAFETY: each pointer is to a live value of the size given.
    let rounded = unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const none).cast(),
            size_of_val(&none) as u32,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast(),
            size_of_val(&corner) as u32,
        )
    };
    ROUNDS.store(rounded.is_ok(), Ordering::Relaxed);
}
