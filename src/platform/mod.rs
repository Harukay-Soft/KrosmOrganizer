//! Everything that talks to the operating system. The rest of the crate
//! reaches Windows only through the items below.
//!
//! Contract:
//!
//! - [`WindowId`]: a Dofus client window. [`MainWindow`]: the KrosmOrganizer
//!   window, built by `MainWindow::from_raw_handle(RawWindowHandle) ->
//!   Option<MainWindow>`.
//! - `HAS_TASKBAR_SORT: bool`: the sort button is shown only when true.
//!   `taskbar::{is_sorting, reorder}` must exist either way.
//! - `WINDOW_ICON_PNG: &[u8]`, `WINDOW_ICON_SIZE: u32`: the window icon,
//!   decoded and scaled to that side at startup.
//! - Detection: `spawn_watcher(WindowsSnapshot, egui::Context, String,
//!   Receiver<()>)` publishes the clients, filed by `Clients::add` from the
//!   title of their game window (the title regex, or the login screen),
//!   and calls `crate::overlay::foreground_changed` each time another app
//!   or window comes to the front;
//!   `is_dofus_window(WindowId) -> bool` also accepts a client that is not
//!   logged in yet.
//! - Focus: `focus_window(WindowId)`, `foreground_window() ->
//!   Option<WindowId>`, `is_own_window(WindowId) -> bool` (a window of
//!   KrosmOrganizer itself: main window, overlay, menus).
//! - Closing: `close_window(WindowId, bool)` asks a Dofus client to quit
//!   (its close button), or kills it when the
//!   flag says force. It returns at once (the input hooks call it) and
//!   does nothing to a window `is_dofus_window` doesn't recognise.
//! - Global input: `spawn_hooks()` starts the system-wide keyboard and
//!   mouse listeners. They stay inert while `hooks::is_enabled()` is false,
//!   and hand each trigger to `hooks::handle`, which says whether to
//!   swallow it.
//! - Keys: `Trigger::Key` holds a platform-native key code.
//!   `key_from_event(egui::Key, Option<egui::Key>) -> Option<u32>` converts
//!   an egui key press into it, `key_label(u32) -> String` displays it.
//! - Main window: `register_main_window(MainWindow)` once at startup, then
//!   `show_main_window()` / `close_main_window()` from the tray handlers and
//!   the second-launch waiter, which run while the eframe loop may be
//!   parked. `placement::{position(MainWindow) -> Option<(i32, i32)>,
//!   restore(MainWindow, (i32, i32))}` persist its position.
//!   `minimize_main_window(&egui::Context)` minimizes it to the taskbar.
//! - `taskbar::is_sorting() -> bool`, `taskbar::reorder(Vec<WindowId>,
//!   impl FnOnce() + Send + 'static)`.
//! - Single instance: `single_instance::acquire_or_signal_existing() ->
//!   AcquireResult` (`First(SingleInstanceGuard)` or `SignalledExisting`),
//!   then `single_instance::spawn_waiter(SingleInstanceGuard, impl Fn() +
//!   Send + 'static)` calls back each time another launch asks to be shown.
//!   `single_instance::release()` lets a relaunch take the lock.
//! - `detect_system_lang() -> Lang`, `open_folder(&Path)`,
//!   `open_notification_settings()`.
//! - Network: `https_get(&str, &str, usize) -> Option<Vec<u8>>` fetches
//!   `https://<host><path>`, blocking, from a worker thread, and returns
//!   the body of a 200 answer of at most that many bytes. None on any
//!   failure (no network, proxy, TLS, status, a timeout of a few tens of
//!   seconds). It writes nothing to disk (no HTTP cache, no cookie) and
//!   sends nothing identifying: `User-Agent: KrosmOrganizer`, the headers the
//!   OS stack always adds, no cookie, no credential. Its only caller is
//!   `crate::update`: the check, and the download the user asks for.
//!   `https_download` is the same, reporting the bytes received.
//! - Self-update: `sha256(&[u8])`, `replace_exe(&[u8]) -> Option<PathBuf>`
//!   puts a new exe in place of the running one, `relaunch(&Path)` starts it
//!   with `UPDATED_ARG`, `remove_old_exe()` deletes the one moved aside.
//! - Short titles: `HAS_SHORT_TITLES: bool`; `set_short_titles(bool)` takes
//!   effect at the next scan, `restore_titles(windows)` at once, on exit.
//! - Clipboard: `HAS_CLIPBOARD: bool`; `set_clipboard(&str) -> bool` writes a
//!   text for the user to paste. Nothing is read from it.
//! - Settings file: `HAS_FILE_DIALOG: bool`; `pick_file(save, name)` asks the
//!   user for a path with the system's window, `pick_sound()` for a WAV.
//! - `rounds_corners()`: whether the system rounds the windows itself.
//! - Start with the system: `HAS_AUTOSTART: bool`; `autostart()` and
//!   `set_autostart(bool)`, which the user alone switches.
//! - Mount: `HAS_MOUNT: bool`; `send_mount_key(WindowId, Option<WindowId>)` brings that one
//!   Dofus Rétro client to the front, presses Shift+D once and comes back
//!   to the second window.
//!   Called for one click of the user, never in a loop over clients.
//! - Move and quest modes (`crate::movemode`): `HAS_MOVE_MODE: bool`;
//!   `spawn_move_mode()` watches the user's clicks, `move_indicator(..)`
//!   shows or hides the on-screen indicator, `mode_banner(..)` draws it for
//!   the settings.
//! - "Your turn" banner (`crate::turn`): `try_turn(Option<WindowId>, banner, sound)`
//!   shows it on demand; the notifications' thread shows it otherwise.
//!   `confirm(on, label)` shows `crate::confirm`'s picture above the taskbar
//!   for a moment, without taking the focus.
//! - Notifications (`crate::notify`): `HAS_NOTIFICATIONS: bool`; the
//!   settings tab exists only when true, but `spawn_notifications`,
//!   `unlock_foreground` and `restore_foreground_lock` must exist either
//!   way. `spawn_notifications(Arc<notify::Shared>, WindowsSnapshot,
//!   egui::Context)` reads them on a thread of its own.
//! - Character overlay: `HAS_OVERLAY: bool`; the option and the overlay
//!   exist only when true. The model, the gestures and the rules are
//!   `crate::overlay`'s; `ui::overlay` draws three egui viewports, and App
//!   owns whether the bar shows (`ShowGate`) and persists the `Event`s it
//!   queues. [`OverlayWindow`] is one of those windows. Coordinates are
//!   physical screen pixels, y downwards. A click on the overlay never
//!   activates KrosmOrganizer: that would blind the global input hooks
//!   until Dofus is back in front.
//!   - `overlay::attach(&str, bool) -> Option<OverlayWindow>`, called from
//!     an overlay viewport's ui callback, finds the window titled so on the
//!     UI thread, strips its frame and keeps it out of the taskbar; unless
//!     the flag says it activates (the menu), a click never activates it,
//!     for good (winit rewrites the window styles on every change of its
//!     own). `overlay::activate(OverlayWindow)` brings the menu in front,
//!     right after the click that opened it: it takes the focus so that a
//!     click elsewhere closes it, then gives the foreground back.
//!   - `overlay::make_fading(OverlayWindow)` hides the bar until
//!     `overlay::fade(OverlayWindow, bool, Duration)` brings it into view or
//!     out of it; App hides its window at the end.
//!   - `overlay::rect(OverlayWindow) -> Option<ScreenRect>`,
//!     `overlay::move_to(OverlayWindow, (i32, i32))` (never activates),
//!     `overlay::cursor_position() -> (i32, i32)`.
//!   - Work areas (screen minus the taskbar): `overlay::work_area(
//!     OverlayWindow)` of its screen, `overlay::work_area_of(ScreenRect)` of
//!     the screen showing most of that rectangle (None when none does),
//!     `overlay::main_work_area()`; all `-> Option<ScreenRect>`.
//!     `crate::overlay::{place, keep_on_screen}` and the gestures build on
//!     them.

#[cfg(windows)]
mod win32;
#[cfg(windows)]
pub use win32::*;

#[cfg(not(windows))]
compile_error!("Windows uniquement");

/// A Dofus client window. Opaque outside `platform`: the raw value only
/// means something to the backend that produced it. Its order means
/// nothing either, it only keeps a list in the same order from one scan to
/// the next.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct WindowId(RawWindowId);

#[cfg(test)]
impl WindowId {
    /// Distinct ids for tests that must not depend on a system.
    pub fn test(n: i16) -> Self {
        Self(RawWindowId::from(n))
    }
}

/// The KrosmOrganizer window, as opposed to the Dofus windows it manages.
#[derive(Clone, Copy, Debug)]
pub struct MainWindow(RawMainWindow);

/// One of the overlay's windows (`crate::overlay`), an egui viewport's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayWindow(RawOverlayWindow);
