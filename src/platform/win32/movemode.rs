//! Move and quest modes (`crate::movemode`): where the user's clicks land, the delayed
//! switch, and the indicator, in the bottom right corner of the screen until
//! the user drags it elsewhere (its own bottom right corner resizes it). All
//! on one thread of its own, which the mouse hook only posts to.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AddFontMemResourceEx, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
    GdiFlush, GetMonitorInfoW, GetTextExtentPoint32W, MonitorFromRect, ScreenToClient, SelectObject,
    SetBkMode, SetTextColor, TextOutW, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, FW_NORMAL, HGDIOBJ, MONITORINFO,
    MONITOR_DEFAULTTONULL, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowRect, LoadCursorW, SetCursor, IDC_SIZEALL, IDC_SIZENWSE, MA_NOACTIVATE,
    WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_SETCURSOR,
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetAncestor, GetClientRect, GetMessageW,
    KillTimer, PostMessageW, RegisterClassW, SetTimer, SetWindowPos,
    ShowWindow, SystemParametersInfoW, WindowFromPoint, GA_ROOT, HWND_TOPMOST, MSG,
    SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOSIZE, SW_HIDE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WM_APP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use super::turn::Surface;
use crate::banner::{Mask, LINE_HEIGHT, WIDTH};
use crate::movemode::{Line, Mode, Placement};
use crate::platform::WindowId;

const WM_CLICKED: u32 = WM_APP + 1;
const WM_INDICATOR: u32 = WM_APP + 2;
const WM_REPLACE: u32 = WM_APP + 3;
const SWITCH_TIMER: usize = 1;
const HIDE_TIMER: usize = 2;
const FADE_TIMER: usize = 3;
/// How long a red "off" line stays.
const OFF_MS: u32 = 3000;

/// The indicator window, which the thread's messages are posted to. 0 until
/// it exists.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// What the indicator is to show next.
static NEXT: Mutex<Vec<Line>> = Mutex::new(Vec::new());

thread_local! {
    static TARGET: Cell<Option<(Mode, WindowId)>> = const { Cell::new(None) };
    /// The lines on screen.
    static SHOWN: RefCell<Vec<Line>> = const { RefCell::new(Vec::new()) };
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
    /// What the window shows, kept for its fades.
    static SURFACE: RefCell<Option<Surface>> = const { RefCell::new(None) };
    static OPACITY: Cell<f32> = const { Cell::new(0.0) };
    /// When the fade under way began, and from and to which opacity.
    static FADE: Cell<Option<(Instant, f32, f32)>> = const { Cell::new(None) };
}

/// The user's hold on the indicator: where the pointer and the window were
/// when the button went down.
#[derive(Clone, Copy)]
struct Drag {
    cursor: POINT,
    window: RECT,
    resize: bool,
    scale: u32,
}

pub fn spawn_move_mode() {
    std::thread::Builder::new()
        .name("krosm-move".into())
        .spawn(run)
        .expect("move mode thread");
}

pub fn move_indicator(lines: Vec<Line>) {
    *NEXT.lock().unwrap_or_else(|e| e.into_inner()) = lines;
    post(WM_INDICATOR, WPARAM(0), LPARAM(0));
}

/// Takes the placement again, after the settings changed it.
pub fn refresh_indicator() {
    post(WM_REPLACE, WPARAM(0), LPARAM(0));
}

/// A left click of the user at `point`, from the mouse hook: only posted,
/// the hook must return at once.
pub(super) fn clicked(point: POINT) {
    post(WM_CLICKED, WPARAM(point.x as isize as usize), LPARAM(point.y as isize));
}

fn post(message: u32, wparam: WPARAM, lparam: LPARAM) {
    let hwnd = WINDOW.load(Ordering::Acquire);
    if hwnd != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), message, wparam, lparam) };
    }
}

fn run() {
    let class = w!("KrosmOrganizerMove");
    let definition = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        lpszClassName: class,
        ..Default::default()
    };
    unsafe { RegisterClassW(&definition) };
    // Never active: dragging it takes nothing from the game in front.
    let created = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class,
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
    };
    let Ok(hwnd) = created else { return };
    // The interface's own lettering, for this process only. Without it, GDI
    // falls back on a font of the system.
    let (font, mut count) = (crate::assets::UI_FONT_TTF, 0u32);
    // SAFETY: a whole font in static memory, and a count to write to.
    unsafe { AddFontMemResourceEx(font.as_ptr().cast(), font.len() as u32, None, &raw mut count) };
    WINDOW.store(hwnd.0 as isize, Ordering::Release);
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        unsafe { DispatchMessageW(&msg) };
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_CLICKED => {
            let point = POINT { x: wparam.0 as isize as i32, y: lparam.0 as i32 };
            if let Some((mode, next)) =
                client_window_at(point).and_then(crate::movemode::on_click)
            {
                TARGET.set(Some((mode, next)));
                let delay = crate::movemode::delay(mode).as_millis() as u32;
                unsafe { SetTimer(Some(hwnd), SWITCH_TIMER, delay, None) };
            }
        }
        WM_INDICATOR => show(hwnd),
        WM_REPLACE => place(hwnd),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            let resize = DRAG.get().map_or_else(|| on_corner(hwnd, cursor()), |d| d.resize);
            let shape = if resize { IDC_SIZENWSE } else { IDC_SIZEALL };
            if let Ok(shape) = unsafe { LoadCursorW(None, shape) } {
                unsafe { SetCursor(Some(shape)) };
            }
            return LRESULT(1);
        }
        WM_LBUTTONDOWN => {
            let mut window = RECT::default();
            if unsafe { GetWindowRect(hwnd, &mut window) }.is_ok() {
                let at = cursor();
                DRAG.set(Some(Drag {
                    cursor: at,
                    window,
                    resize: on_corner(hwnd, at),
                    scale: crate::movemode::placement().scale,
                }));
                unsafe { SetCapture(hwnd) };
            }
        }
        WM_MOUSEMOVE => {
            if let Some(drag) = DRAG.get() {
                follow(hwnd, drag);
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            // A click that moved nothing leaves the indicator where it was,
            // still following the taskbar.
            if let Some(drag) = DRAG.take() {
                let _ = unsafe { ReleaseCapture() };
                let mut window = RECT::default();
                if unsafe { GetWindowRect(hwnd, &mut window) }.is_ok() && window != drag.window {
                    keep(window);
                    // Back whole on its screen if let go over an edge, and
                    // that spot is the one kept.
                    place(hwnd);
                    if unsafe { GetWindowRect(hwnd, &mut window) }.is_ok() {
                        keep(window);
                    }
                }
            }
        }
        WM_TIMER if wparam.0 == SWITCH_TIMER => {
            let _ = unsafe { KillTimer(Some(hwnd), SWITCH_TIMER) };
            if let Some((mode, next)) = TARGET.take()
                && crate::movemode::is_active(mode)
            {
                super::focus_window(next);
            }
        }
        WM_TIMER if wparam.0 == FADE_TIMER => step_fade(hwnd),
        WM_TIMER if wparam.0 == HIDE_TIMER => {
            let _ = unsafe { KillTimer(Some(hwnd), HIDE_TIMER) };
            SHOWN.with_borrow_mut(|lines| lines.retain(|line| line.on));
            place(hwnd);
        }
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}

/// The top-level window whose client area is under `point`: a click on a
/// title bar or a border is not a click in the game.
fn client_window_at(point: POINT) -> Option<WindowId> {
    let under = unsafe { WindowFromPoint(point) };
    if under.0.is_null() {
        return None;
    }
    let root = unsafe { GetAncestor(under, GA_ROOT) };
    let mut inside = point;
    let mut client = RECT::default();
    if !unsafe { ScreenToClient(root, &mut inside) }.as_bool()
        || unsafe { GetClientRect(root, &mut client) }.is_err()
    {
        return None;
    }
    let hit = (client.left..client.right).contains(&inside.x)
        && (client.top..client.bottom).contains(&inside.y);
    hit.then(|| WindowId::from_hwnd(root))
}

fn scaled(value: i32) -> i32 {
    value * unsafe { GetDpiForSystem() }.max(96) as i32 / 96
}

/// Records where the user left the indicator.
fn keep(window: RECT) {
    crate::movemode::moved(Placement {
        corner: Some((window.right, window.bottom)),
        ..crate::movemode::placement()
    });
}

/// A length of the indicator at its current size.
fn sized(value: i32) -> i32 {
    scaled(value) * crate::movemode::placement().scale as i32 / 100
}

fn cursor() -> POINT {
    let mut at = POINT::default();
    let _ = unsafe { GetCursorPos(&mut at) };
    at
}

/// Whether `at` is on the corner that resizes.
fn on_corner(hwnd: HWND, at: POINT) -> bool {
    let mut window = RECT::default();
    // Wide enough for the rounded corner, and for a small banner.
    let grip = sized(30).max(scaled(18));
    unsafe { GetWindowRect(hwnd, &mut window) }.is_ok()
        && at.x >= window.right - grip
        && at.y >= window.bottom - grip
}

/// Moves or resizes the indicator with the pointer.
fn follow(hwnd: HWND, drag: Drag) {
    let at = cursor();
    let (dx, dy) = (at.x - drag.cursor.x, at.y - drag.cursor.y);
    let (left, top) = (drag.window.left, drag.window.top);
    let width = drag.window.right - left;
    let height = drag.window.bottom - top;
    if drag.resize {
        // The top left corner stays; the size follows the width.
        let scale = crate::movemode::valid_scale(
            (drag.scale as i32 * (width + dx).max(1) / width.max(1)).max(0) as u32,
        );
        let count = SHOWN.with_borrow(Vec::len) as i32;
        let new_width = scaled(WIDTH) * scale as i32 / 100;
        let line_height = scaled(LINE_HEIGHT) * scale as i32 / 100;
        crate::movemode::moved(Placement {
            corner: Some((left + new_width, top + count * line_height)),
            scale,
        });
        if new_width != width || count * line_height != height {
            draw(hwnd, POINT { x: left, y: top }, new_width, line_height);
        }
    } else {
        move_window(hwnd, left + dx, top + dy);
    }
}

/// Above everything else, without drawing it again.
fn move_window(hwnd: HWND, x: i32, y: i32) {
    let flags = SWP_NOACTIVATE | SWP_NOSIZE;
    let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, 0, 0, flags) };
}

/// The work area of the screen showing `rect`, if any does.
fn work_area_of(rect: &RECT) -> Option<RECT> {
    let monitor = unsafe { MonitorFromRect(rect, MONITOR_DEFAULTTONULL) };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    (!monitor.is_invalid() && unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool())
        .then_some(info.rcWork)
}

fn show(hwnd: HWND) {
    let lines = std::mem::take(&mut *NEXT.lock().unwrap_or_else(|e| e.into_inner()));
    let _ = unsafe { KillTimer(Some(hwnd), HIDE_TIMER) };
    if lines.iter().any(|line| !line.on) {
        unsafe { SetTimer(Some(hwnd), HIDE_TIMER, OFF_MS, None) };
    }
    SHOWN.set(lines);
    place(hwnd);
}

/// Sizes the window to the lines to show and puts it where the user left it,
/// or above the taskbar, or hides it.
fn place(hwnd: HWND) {
    let count = SHOWN.with_borrow(Vec::len) as i32;
    fade(hwnd, if count == 0 { 0.0 } else { 1.0 });
    if count == 0 {
        return;
    }
    // A change under way places the window itself.
    if DRAG.get().is_some() {
        return;
    }
    let (width, line_height) = (sized(WIDTH), sized(LINE_HEIGHT));
    let height = count * line_height;
    // Where it was left, whole on that screen; a screen that has gone
    // sends it back to the default spot.
    let saved = crate::movemode::placement().corner.and_then(|(right, bottom)| {
        let wanted = RECT { left: right - width, top: bottom - height, right, bottom };
        let work = work_area_of(&wanted)?;
        let x = wanted.left.min(work.right - width).max(work.left);
        let y = wanted.top.min(work.bottom - height).max(work.top);
        Some((x, y))
    });
    let (x, y) = saved.unwrap_or_else(|| {
        let mut work = RECT::default();
        let _ = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&raw mut work).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        let margin = scaled(20);
        (work.right - width - margin, work.bottom - height - margin)
    });
    draw(hwnd, POINT { x, y }, width, line_height);
    move_window(hwnd, x, y);
}

/// The banner of one mode as it shows on screen, for the settings.
pub fn mode_banner(line: &crate::movemode::Line, width: u32, height: u32) -> Option<crate::turn::Picture> {
    crate::banner::picture(std::slice::from_ref(line), width, height, false, words)
}

/// Draws the lines again, where the window is to be.
fn draw(hwnd: HWND, at: POINT, width: i32, line_height: i32) {
    let picture = SHOWN.with_borrow(|lines| {
        crate::banner::picture(lines, width.max(1) as u32, line_height.max(1) as u32, true, words)
    });
    if let Some(surface) = picture.as_ref().and_then(Surface::new) {
        surface.blend(hwnd, at, OPACITY.get());
        SURFACE.set(Some(surface));
    }
}

/// Starts bringing the banner into view (1), or out of it (0).
fn fade(hwnd: HWND, to: f32) {
    let under_way = FADE.get().map_or(OPACITY.get(), |(.., to)| to);
    if under_way != to {
        FADE.set(Some((Instant::now(), OPACITY.get(), to)));
        unsafe { SetTimer(Some(hwnd), FADE_TIMER, 10, None) };
        step_fade(hwnd);
    }
}

fn step_fade(hwnd: HWND) {
    let Some((since, from, to)) = FADE.get() else { return };
    let time = crate::ui::motion::fade_time().as_secs_f32();
    let part = if time > 0.0 { (since.elapsed().as_secs_f32() / time).min(1.0) } else { 1.0 };
    OPACITY.set(from + (to - from) * part);
    let mut window = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut window) }.is_ok() {
        let at = POINT { x: window.left, y: window.top };
        SURFACE.with_borrow(|surface| {
            if let Some(surface) = surface {
                surface.blend(hwnd, at, OPACITY.get());
            }
        });
    }
    if part >= 1.0 {
        FADE.set(None);
        let _ = unsafe { KillTimer(Some(hwnd), FADE_TIMER) };
        if to == 0.0 {
            let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
            SURFACE.set(None);
        }
    }
}

/// A text in the interface's lettering, as opacities.
pub(super) fn words(text: &str, size: i32) -> Option<Mask> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(
            -size,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Lilita One"),
        );
        let previous_font = SelectObject(dc, HGDIOBJ(font.0));
        let mut extent = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &wide, &mut extent);
        let (width, height) = (extent.cx.max(0) as usize, extent.cy.max(0) as usize);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: extent.cx,
                biHeight: -extent.cy,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let mut mask = None;
        if width * height > 0
            && let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)
        {
            let previous = SelectObject(dc, HGDIOBJ(bitmap.0));
            // White on black: how white a pixel is says how much of it is ink.
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0xFF_FFFF));
            let _ = TextOutW(dc, 0, 0, &wide);
            let _ = GdiFlush();
            // SAFETY: the section holds width x height pixels of 4 bytes, and
            // lives until the lines below.
            let pixels = std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), width * height);
            mask = Some(Mask { width, height, alpha: pixels.iter().map(|p| p[1]).collect() });
            SelectObject(dc, previous);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
        }
        SelectObject(dc, previous_font);
        let _ = DeleteObject(HGDIOBJ(font.0));
        let _ = DeleteDC(dc);
        mask
    }
}
