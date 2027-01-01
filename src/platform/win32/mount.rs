//! Dofus Rétro's mount shortcut: one click of the user, one Shift+D, to the one
//! client of the character clicked. Never repeated, never sent to several.
//! Clicks made while one is being sent wait their turn.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY, VK_D, VK_LSHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, WS_EX_TOPMOST,
};

use super::{focus_window, foreground_window, is_own_window};
use crate::platform::WindowId;

/// Shift is held alone this long before D, so that the client never reads a
/// bare D, which opens the mount window instead.
const SHIFT_LEAD: Duration = Duration::from_millis(40);
/// Between the other key changes, for the same reason.
const KEY_GAP: Duration = Duration::from_millis(30);
/// Left to the client to read the keys before the keyboard moves on.
const SETTLE: Duration = Duration::from_millis(80);
/// A client needs a moment to take the keyboard once it is in front.
const FOCUS_SETTLE: Duration = Duration::from_millis(120);

/// Marks our own keystrokes, so that the shortcut hook lets them through.
pub(super) const OWN_INPUT: usize = 0x4B52_4F53;

struct Queue {
    waiting: VecDeque<WindowId>,
    sending: Option<WindowId>,
    running: bool,
}

/// Never held while a window is being focused: that waits on the UI thread,
/// which takes this lock on a click.
static QUEUE: Mutex<Queue> =
    Mutex::new(Queue { waiting: VecDeque::new(), sending: None, running: false });

fn queue() -> std::sync::MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Brings `window` to the front, presses Shift+D there, then comes back to
/// `back`, the window the click was made in, or stays there. Nothing is sent
/// unless `window` is in front.
/// A click on a character already waiting is dropped: a double click must not
/// mount then dismount.
pub fn send_mount_key(window: WindowId, back: Option<WindowId>) {
    {
        let mut queue = queue();
        if queue.sending == Some(window) || queue.waiting.contains(&window) {
            return;
        }
        queue.waiting.push_back(window);
        if std::mem::replace(&mut queue.running, true) {
            return;
        }
    }
    std::thread::spawn(move || send_queued(back));
}

fn send_queued(back: Option<WindowId>) {
    // The next click must land on our window, not in the game under it.
    let raised = back.filter(|w| is_own_window(*w) && raise(*w, true));
    loop {
        let next = {
            let mut queue = queue();
            queue.sending = queue.waiting.pop_front();
            queue.sending
        };
        if let Some(window) = next {
            send_to(window);
            continue;
        }
        if let Some(back) = back {
            focus_window(back);
        }
        let mut queue = queue();
        // A click may have come in meanwhile.
        if queue.waiting.is_empty() {
            queue.running = false;
            break;
        }
    }
    if let Some(window) = raised {
        raise(window, false);
    }
}

fn send_to(window: WindowId) {
    // A click on our window takes the keyboard back: try again.
    for _ in 0..3 {
        // Already there from the overlay: asked twice, it would only stutter.
        if foreground_window() != Some(window) {
            focus_window(window);
        }
        let deadline = Instant::now() + Duration::from_millis(600);
        while foreground_window() != Some(window) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(15));
        }
        std::thread::sleep(FOCUS_SETTLE);
        if foreground_window() == Some(window) && press_shift_d(window) {
            std::thread::sleep(SETTLE);
            return;
        }
        // The user went somewhere else: nothing is sent.
        if !foreground_window().is_some_and(is_own_window) {
            return;
        }
    }
}

/// Keeps our window above the others, or lets go. False when it already was
/// (the "always on top" option), so that it is left that way.
fn raise(window: WindowId, on: bool) -> bool {
    let hwnd = window.hwnd();
    unsafe {
        if on && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 {
            return false;
        }
        let level = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        SetWindowPos(hwnd, Some(level), 0, 0, 0, 0, flags).is_ok()
    }
}

/// Whether D went out.
fn press_shift_d(window: WindowId) -> bool {
    let down = KEYBD_EVENT_FLAGS(0);
    press(VK_LSHIFT, down);
    std::thread::sleep(SHIFT_LEAD);
    // The user may have switched windows meanwhile: D goes nowhere else.
    let sent = foreground_window() == Some(window);
    if sent {
        press(VK_D, down);
        std::thread::sleep(KEY_GAP);
        press(VK_D, KEYEVENTF_KEYUP);
        std::thread::sleep(KEY_GAP);
    }
    // Always released, whatever happened.
    press(VK_LSHIFT, KEYEVENTF_KEYUP);
    sent
}

fn press(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: OWN_INPUT,
            },
        },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}
