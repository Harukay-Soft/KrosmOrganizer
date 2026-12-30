//! Move and quest modes (`crate::movemode`): where the user's clicks land, the delayed
//! switch, and the indicator in the bottom right corner of the screen. All
//! on one thread of its own, which the mouse hook only posts to.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    InvalidateRect, ScreenToClient, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DT_CENTER, DT_SINGLELINE, DT_VCENTER, FW_BOLD, HGDIOBJ,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetAncestor, GetClientRect, GetMessageW,
    KillTimer, PostMessageW, RegisterClassW, SetLayeredWindowAttributes, SetTimer, SetWindowPos,
    ShowWindow, SystemParametersInfoW, WindowFromPoint, GA_ROOT, HWND_TOPMOST, LWA_ALPHA, MSG,
    SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WM_APP, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::movemode::{Line, Mode};
use crate::platform::WindowId;

const WM_CLICKED: u32 = WM_APP + 1;
const WM_INDICATOR: u32 = WM_APP + 2;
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
    // Click-through and never active: it can't get between the user and the
    // game.
    let created = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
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

/// Sizes the window to the lines to show, above the taskbar, or hides it.
fn place(hwnd: HWND) {
    let count = SHOWN.with_borrow(Vec::len) as i32;
    if count == 0 {
        let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
        return;
    }
    let mut work = RECT::default();
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut work).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let (width, height, margin) = (scaled(460), count * scaled(LINE_HEIGHT), scaled(20));
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            work.right - width - margin,
            work.bottom - height - margin,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    };
    let _ = unsafe { InvalidateRect(Some(hwnd), None, true) };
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
    let border = scaled(3);
    unsafe {
        let font = CreateFontW(
            -scaled(20),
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
                let top = client.top + index * scaled(LINE_HEIGHT);
                let rect = RECT { top, bottom: top + scaled(LINE_HEIGHT), ..client };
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
        });
        SelectObject(dc, previous);
        let _ = DeleteObject(HGDIOBJ(font.0));
        let _ = EndPaint(hwnd, &ps);
    }
}
