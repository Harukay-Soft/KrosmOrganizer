//! Window of the "your turn" banner (`crate::turn`), and of the confirmation
//! that KrosmOrganizer is on or off: a layered one, blended
//! by Windows pixel by pixel, on a thread that ends with it. It never takes
//! the focus from the game, and nothing of it is left between two turns.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FLAGS, SND_MEMORY, SND_NODEFAULT};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, IsIconic,
    LoadCursorW, PeekMessageW, RegisterClassW, SetCursor, ShowWindow, SystemParametersInfoW,
    UpdateLayeredWindow, IDC_HAND, MA_NOACTIVATE, MSG, PM_REMOVE, SPI_GETWORKAREA, SW_SHOWNOACTIVATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, ULW_ALPHA, WM_LBUTTONDOWN, WM_MOUSEACTIVATE, WM_SETCURSOR,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::foreground_window;
use crate::confirm;
use crate::platform::WindowId;
use crate::turn::{self, Picture};
use crate::ui::motion;

/// Between the confirmation and the taskbar, in points.
const CONFIRM_MARGIN: f32 = 6.0;

/// Counts the banners: the latest takes the place of the one before.
static LATEST: AtomicU32 = AtomicU32::new(0);
/// When the last fight turn came, those played in silence included.
static LAST_TURN: Mutex<Option<Instant>> = Mutex::new(None);

thread_local! {
    static CLICKED: Cell<bool> = const { Cell::new(false) };
}

/// Shows the banner over `over`, the client in front, until the user clicks
/// it or goes to another window. `sound`: the volume of the chime, in percent.
pub(super) fn announce_turn(over: WindowId, banner: bool, sound: Option<u8>) {
    let mut last = LAST_TURN.lock().unwrap_or_else(|e| e.into_inner());
    let first = turn::chimes(&mut last, Instant::now());
    spawn(Some(over), true, banner, sound.filter(|_| first));
}

/// Shows it on demand, over `over` or else on the main screen.
pub fn try_turn(over: Option<WindowId>, banner: bool, sound: Option<u8>) {
    spawn(over, false, banner, sound);
}

/// Says whether KrosmOrganizer is on, in `label`, for a moment at the bottom of the main screen, in its middle,
/// just above the taskbar.
pub fn confirm(on: bool, label: String) {
    let number = LATEST.fetch_add(1, Ordering::Relaxed) + 1;
    let _ = std::thread::Builder::new()
        .name("krosm-confirm".into())
        .spawn(move || show_confirmation(on, &label, number));
}

fn show_confirmation(on: bool, label: &str, number: u32) {
    let Some((left, top, width, height)) = main_screen() else { return };
    let scale = unsafe { GetDpiForSystem() }.max(96) as f32 / 96.0;
    let Some(picture) = confirm::picture(on, label, scale, super::movemode::words) else { return };
    let place = POINT {
        x: left + (width - picture.width as i32) / 2,
        y: top + height - picture.height as i32 - (CONFIRM_MARGIN * scale) as i32,
    };
    let Some(window) = Banner::new(&picture) else { return };
    // Comes from below, where the other one comes from above.
    window.run(place, -scale, number, || true);
}

fn spawn(over: Option<WindowId>, in_front: bool, banner: bool, sound: Option<u8>) {
    if let Some(volume) = sound {
        play(volume);
    }
    if !banner {
        return;
    }
    let number = LATEST.fetch_add(1, Ordering::Relaxed) + 1;
    // Without this thread the game is still brought forward.
    let _ = std::thread::Builder::new()
        .name("krosm-turn".into())
        .spawn(move || show(over, in_front, number));
}

/// `volume` in percent.
fn play(volume: u8) {
    /// What is being played: Windows reads it until the end.
    static PLAYING: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let Some(sound) = turn::sound(volume) else { return };
    let mut playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: nothing to read: stops the sound before, so that its memory can
    // go.
    let _ = unsafe { PlaySoundW(None, None, SND_FLAGS(0)) };
    *playing = sound;
    let flags = SND_MEMORY | SND_ASYNC | SND_NODEFAULT;
    // SAFETY: a whole WAV file, kept until the next one has stopped it.
    let _ = unsafe { PlaySoundW(PCWSTR(playing.as_ptr().cast()), None, flags) };
}

fn show(over: Option<WindowId>, in_front: bool, number: u32) {
    let Some(area) = over.and_then(client_area).or_else(main_screen) else { return };
    let scale = turn::scale(area.3);
    let Some(picture) = turn::picture(scale) else { return };
    let (x, y) = turn::place(area, picture.width, scale);
    let Some(banner) = Banner::new(&picture) else { return };
    let watched = over.filter(|_| in_front);
    banner.run(POINT { x, y }, scale, number, || {
        // No window at all in front: a switch under way.
        watched.is_none_or(|game| foreground_window().is_none_or(|front| front == game))
    });
}

/// Left, top, width and height of the inside of a client, on screen.
fn client_area(window: WindowId) -> Option<(i32, i32, i32, i32)> {
    let hwnd = window.hwnd();
    let mut inside = RECT::default();
    let mut at = POINT::default();
    unsafe {
        if IsIconic(hwnd).as_bool() {
            return None;
        }
        GetClientRect(hwnd, &mut inside).ok()?;
        ClientToScreen(hwnd, &mut at).as_bool().then_some(())?;
    }
    (inside.right > 0 && inside.bottom > 0).then_some((at.x, at.y, inside.right, inside.bottom))
}

fn main_screen() -> Option<(i32, i32, i32, i32)> {
    let mut work = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut work).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    Some((work.left, work.top, work.right - work.left, work.bottom - work.top))
}

/// A picture as Windows blends it into a layered window.
pub(super) struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    size: SIZE,
}

impl Surface {
    pub(super) fn new(picture: &Picture) -> Option<Self> {
        let size = SIZE { cx: picture.width as i32, cy: picture.height as i32 };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                // Negative: the first line is the top one.
                biHeight: -size.cy,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            // SAFETY: the section holds width x height pixels of 4 bytes, as
            // the picture does.
            std::ptr::copy_nonoverlapping(picture.bgra.as_ptr(), bits.cast(), picture.bgra.len());
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, HGDIOBJ(bitmap.0));
            Some(Self { dc, bitmap, previous, size })
        }
    }

    /// Shows it in `hwnd`, which takes its size, at `at` on screen.
    pub(super) fn blend(&self, hwnd: HWND, at: POINT, opacity: f32) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: (opacity * 255.0).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        unsafe {
            let _ = UpdateLayeredWindow(
                hwnd,
                None,
                Some(&at),
                Some(&self.size),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

/// The window and its picture.
struct Banner {
    hwnd: HWND,
    surface: Surface,
}

impl Banner {
    fn new(picture: &Picture) -> Option<Self> {
        let surface = Surface::new(picture)?;
        let class = w!("KrosmOrganizerTurn");
        let definition =
            WNDCLASSW { lpfnWndProc: Some(window_proc), lpszClassName: class, ..Default::default() };
        unsafe {
            // Fails from the second banner on: the class is already there.
            RegisterClassW(&definition);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
                class,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                surface.size.cx,
                surface.size.cy,
                None,
                None,
                None,
                None,
            )
            .ok()?;
            Some(Self { hwnd, surface })
        }
    }

    /// Until its time is up, a click, another banner, or `wanted` says no.
    /// `scale`: pixels a point of its moves takes, below its place if negative.
    fn run(&self, place: POINT, scale: f32, number: u32, wanted: impl Fn() -> bool) {
        let animated = motion::enabled();
        let start = Instant::now();
        let mut left_at: Option<Instant> = None;
        let mut settled = false;
        CLICKED.set(false);
        loop {
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&msg) };
            }
            if LATEST.load(Ordering::Relaxed) != number {
                return;
            }
            let since = start.elapsed();
            if left_at.is_none() && (CLICKED.get() || since >= turn::leaves_at(animated) || !wanted()) {
                left_at = Some(Instant::now());
            }
            let leaving = left_at.map(|at| at.elapsed());
            let Some((opacity, above)) = turn::pose(since, leaving, animated) else { return };
            let moving = animated && turn::moving(since, leaving.is_some());
            if moving || !settled {
                let at = POINT { x: place.x, y: place.y - (above * scale).round() as i32 };
                self.surface.blend(self.hwnd, at, opacity);
                settled = !moving;
            }
            if moving {
                // One move a frame, in step with the screen.
                std::thread::sleep(Duration::from_millis(3));
                let _ = unsafe { DwmFlush() };
            } else {
                std::thread::sleep(Duration::from_millis(15));
            }
        }
    }
}

impl Drop for Banner {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_LBUTTONDOWN => CLICKED.set(true),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            if let Ok(hand) = unsafe { LoadCursorW(None, IDC_HAND) } {
                unsafe { SetCursor(Some(hand)) };
            }
            return LRESULT(1);
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}
