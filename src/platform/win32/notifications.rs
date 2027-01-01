//! Reads the Windows notifications for `crate::notify`, and does what its
//! rules decide. Rewritten from Dracoon (Slyss42, MIT, see NOTICE.md).
//!
//! The notifications are polled: an app without a package identity, like
//! this one, is usually refused the change event.

use std::collections::HashSet;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui;
use windows::core::{w, PCSTR};
use windows::Win32::Foundation::{HANDLE, HMODULE};
use windows::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, FindNextFileW, WIN32_FIND_DATAW};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, SystemParametersInfoW, SPIF_SENDCHANGE,
    SPI_GETFOREGROUNDLOCKTIMEOUT, SPI_SETFOREGROUNDLOCKTIMEOUT, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

use super::process::{self, ExeCache};
use super::focus::stop_flashing;
use super::{focus_window, foreground_window, turn};
use crate::dofus::WindowsSnapshot;
use crate::notify::{self, Access, Shared, System, Toast};
use crate::platform::WindowId;

const POLL: Duration = Duration::from_millis(200);

pub fn spawn_notifications(shared: Arc<Shared>, windows: WindowsSnapshot, ctx: egui::Context) {
    // Without this thread the app still does everything else.
    let _ = std::thread::Builder::new()
        .name("krosm-notifications".into())
        .spawn(move || run(&shared, &windows, &ctx));
}

fn run(shared: &Shared, windows: &WindowsSnapshot, ctx: &egui::Context) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut listener: Option<UserNotificationListener> = None;
    let mut seen: HashSet<u32> = HashSet::new();
    // False until the notifications already there have been noted: they
    // are history, not to be acted on.
    let mut primed = false;
    loop {
        std::thread::sleep(POLL);
        let prefs = shared.prefs();
        if !shared.is_active() || !prefs.listening() {
            primed = false;
            continue;
        }
        if listener.is_none() {
            listener = open_listener(shared);
            ctx.request_repaint();
            if listener.is_none() {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        }
        let Some(current) = &listener else { continue };
        let Ok(list) = current
            .GetNotificationsAsync(NotificationKinds::Toast)
            .and_then(|op| op.join())
        else {
            // Access may have been withdrawn: ask again.
            listener = None;
            continue;
        };
        if seen.len() > 2000 {
            seen.clear();
            primed = false;
        }
        let new: Vec<UserNotification> = list
            .into_iter()
            .filter(|n| n.Id().is_ok_and(|id| seen.insert(id)))
            .collect();
        if !primed {
            primed = true;
            continue;
        }
        for notification in new {
            let Some(toast) = read(&notification) else { continue };
            let accounts: Vec<(String, WindowId)> = windows
                .load()
                .accounts
                .iter()
                .map(|w| (w.slot_key.clone(), w.hwnd))
                .collect();
            let report = notify::handle(&prefs, &toast, &accounts, &mut Windows);
            let Some(report) = report else { continue };
            // Only what was recognised as Dofus's is ever removed, after
            // the answer: the notifications of other apps stay.
            // (`app_id` is Some only for Dofus here.)
            if prefs.remove_notification && toast.app_id.is_some() {
                let _ = current.RemoveNotification(toast.id);
            }
            shared.set_last(report);
            ctx.request_repaint();
        }
    }
}

fn open_listener(shared: &Shared) -> Option<UserNotificationListener> {
    let listener = UserNotificationListener::Current().ok();
    let status = listener
        .as_ref()
        .and_then(|l| l.RequestAccessAsync().and_then(|op| op.join()).ok());
    let allowed = status == Some(UserNotificationListenerAccessStatus::Allowed);
    shared.set_access(if allowed { Access::Allowed } else { Access::Denied });
    listener.filter(|_| allowed)
}

/// None for a notification of another app, whose text is not even read, or
/// without a text.
fn read(notification: &UserNotification) -> Option<Toast> {
    let mut toast = Toast {
        id: notification.Id().ok()?,
        app_id: notification
            .AppInfo()
            .and_then(|info| info.AppUserModelId())
            .ok()
            .map(|s| s.to_string_lossy()),
        age: notification.CreationTime().ok().and_then(|t| age(t.universal_time)),
        ..Toast::default()
    };
    if toast.is_foreign() {
        return None;
    }
    let elements = notification
        .Notification()
        .and_then(|n| n.Visual())
        .and_then(|v| v.GetBinding(&KnownNotificationBindings::ToastGeneric()?))
        .and_then(|b| b.GetTextElements())
        .ok()?;
    let mut texts = elements.into_iter().map(|e| e.Text().map(|s| s.to_string_lossy()).unwrap_or_default());
    toast.title = texts.next()?;
    toast.body = texts.next().unwrap_or_default();
    Some(toast)
}

/// `created` is in 100 ns ticks since 1601, as Windows counts.
fn age(created: i64) -> Option<Duration> {
    const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
    let since_unix = u64::try_from(created.checked_sub(UNIX_EPOCH_TICKS)?).ok()?;
    let created = UNIX_EPOCH + Duration::from_nanos(since_unix.checked_mul(100)?);
    SystemTime::now().duration_since(created).ok()
}

struct Windows;

impl System for Windows {
    fn focus(&mut self, window: WindowId) -> bool {
        bring_forward(window)
    }

    fn accept(&mut self, window: WindowId, id: u32, body: &str) -> bool {
        let done = answer_yes(window, id, body).is_some();
        // Accepted without a switch: nothing else would end the blinking.
        if done {
            stop_flashing(window);
        }
        done
    }

    fn announce_turn(&mut self, window: WindowId, banner: bool, sound: Option<u8>) {
        turn::announce_turn(window, banner, sound);
    }

    fn return_to(&mut self, sender: WindowId, recipient: WindowId) {
        let _ = std::thread::Builder::new()
            .name("krosm-return".into())
            .spawn(move || {
                // The game brings the recipient forward first: wait for it.
                let until = Instant::now() + Duration::from_millis(1500);
                while Instant::now() < until && foreground_window() != Some(recipient) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                std::thread::sleep(Duration::from_millis(100));
                bring_forward(sender);
            });
    }
}

/// Focuses and checks that Windows did let the window come.
fn bring_forward(window: WindowId) -> bool {
    for _ in 0..2 {
        focus_window(window);
        std::thread::sleep(Duration::from_millis(40));
        if foreground_window() == Some(window) {
            return true;
        }
    }
    false
}

/// Presses "yes" by writing to the pipe the game listens on for this
/// notification. None as soon as anything is unsure.
fn answer_yes(window: WindowId, id: u32, body: &str) -> Option<()> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(window.hwnd(), Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    let base = std::env::var("LOCALAPPDATA").ok()?;
    let row = database_row(&format!(r"{base}\Microsoft\Windows\Notifications\wpndatabase.db"), id);
    let row = row.as_ref().map(|(tag, payload)| (tag.as_str(), payload.as_str()));
    let (pipe, message) = notify::choose_pipe(&list_pipes(), row, pid, body)?;
    send(&pipe, &message, pid)
}

/// Writes `message` to `pipe`, only if the client `pid`, or another Dofus
/// process, is the one listening on it.
fn send(pipe: &str, message: &str, pid: u32) -> Option<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .share_mode(0)
        .open(format!(r"\\.\pipe\{pipe}"))
        .ok()?;
    // Write only to a pipe held by the game itself.
    let mut owner = 0u32;
    unsafe { GetNamedPipeServerProcessId(HANDLE(file.as_raw_handle()), &mut owner) }.ok()?;
    if owner != pid && !is_dofus(owner) {
        return None;
    }
    let bytes: Vec<u8> = message.encode_utf16().flat_map(u16::to_le_bytes).collect();
    file.write_all(&bytes).ok()
}

fn is_dofus(pid: u32) -> bool {
    process::exe_filename_cached(pid, &mut ExeCache::new())
        .is_some_and(|name| name.to_lowercase().contains("dofus"))
}

fn list_pipes() -> Vec<String> {
    let mut names = Vec::new();
    let mut data = WIN32_FIND_DATAW::default();
    let Ok(find) = (unsafe { FindFirstFileW(w!(r"\\.\pipe\*"), &mut data) }) else {
        return names;
    };
    loop {
        let len = data.cFileName.iter().position(|&c| c == 0).unwrap_or(data.cFileName.len());
        names.push(String::from_utf16_lossy(&data.cFileName[..len]));
        if unsafe { FindNextFileW(find, &mut data) }.is_err() {
            break;
        }
    }
    let _ = unsafe { FindClose(find) };
    names
}

/// The SQLite that ships with Windows, loaded from System32 only, when
/// first needed: without it, only the lone-pipe fallback is left.
struct Sqlite {
    open: unsafe extern "system" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int,
    busy_timeout: unsafe extern "system" fn(*mut c_void, c_int) -> c_int,
    prepare: unsafe extern "system" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void, *mut *const c_char) -> c_int,
    bind_int64: unsafe extern "system" fn(*mut c_void, c_int, i64) -> c_int,
    step: unsafe extern "system" fn(*mut c_void) -> c_int,
    column_blob: unsafe extern "system" fn(*mut c_void, c_int) -> *const u8,
    column_bytes: unsafe extern "system" fn(*mut c_void, c_int) -> c_int,
    finalize: unsafe extern "system" fn(*mut c_void) -> c_int,
    close: unsafe extern "system" fn(*mut c_void) -> c_int,
}

fn winsqlite() -> Option<HMODULE> {
    unsafe { LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()
}

/// SAFETY: `F` must be the function pointer type of the export `name`.
unsafe fn export<F: Copy>(library: HMODULE, name: &CStr) -> Option<F> {
    let address = unsafe { GetProcAddress(library, PCSTR(name.as_ptr().cast())) }?;
    Some(unsafe { std::mem::transmute_copy(&address) })
}

impl Sqlite {
    fn load() -> Option<&'static Self> {
        static SQLITE: OnceLock<Option<Sqlite>> = OnceLock::new();
        SQLITE
            .get_or_init(|| {
                let library = winsqlite()?;
                // SAFETY: the signatures are those of the SQLite C API.
                unsafe {
                    Some(Sqlite {
                        open: export(library, c"sqlite3_open_v2")?,
                        busy_timeout: export(library, c"sqlite3_busy_timeout")?,
                        prepare: export(library, c"sqlite3_prepare_v2")?,
                        bind_int64: export(library, c"sqlite3_bind_int64")?,
                        step: export(library, c"sqlite3_step")?,
                        column_blob: export(library, c"sqlite3_column_blob")?,
                        column_bytes: export(library, c"sqlite3_column_bytes")?,
                        finalize: export(library, c"sqlite3_finalize")?,
                        close: export(library, c"sqlite3_close")?,
                    })
                }
            })
            .as_ref()
    }
}

/// (Tag, Payload) of notification `id` in the database at `path`, the one
/// Windows keeps, opened read only.
fn database_row(path: &str, id: u32) -> Option<(String, String)> {
    const READ_ONLY: c_int = 1;
    const ROW: c_int = 100;
    const QUERY: &CStr = c"SELECT Tag, Payload FROM Notification WHERE Id = ?";
    let sql = Sqlite::load()?;
    let path = CString::new(path).ok()?;
    let mut db = std::ptr::null_mut();
    let mut stmt = std::ptr::null_mut();
    // SAFETY: NUL-terminated strings, handles closed below whatever
    // happens, column data copied before the statement is finalized.
    unsafe {
        let mut found = None;
        if (sql.open)(path.as_ptr(), &mut db, READ_ONLY, std::ptr::null()) == 0 {
            (sql.busy_timeout)(db, 50);
            if (sql.prepare)(db, QUERY.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) == 0
                && (sql.bind_int64)(stmt, 1, i64::from(id)) == 0
                && (sql.step)(stmt) == ROW
            {
                let column = |i| {
                    let data = (sql.column_blob)(stmt, i);
                    let len = usize::try_from((sql.column_bytes)(stmt, i)).ok()?;
                    if data.is_null() {
                        return None;
                    }
                    String::from_utf8(std::slice::from_raw_parts(data, len).to_vec()).ok()
                };
                found = column(0).zip(column(1));
            }
            (sql.finalize)(stmt);
        }
        (sql.close)(db);
        found
    }
}

/// The session's foreground lock delay before we changed it, or `UNSET`.
static PREVIOUS_LOCK: AtomicU32 = AtomicU32::new(UNSET);
const UNSET: u32 = u32::MAX;

/// Lifts Windows' protection against focus stealing, so that a
/// notification can bring a window forward. Only works while KrosmOrganizer
/// is in front; lasts until `restore_foreground_lock` or the end of the
/// Windows session, and is not written to the registry.
pub fn unlock_foreground() {
    if PREVIOUS_LOCK.load(Ordering::Relaxed) != UNSET {
        return;
    }
    let mut current = 0u32;
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETFOREGROUNDLOCKTIMEOUT,
            0,
            Some((&raw mut current).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if read.is_ok() && set_lock(0) {
        PREVIOUS_LOCK.store(current, Ordering::Relaxed);
    }
}

pub fn restore_foreground_lock() {
    let previous = PREVIOUS_LOCK.swap(UNSET, Ordering::Relaxed);
    if previous != UNSET {
        set_lock(previous);
    }
}

fn set_lock(ms: u32) -> bool {
    unsafe {
        SystemParametersInfoW(
            SPI_SETFOREGROUNDLOCKTIMEOUT,
            0,
            Some(ms as usize as *mut c_void),
            SPIF_SENDCHANGE,
        )
    }
    .is_ok()
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::windows::io::FromRawHandle;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_INBOUND;
    use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_WAIT};

    /// Stands for the game: a pipe named like its own, held by this process.
    fn game_pipe(name: &str) -> std::fs::File {
        let path: Vec<u16> = format!(r"\\.\pipe\{name}").encode_utf16().chain([0]).collect();
        let handle = unsafe {
            CreateNamedPipeW(PCWSTR(path.as_ptr()), PIPE_ACCESS_INBOUND, PIPE_TYPE_BYTE | PIPE_WAIT, 1, 4096, 4096, 0, None)
        };
        assert!(!handle.is_invalid());
        unsafe { std::fs::File::from_raw_handle(handle.0) }
    }

    #[test]
    fn answers_the_pipe_of_the_client_in_utf16() {
        let pid = std::process::id();
        let name = format!("dofusretro-notif-{pid}-1");
        let mut server = game_pipe(&name);
        // Wine doesn't list pipes. A real Windows, as on CI, does.
        if std::env::var_os("CI").is_some() {
            assert!(list_pipes().contains(&name), "the pipe is listed");
        }
        let thread = std::thread::spawn(move || {
            // Fails harmlessly when the client is already connected.
            let _ = unsafe { ConnectNamedPipe(HANDLE(server.as_raw_handle()), None) };
            let mut got = Vec::new();
            let _ = server.read_to_end(&mut got);
            got
        });
        assert_eq!(send(&name, "button=Oui;", pid), Some(()));
        let expected: Vec<u8> = "button=Oui;".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(thread.join().unwrap(), expected);
    }

    #[test]
    fn never_writes_to_a_pipe_held_by_someone_else() {
        let name = format!("dofusretro-notif-1-{}", std::process::id());
        let _server = game_pipe(&name);
        // This process is neither client 1 nor a Dofus.
        assert_eq!(send(&name, "button=Oui;", 1), None);
    }

    #[test]
    fn reads_a_notification_row() {
        type Exec = unsafe extern "system" fn(*mut c_void, *const c_char, *const c_void, *mut c_void, *mut *mut c_char) -> c_int;
        const READ_WRITE_CREATE: c_int = 2 | 4;
        let (Some(sql), Some(library)) = (Sqlite::load(), winsqlite()) else {
            // Wine has no winsqlite3. A real Windows, as on CI, does.
            assert!(std::env::var_os("CI").is_none(), "winsqlite3.dll is missing");
            return;
        };
        let exec: Exec = unsafe { export(library, c"sqlite3_exec") }.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wpn.db");
        let path = path.to_str().unwrap();
        let c_path = CString::new(path).unwrap();
        let mut db = std::ptr::null_mut();
        unsafe {
            assert_eq!((sql.open)(c_path.as_ptr(), &mut db, READ_WRITE_CREATE, std::ptr::null()), 0);
            let script = c"CREATE TABLE Notification(Id INTEGER, Tag TEXT, Payload BLOB);
                INSERT INTO Notification VALUES (7, 'tag', CAST('<toast/>' AS BLOB));";
            assert_eq!(exec(db, script.as_ptr(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut()), 0);
            (sql.close)(db);
        }
        assert_eq!(database_row(path, 7), Some(("tag".into(), "<toast/>".into())));
        assert_eq!(database_row(path, 8), None);
        assert_eq!(database_row("Z:\\nowhere\\wpn.db", 7), None);
    }

    #[test]
    fn age_counts_from_the_windows_epoch() {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let ticks = 116_444_736_000_000_000 + i64::try_from(now.as_nanos() / 100).unwrap();
        assert!(age(ticks - 50_000_000).unwrap() >= Duration::from_secs(5));
        assert_eq!(age(0), None);
    }
}
