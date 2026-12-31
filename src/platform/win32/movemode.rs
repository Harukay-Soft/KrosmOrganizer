//! Move and quest modes (`crate::movemode`): where the user's clicks land, the delayed
//! switch, and the indicator, in the bottom right corner of the screen until
//! the user drags it elsewhere (its own bottom right corner resizes it). All
//! on one thread of its own, which the mouse hook only posts to.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetMonitorInfoW, InvalidateRect, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONULL,
    ScreenToClient, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DT_CENTER, DT_SINGLELINE, DT_VCENTER, FW_BOLD, HGDIOBJ,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowRect, LoadCursorW, SetCursor, IDC_SIZEALL, IDC_SIZENWSE, MA_NOACTIVATE,
    WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_SETCURSOR,
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetAncestor, GetClientRect, GetMessageW,
    KillTimer, PostMessageW, RegisterClassW, SetLayeredWindowAttributes, SetTimer, SetWindowPos,
    ShowWindow, SystemParametersInfoW, WindowFromPoint, GA_ROOT, HWND_TOPMOST, LWA_ALPHA, MSG,
    SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WM_APP, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::movemode::{Line, Mode, Placement};
use crate::platform::WindowId;

const WM_CLICKED: u32 = WM_APP + 1;
const WM_INDICATOR: u32 = WM_APP + 2;
const WM_REPLACE: u32 = WM_APP + 3;
const SWITCH_TIMER: usize = 1;
const HIDE_TIMER: usize = 2;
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
    let _ = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 240, LWA_ALPHA) };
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
        WM_TIMER if wparam.0 == HIDE_TIMER => {
            let _ = unsafe { KillTimer(Some(hwnd), HIDE_TIMER) };
            SHOWN.with_borrow_mut(|lines| lines.retain(|line| line.on));
            place(hwnd);
        }
        WM_PAINT => paint(hwnd),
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
    let grip = scaled(18);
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
        let new_height = count * (scaled(LINE_HEIGHT) * scale as i32 / 100);
        crate::movemode::moved(Placement {
            corner: Some((left + new_width, top + new_height)),
            scale,
        });
        move_window(hwnd, left, top, new_width, new_height);
    } else {
        move_window(hwnd, left + dx, top + dy, width, height);
    }
}

fn move_window(hwnd: HWND, x: i32, y: i32, width: i32, height: i32) {
    let _ = unsafe {
        SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW)
    };
    let _ = unsafe { InvalidateRect(Some(hwnd), None, true) };
}

/// The work area of the screen showing `rect`, if any does.
fn work_area_of(rect: &RECT) -> Option<RECT> {
    let monitor = unsafe { MonitorFromRect(rect, MONITOR_DEFAULTTONULL) };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    (!monitor.is_invalid() && unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool())
        .then_some(info.rcWork)
}

/// Width of the indicator at its normal size.
const WIDTH: i32 = 460;
/// Height of one line, its frame included.
const LINE_HEIGHT: i32 = 64;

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
    if count == 0 {
        let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
        return;
    }
    // A change under way places the window itself.
    if DRAG.get().is_some() {
        return;
    }
    let (width, height) = (sized(WIDTH), count * sized(LINE_HEIGHT));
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
    move_window(hwnd, x, y, width, height);
}

/// `0xRRGGBB` as GDI wants it.
const fn rgb(color: u32) -> COLORREF {
    COLORREF(((color & 0xFF) << 16) | (color & 0xFF00) | (color >> 16))
}

fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(hwnd, &mut ps) };
    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    let border = sized(3).max(2);
    unsafe {
        let font = CreateFontW(
            -sized(20),
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let previous = SelectObject(dc, HGDIOBJ(font.0));
        SetBkMode(dc, TRANSPARENT);
        SHOWN.with_borrow(|lines| {
            for (index, line) in (0..).zip(lines) {
                let (background, accent) =
                    if line.on { (0x0D2918, 0x3DDC74) } else { (0x2D0F0F, 0xFF5A52) };
                let top = client.top + index * sized(LINE_HEIGHT);
                let rect = RECT { top, bottom: top + sized(LINE_HEIGHT), ..client };
                let mut inner = RECT {
                    left: rect.left + border,
                    top: rect.top + border,
                    right: rect.right - border,
                    bottom: rect.bottom - border,
                };
                let frame = CreateSolidBrush(rgb(accent));
                let fill = CreateSolidBrush(rgb(background));
                FillRect(dc, &rect, frame);
                FillRect(dc, &inner, fill);
                SetTextColor(dc, rgb(accent));
                let mut wide: Vec<u16> = line.text.encode_utf16().collect();
                DrawTextW(dc, &mut wide, &mut inner, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                let _ = DeleteObject(HGDIOBJ(frame.0));
                let _ = DeleteObject(HGDIOBJ(fill.0));
            }
            // Three dots marking the corner that resizes.
            let mark = CreateSolidBrush(rgb(0xC9D2F0));
            let (side, step) = (sized(3).max(2), sized(6).max(4));
            for (x, y) in [(1, 1), (2, 1), (1, 2)] {
                let (right, bottom) =
                    (client.right - border - (x - 1) * step - 2, client.bottom - border - (y - 1) * step - 2);
                FillRect(dc, &RECT { left: right - side, top: bottom - side, right, bottom }, mark);
            }
            let _ = DeleteObject(HGDIOBJ(mark.0));
        });
        SelectObject(dc, previous);
        let _ = DeleteObject(HGDIOBJ(font.0));
        let _ = EndPaint(hwnd, &ps);
    }
}
