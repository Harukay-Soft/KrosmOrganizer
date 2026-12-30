//! Short names in the taskbar: each game window is titled with its character
//! name alone. The full title, which detection reads (and the Unity class
//! with it), is kept on the window itself as a property, so that it survives
//! a restart of KrosmOrganizer, even after a crash. Nothing is written to
//! disk.

use std::sync::Mutex;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::{GlobalAddAtomW, GlobalDeleteAtom, GlobalGetAtomNameW};
use windows::Win32::UI::WindowsAndMessaging::{
    GetPropW, GetWindowTextW, RemovePropW, SendMessageTimeoutW, SetPropW, SMTO_ABORTIFHUNG,
    WM_SETTEXT,
};

use crate::dofus::is_short_form;
use crate::platform::WindowId;

/// Whether titles are to be shortened. Held while a title is being changed,
/// so that the restore on exit can't be undone by a scan running beside it.
static SHORTEN: Mutex<bool> = Mutex::new(false);

const PROPERTY: PCWSTR = w!("KrosmOrganizer.FullTitle");

/// A global atom holds at most this many UTF-16 units.
const ATOM_MAX: usize = 255;

/// Takes effect at the next scan.
pub fn set_short_titles(on: bool) {
    *SHORTEN.lock().unwrap_or_else(|e| e.into_inner()) = on;
}

/// Gives the windows their full titles back at once, before the app exits.
pub fn restore_titles(windows: impl IntoIterator<Item = WindowId>) {
    let mut on = SHORTEN.lock().unwrap_or_else(|e| e.into_inner());
    *on = false;
    for window in windows {
        restore(window.hwnd());
    }
}

/// The title the client gave `hwnd`, which reads `shown` now.
pub(super) fn full_title(hwnd: HWND, shown: String) -> String {
    match stored(hwnd) {
        Some(full) if is_short_form(&shown, &full) => full,
        _ => shown,
    }
}

/// Shortens or restores the title of the window of the character `name`.
pub(super) fn apply(window: WindowId, name: &str) {
    let on = SHORTEN.lock().unwrap_or_else(|e| e.into_inner());
    let hwnd = window.hwnd();
    if !*on {
        restore(hwnd);
        return;
    }
    let shown = read(hwnd);
    // Already short, or a custom title regex whose name doesn't start the
    // title: detection couldn't tell the short form apart, leave it.
    if is_short_form(name, &shown) && keep(hwnd, &shown) {
        set_title(hwnd, name);
    }
}

fn restore(hwnd: HWND) {
    let Some(full) = stored(hwnd) else { return };
    // A title the client changed since is its own, and stays.
    if !is_short_form(&read(hwnd), &full) || set_title(hwnd, &full) {
        forget(hwnd);
    }
}

fn read(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..len])
}

/// False when the window didn't take it (hung, or run as administrator).
fn set_title(hwnd: HWND, title: &str) -> bool {
    let wide: Vec<u16> = title.encode_utf16().chain([0]).collect();
    let mut result = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_SETTEXT,
            WPARAM(0),
            LPARAM(wide.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            500,
            Some(&mut result),
        )
    };
    sent.0 != 0 && result != 0
}

fn stored(hwnd: HWND) -> Option<String> {
    let atom = unsafe { GetPropW(hwnd, PROPERTY) }.0 as usize as u16;
    if atom == 0 {
        return None;
    }
    let mut buf = [0u16; ATOM_MAX + 1];
    let len = unsafe { GlobalGetAtomNameW(atom, &mut buf) } as usize;
    (len > 0).then(|| String::from_utf16_lossy(&buf[..len]))
}

/// Keeps `full` on the window. Nothing is shortened unless this succeeds:
/// the window would no longer be recognised.
fn keep(hwnd: HWND, full: &str) -> bool {
    if stored(hwnd).as_deref() == Some(full) {
        return true;
    }
    forget(hwnd);
    let wide: Vec<u16> = full.encode_utf16().chain([0]).collect();
    if wide.len() > ATOM_MAX + 1 {
        return false;
    }
    let atom = unsafe { GlobalAddAtomW(PCWSTR(wide.as_ptr())) };
    if atom == 0 {
        return false;
    }
    if unsafe { SetPropW(hwnd, PROPERTY, Some(HANDLE(atom as usize as *mut _))) }.is_err() {
        unsafe { GlobalDeleteAtom(atom) };
        return false;
    }
    stored(hwnd).as_deref() == Some(full)
}

fn forget(hwnd: HWND) {
    if let Ok(handle) = unsafe { RemovePropW(hwnd, PROPERTY) } {
        let atom = handle.0 as usize as u16;
        if atom != 0 {
            unsafe { GlobalDeleteAtom(atom) };
        }
    }
}
