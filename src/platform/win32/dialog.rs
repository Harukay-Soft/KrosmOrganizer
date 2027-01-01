//! The system's "Open" and "Save as" windows, for the settings file and the
//! turn's sound.

use std::path::PathBuf;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

/// `None` when the user cancels. Blocks until the window is closed.
/// `kind`: what the files are called, and their extension.
pub(super) fn pick_file(owner: HWND, save: bool, name: &str, kind: (&str, &str)) -> Option<PathBuf> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (what, ending) = kind;
    let filter = wide(&format!("{what} (*.{ending})\0*.{ending}\0"));
    let extension = wide(ending);
    let mut file = [0u16; 1024];
    for (slot, unit) in file.iter_mut().zip(name.encode_utf16().take(1000)) {
        *slot = unit;
    }
    let mut ask = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrDefExt: PCWSTR(extension.as_ptr()),
        Flags: OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST },
        ..Default::default()
    };
    // SAFETY: every pointer in `ask` outlives the call.
    let picked = unsafe {
        if save {
            GetSaveFileNameW(&mut ask)
        } else {
            GetOpenFileNameW(&mut ask)
        }
    };
    if !picked.as_bool() {
        return None;
    }
    let end = file.iter().position(|&c| c == 0)?;
    Some(PathBuf::from(String::from_utf16_lossy(&file[..end])))
}
