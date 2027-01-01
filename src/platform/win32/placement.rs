//! Position of the main window across launches, in physical screen pixels.

use std::sync::Mutex;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromRect, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowRect, IsIconic, IsWindowVisible, PostMessageW, SetWindowPos,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_APP,
};

use crate::platform::MainWindow;

/// Height of the strip, from the top edge, that must stay on a screen so
/// the window can still be dragged by its title bar.
const TITLE_STRIP: i32 = 36;

/// Top-left corner of `hwnd`. None while it is minimized or hidden: Windows
/// then reports a parking spot, not where the user left it.
pub fn position(hwnd: MainWindow) -> Option<(i32, i32)> {
    let hwnd = hwnd.hwnd();
    unsafe {
        if IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r).ok()?;
        Some((r.left, r.top))
    }
}

/// Moves `hwnd` to `pos`, pulled inside the work area of the screen showing
/// its title bar. Nothing happens when no screen shows it (screen unplugged
/// since the last launch): the window keeps its default, centred spot.
pub fn restore(hwnd: MainWindow, pos: (i32, i32)) {
    let hwnd = hwnd.hwnd();
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_err() {
            return;
        }
        let width = r.right - r.left;
        let strip = RECT {
            left: pos.0,
            top: pos.1,
            right: pos.0 + width,
            bottom: pos.1 + TITLE_STRIP,
        };
        let monitor = MonitorFromRect(&strip, MONITOR_DEFAULTTONULL);
        if monitor.is_invalid() {
            return;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return;
        }
        let (x, y) = clamp_into(info.rcWork, pos, width);
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Height of the work area of the screen `hwnd` is on, in physical pixels.
pub fn work_height(hwnd: MainWindow) -> Option<i32> {
    let work = work_area(hwnd)?;
    Some(work.bottom - work.top)
}

/// Width of that work area.
pub fn work_width(hwnd: MainWindow) -> Option<i32> {
    let work = work_area(hwnd)?;
    Some(work.right - work.left)
}

/// A size asked for, and where the window goes with it.
struct Asked {
    size: (i32, i32),
    /// Where the user left the window: it moves away to stay on screen when it
    /// grows, and comes back.
    home: Option<(i32, i32)>,
    /// Where it was last put. Elsewhere since, the user has moved it.
    placed: Option<(i32, i32)>,
}

static ASKED: Mutex<Asked> = Mutex::new(Asked { size: (0, 0), home: None, placed: None });

/// Posted to the window for `resize`.
const WM_RESIZE: u32 = WM_APP + 0x4B;
const SUBCLASS_ID: usize = 0x4B52;

/// Lets `resize` work on `hwnd`.
pub(super) fn watch(hwnd: HWND) {
    let _ = unsafe { SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0) };
}

/// Gives the inside of `hwnd` that size, moving it with the same call to keep
/// it on screen. Once the frame being drawn is shown: resized under it, the
/// window would show it shifted.
pub fn resize(hwnd: MainWindow, width: i32, height: i32) {
    ASKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).size = (width, height);
    let _ = unsafe { PostMessageW(Some(hwnd.hwnd()), WM_RESIZE, WPARAM(0), LPARAM(0)) };
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_RESIZE {
        apply(hwnd);
        return LRESULT(0);
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn apply(hwnd: HWND) {
    let window = MainWindow(hwnd.0 as isize);
    let (Some(work), Some(pos)) = (work_area(window), position(window)) else {
        // Hidden or minimized: the size alone.
        return set(hwnd, None);
    };
    let (x, y) = {
        let mut asked = ASKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if asked.placed != Some(pos) {
            asked.home = Some(pos);
        }
        let (x, y) = asked.home.unwrap_or(pos);
        let (width, height) = asked.size;
        let to = (x.min(work.right - width).max(work.left), y.min(work.bottom - height).max(work.top));
        asked.placed = Some(to);
        to
    };
    set(hwnd, Some((x, y)));
}

/// The lock is not held here: these calls send messages to the window.
fn set(hwnd: HWND, pos: Option<(i32, i32)>) {
    let (width, height) = ASKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).size;
    let (mut outer, mut inner) = (RECT::default(), RECT::default());
    unsafe {
        // What the frame takes, if any.
        if GetWindowRect(hwnd, &mut outer).is_err() || GetClientRect(hwnd, &mut inner).is_err() {
            return;
        }
        let more = |outer: i32, inner: i32| if inner > 0 { outer - inner } else { 0 };
        let width = width + more(outer.right - outer.left, inner.right);
        let height = height + more(outer.bottom - outer.top, inner.bottom);
        let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
        if pos.is_none() {
            flags |= SWP_NOMOVE;
        }
        let (x, y) = pos.unwrap_or_default();
        let _ = SetWindowPos(hwnd, None, x, y, width, height, flags);
    }
}

fn work_area(hwnd: MainWindow) -> Option<RECT> {
    let monitor = unsafe { MonitorFromWindow(hwnd.hwnd(), MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then_some(info.rcWork)
}

/// Keeps the full width and the title strip of a `width`-wide window at
/// `pos` inside `work`.
fn clamp_into(work: RECT, pos: (i32, i32), width: i32) -> (i32, i32) {
    let x = pos.0.clamp(work.left, (work.right - width).max(work.left));
    let y = pos.1.clamp(work.top, (work.bottom - TITLE_STRIP).max(work.top));
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT { left: -1920, top: 0, right: 0, bottom: 1040 };

    #[test]
    fn position_inside_the_work_area_is_kept() {
        assert_eq!(clamp_into(WORK, (-1500, 300), 340), (-1500, 300));
    }

    #[test]
    fn window_straddling_an_edge_is_pulled_back() {
        // Half past the right edge, title bar under the taskbar.
        assert_eq!(clamp_into(WORK, (-170, 1030), 340), (-340, 1004));
        // Above the top edge: the title bar would be unreachable.
        assert_eq!(clamp_into(WORK, (-1500, -20), 340), (-1500, 0));
    }

    #[test]
    fn work_area_narrower_than_the_window_pins_it_left() {
        let narrow = RECT { left: 0, top: 0, right: 200, bottom: 1040 };
        assert_eq!(clamp_into(narrow, (50, 10), 340), (0, 10));
    }
}
