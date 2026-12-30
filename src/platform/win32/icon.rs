//! The icon of the executable behind a window: how the list shows each
//! game's own logo without shipping it.

use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    HBITMAP,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetIconInfo, GetWindowThreadProcessId, PrivateExtractIconsW, HICON, ICONINFO,
};

use crate::platform::WindowId;

const SIZE: i32 = 64;

/// The full path of the executable behind `window`.
pub fn window_exe_path(window: WindowId) -> Option<String> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(window.hwnd(), Some(&mut pid)) };
    let path = exe_path(pid)?;
    let end = path.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&path[..end]))
}

/// `(side, rgba)` of the icon of the executable at `path`.
pub fn exe_icon(path: &str) -> Option<(usize, Vec<u8>)> {
    let wide: Vec<u16> = path.encode_utf16().collect();
    // Zero-terminated in the fixed buffer `PrivateExtractIconsW` takes.
    let mut path = [0u16; 260];
    path.get_mut(..wide.len()).filter(|_| wide.len() < 260)?.copy_from_slice(&wide);
    let mut icons = [HICON::default()];
    let found =
        unsafe { PrivateExtractIconsW(&path, 0, SIZE, SIZE, Some(&mut icons), None, 0) };
    if found != 1 || icons[0].is_invalid() {
        return None;
    }
    let pixels = rgba(icons[0]);
    let _ = unsafe { DestroyIcon(icons[0]) };
    Some((SIZE as usize, pixels?))
}

/// Full path, in the fixed buffer `PrivateExtractIconsW` takes.
fn exe_path(pid: u32) -> Option<[u16; 260]> {
    let mut buf = [0u16; 260];
    let mut size = buf.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let result =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size);
        let _ = CloseHandle(process);
        result.ok()?;
    }
    Some(buf)
}

fn rgba(icon: HICON) -> Option<Vec<u8>> {
    let mut info = ICONINFO::default();
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let color = bitmap_bits(info.hbmColor);
    let mask = bitmap_bits(info.hbmMask);
    unsafe {
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
    }
    let mut pixels = color?;
    // Icons without an alpha channel say what is transparent in their mask.
    let quads = pixels.as_chunks_mut::<4>().0;
    if quads.iter().all(|p| p[3] == 0) {
        let mask = mask?;
        for (p, m) in quads.iter_mut().zip(mask.as_chunks::<4>().0) {
            p[3] = if m[0] == 0 { 255 } else { 0 };
        }
    }
    for p in quads {
        p.swap(0, 2);
    }
    Some(pixels)
}

/// The bitmap as top-down 32-bit BGRA.
fn bitmap_bits(bitmap: HBITMAP) -> Option<Vec<u8>> {
    if bitmap.is_invalid() {
        return None;
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = vec![0u8; (SIZE * SIZE * 4) as usize];
    let lines = unsafe {
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            SIZE as u32,
            Some(bits.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        lines
    };
    (lines == SIZE).then_some(bits)
}
