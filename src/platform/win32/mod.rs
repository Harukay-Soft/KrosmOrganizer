mod autostart;
mod clipboard;
mod close;
mod dialog;
mod enumerate;
mod focus;
mod icon;
mod install;
mod hooks;
mod keyboard_layout;
mod keys;
mod locale;
mod main_window;
mod mount;
mod movemode;
mod net;
mod notifications;
pub mod placement;
pub mod overlay;
mod process;
mod shell;
pub mod single_instance;
pub mod taskbar;
mod titles;
mod watcher;

use windows::Win32::Foundation::HWND;

use super::WindowId;
use crate::triggers::Modifier;

pub use autostart::{autostart, set_autostart};
pub use close::close_window;
pub use main_window::{pick_file, set_clipboard};
pub use focus::{focus_window, foreground_window, is_own_window};
pub use hooks::spawn_hooks;
pub use icon::{exe_icon, window_exe_path};
mod maximize;
pub use maximize::{maximize_windows, HAS_MAXIMIZE};
pub use keys::{key_from_event, key_label};
pub use locale::detect_system_lang;
pub use main_window::{
    close_main_window, main_window_is_away, minimize_main_window, register_main_window, show_main_window,
};
pub use net::{https_download, https_get};
pub use install::{UPDATED_ARG, relaunch, remove_old_exe, replace_exe, sha256};
pub use mount::send_mount_key;
pub use movemode::{move_indicator, refresh_indicator, spawn_move_mode};
pub use notifications::{restore_foreground_lock, spawn_notifications, unlock_foreground};
pub use shell::{open_folder, open_notification_settings};
pub use titles::{restore_titles, set_short_titles};
pub use watcher::{is_dofus_window, spawn_watcher};

pub const HAS_AUTOSTART: bool = true;
pub const HAS_CLIPBOARD: bool = true;
pub const HAS_FILE_DIALOG: bool = true;
pub const HAS_TASKBAR_SORT: bool = true;
pub const HAS_SHORT_TITLES: bool = true;
/// Rétro's Shift+D, on a click.
pub const HAS_MOUNT: bool = true;
/// `crate::movemode`.
pub const HAS_MOVE_MODE: bool = true;
pub const HAS_OVERLAY: bool = true;
/// Autofocus and auto-accept from the notifications (`crate::notify`).
pub const HAS_NOTIFICATIONS: bool = true;
pub const WINDOW_ICON_PNG: &[u8] = crate::assets::ICON_PNG;
pub const WINDOW_ICON_SIZE: u32 = 64;
/// Alt and Windows are left out: the game would see the modifier pressed
/// and released alone around the swallowed key, which opens the window
/// menu (Alt) or the Start menu (Windows).
pub const CLOSE_MODIFIERS: &[Modifier] = &[Modifier::Ctrl, Modifier::Shift];

/// HWND, as an integer.
pub(super) type RawWindowId = isize;
/// HWND, as an integer.
pub(super) type RawMainWindow = isize;
/// HWND, as an integer.
pub(super) type RawOverlayWindow = isize;

impl WindowId {
    fn from_hwnd(hwnd: HWND) -> Self {
        Self(hwnd.0 as isize)
    }

    fn hwnd(self) -> HWND {
        HWND(self.0 as *mut _)
    }
}
