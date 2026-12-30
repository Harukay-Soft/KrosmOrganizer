//! "Start with Windows": one value under the user's own `Run` key, written
//! when they tick the option and removed when they untick it.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("KrosmOrganizer");

pub fn autostart() -> bool {
    // SAFETY: only asks whether the value exists.
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None)
            == ERROR_SUCCESS
    }
}

/// Starts this program, where it is now, with `--background`. Returns whether
/// the registry now says what was asked.
pub fn set_autostart(on: bool) -> bool {
    if !on {
        // SAFETY: constant strings.
        let done = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) };
        return done == ERROR_SUCCESS || done == ERROR_FILE_NOT_FOUND;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let command: Vec<u16> = format!("\"{}\" {}", exe.display(), crate::BACKGROUND_ARG)
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: the size given is that of `command`, its final zero included.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            REG_SZ.0,
            Some(command.as_ptr().cast()),
            size_of_val(command.as_slice()) as u32,
        ) == ERROR_SUCCESS
    }
}
