//! Puts a text on the Windows clipboard. Nothing is ever read from it.

use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

const CF_UNICODETEXT: u32 = 13;

/// `false` when another program holds the clipboard.
pub(super) fn set_text(owner: HWND, text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the block is as large as what is copied into it, and belongs to
    // the clipboard once `SetClipboardData` took it.
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return false;
        }
        let done = EmptyClipboard().is_ok()
            && GlobalAlloc(GMEM_MOVEABLE, size_of_val(wide.as_slice())).is_ok_and(|block| {
                let target = GlobalLock(block);
                if target.is_null() {
                    let _ = GlobalFree(Some(block));
                    return false;
                }
                std::ptr::copy_nonoverlapping(wide.as_ptr(), target.cast::<u16>(), wide.len());
                let _ = GlobalUnlock(block);
                let taken = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(block.0))).is_ok();
                if !taken {
                    let _ = GlobalFree(Some(block));
                }
                taken
            });
        let _ = CloseClipboard();
        done
    }
}
