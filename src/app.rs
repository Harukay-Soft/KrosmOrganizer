use rust_i18n::t;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use eframe::egui;
use raw_window_handle::HasWindowHandle;

use crate::config::{self, StoredConfig};
use crate::dofus::{DetectedWindow, Game, Clients, WindowsSnapshot, DEFAULT_TITLE_REGEX};
use crate::hooks::{BindingAction, HookHandle};
use crate::i18n::{self, Lang};
use crate::movemode::{self, Mode};
use crate::notify;
use crate::overlay::{self, Display, Layout};
use crate::platform::{self, single_instance, MainWindow, WindowId};
use crate::theme::{self, Theme};
use crate::tray::{self, TrayController, TrayEvent};
use crate::triggers::{BindingTarget, SlotKey, Trigger};
use crate::ui;
use crate::update::{self, Release};

const TOAST_DURATION: std::time::Duration = std::time::Duration::from_millis(2500);

/// A short note at the top of the window.
#[derive(Debug, Clone, Copy)]
pub enum Toast {
    OrderApplied,
    InviteCopied,
    CopyFailed,
    Exported,
    FileFailed,
    SoundFailed,
    Imported,
    Reset,
    MountSent,
    Refreshed,
    UpToDate,
    UpdateFound(update::Version),
    CheckFailed,
}

const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

/// Triggers assigned to 2+ BindingTargets that are actually wired.
///
/// Account bindings whose slot is absent from `live_slots` are skipped:
/// `sync_state_to_hooks` only emits a `Focus` action for slots that have a
/// live HWND, so a binding left over from a client that isn't running can
/// never collide with anything. Cycle targets always count — they're pushed
/// to the hook regardless of how many clients are up.
pub(crate) fn compute_conflicts(
    bindings: &HashMap<BindingTarget, Trigger>,
    live_slots: &[&str],
) -> HashSet<Trigger> {
    // One key for both modes is allowed: it goes by the game in front.
    let shared_modes = bindings.get(&BindingTarget::MoveMode);
    let mut counts: HashMap<Trigger, u32> = HashMap::new();
    for (target, t) in bindings {
        if *target == BindingTarget::QuestMode && shared_modes == Some(t) {
            continue;
        }
        if let BindingTarget::Account(slot) = target
            && !live_slots.contains(&slot.as_str())
        {
            continue;
        }
        *counts.entry(*t).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .filter(|(_, c)| *c > 1)
        .map(|(t, _)| t)
        .collect()
}

/// The running accounts as listed and cycled: Dofus 3 first, then Rétro, each
/// group in the user's order.
pub(crate) fn grouped<'a>(order: &[SlotKey], clients: &'a Clients) -> Vec<&'a DetectedWindow> {
    let mut accounts: Vec<&DetectedWindow> = order
        .iter()
        .filter_map(|slot| clients.accounts.iter().find(|w| &w.slot_key == slot))
        .collect();
    accounts.sort_by_key(|w| w.game);
    accounts
}

/// The windows the cycle goes through: the accounts in the user's order,
/// then the clients no character is selected on yet. A client that picks
/// one leaves the tail for its account's place.
fn cycle_windows(order: &[SlotKey], clients: &Clients) -> Vec<WindowId> {
    grouped(order, clients)
        .iter()
        .map(|w| w.hwnd)
        .chain(clients.logins.iter().copied())
        .collect()
}

/// Total order on BindingTarget for deterministic JSON serialization.
/// Account names alphabetical first, then CycleNext, then CyclePrev.
fn binding_target_sort_key(b: &BindingTarget) -> (u8, &str) {
    match b {
        BindingTarget::Account(s) => (0, s.as_str()),
        BindingTarget::CycleNext => (1, ""),
        BindingTarget::CyclePrev => (2, ""),
        BindingTarget::MoveMode => (3, ""),
        BindingTarget::Main => (4, ""),
        BindingTarget::ToggleOverlay => (5, ""),
        BindingTarget::QuestMode => (6, ""),
    }
}

/// Drops a user-supplied `title_regex` if it can't be compiled. Returns
/// `None` for invalid input so the caller falls back on the built-in
/// default and the next save persists `null` rather than a broken regex.
pub(crate) fn validate_title_regex(opt: Option<String>) -> Option<String> {
    let s = opt?;
    regex::Regex::new(&s).ok().map(|_| s)
}

/// Decode `assets::ICON_PNG` into a Context-owned texture for the About
/// modal. 128×128 is large enough to stay crisp on HiDPI when the modal
/// renders it at 56×56 logical pixels. Returns None if decoding fails —
/// the modal then just skips the icon row.
fn decode_about_icon(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(crate::assets::ICON_PNG).ok()?;
    let resized = img.resize_exact(128, 128, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    let color_image = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw());
    Some(ctx.load_texture("about-icon", color_image, ui::widgets::SMOOTH))
}

/// Decode every class avatar PNG once at boot, at its full size: mipmaps
/// keep it smooth when shrunk.
/// Failed decodes are silently skipped — the affected row falls back to
/// "no icon" rather than a placeholder, matching the project's fail-soft
/// stance. Key is the canonical lowercase filename stem (cf. `assets`).
fn decode_class_icons(
    ctx: &egui::Context,
) -> HashMap<&'static str, egui::TextureHandle> {
    let mut map = HashMap::new();
    for (name, bytes) in crate::assets::class_pngs() {
        let Ok(img) = image::load_from_memory(bytes) else { continue };
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        let color_image =
            egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw());
        let handle = ctx.load_texture(format!("class-{name}"), color_image, ui::widgets::SMOOTH);
        map.insert(*name, handle);
    }
    map
}

/// The translated class of a Retro head (`iop_f`).
pub fn class_label(head: &str) -> String {
    let class = head.split_once('_').map_or(head, |(class, _)| class);
    t!(format!("classes.{class}")).into_owned()
}

/// Class head for the overlay, which shows it up to 96 points: kept at its
/// full 128 px, with mipmaps for the small sizes. Decoded the first time a
/// client of that class shows in the overlay.
/// With its hues, for the colour behind it.
fn decode_overlay_icon(ctx: &egui::Context, name: &str) -> Option<(egui::TextureHandle, Vec<f32>)> {
    let (_, bytes) = crate::assets::class_pngs().find(|(n, _)| *n == name)?;
    let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    let color_image = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba.as_raw());
    let texture = ctx.load_texture(format!("overlay-class-{name}"), color_image, ui::widgets::SMOOTH);
    Some((texture, crate::tint::hues(rgba.as_raw())))
}

/// The window is never shorter.
const MIN_HEIGHT: f32 = 280.0;

/// Where the update stands, for its button.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UpdateStatus {
    /// No check ran this launch.
    Unknown,
    Checking,
    UpToDate,
    CheckFailed,
    Available,
    Installing,
    InstallFailed,
}

pub struct App {
    theme: Theme,
    lang: Lang,
    tray_rx: Receiver<TrayEvent>,
    tray: TrayController,
    visuals_applied: bool,
    windows: WindowsSnapshot,
    refresh_tx: Sender<()>,
    bindings: HashMap<BindingTarget, Trigger>,
    capture_state: Option<BindingTarget>,
    cycle_order: Vec<SlotKey>,
    /// Slot that the cycler cursor is currently on. Updated on manual focus
    /// clicks and on cycle commands.
    cycle_current: Option<SlotKey>,
    last_synced_state: SyncSnapshot,
    last_synced_height: f32,
    /// The button asked for the check under way: its answer is announced.
    update_to_say: bool,
    config_path: Option<PathBuf>,
    last_dirty_at: Option<Instant>,
    is_active: bool,
    last_status_count: usize,
    hooks: HookHandle,
    /// Cached result of `compute_conflicts`. Invalidated to None on every
    /// binding mutation *and* whenever the window snapshot changes (the set
    /// of live slots is an input); recomputed lazily on the next read.
    conflicts_cache: Option<HashSet<Trigger>>,
    /// User-overridden title regex from config, or `None` to use the
    /// built-in default. We persist whatever we loaded (round-trip stable).
    title_regex: Option<String>,
    /// Whether the settings modal is displayed. Owned by App so the dynamic
    /// height logic can reserve space for the overlay card.
    show_settings: bool,
    settings_tab: ui::settings::Tab,
    shortcuts_only_in_dofus: bool,
    /// The interface changes without transitions (`ui::motion`).
    no_animations: bool,
    /// Stops each mode once its game is closed.
    mode_watch: [movemode::GameWatch; 2],
    minimize_to_taskbar: bool,
    always_on_top: bool,
    main_window: Option<MainWindow>,
    /// Last known top-left corner of the main window (`platform::placement`).
    window_pos: Option<(i32, i32)>,
    /// Decoded once at boot. egui_extras is built without the PNG loader
    /// (only `svg`), so `Image::from_bytes("bytes://*.png", ...)` would
    /// render the red error placeholder. None on decode failure.
    about_icon: Option<egui::TextureHandle>,
    /// One texture per Dofus class, keyed by canonical filename stem
    /// (`"iop"`, `"feca"`, …). Decoded once at boot from `assets::CLASS_PNGS`.
    /// Looked up via `class_icon::class_filename(raw_class)`.
    class_icons: HashMap<&'static str, egui::TextureHandle>,
    /// Each game's logo, read from its running executable on first sight.
    game_icons: HashMap<Game, egui::TextureHandle>,
    /// Where the Dofus Rétro client was last seen (`StoredConfig::retro_exe`).
    retro_exe: Option<String>,
    /// The same for Dofus 3.
    unity_exe: Option<String>,
    /// The logos of the clients not running were looked for.
    logos_tried: bool,
    maximize_retro: bool,
    /// Dofus Rétro windows already maximized, or seen with the option off, and
    /// whether a character was connected then.
    maximized: HashSet<(WindowId, bool)>,
    overlay_enabled: bool,
    overlay_layout: Layout,
    overlay_display: Display,
    overlay_visibility: overlay::Visibility,
    /// Side of one head, in points.
    overlay_head: f32,
    /// Top-left corner of the overlay, in `platform::overlay` coordinates.
    overlay_pos: Option<(i32, i32)>,
    /// State shared with the overlay renderer: the egui viewports
    /// (`ui::overlay`) or the backend's native bar (`platform::overlay`).
    overlay: overlay::Shared,
    overlay_gate: overlay::ShowGate,
    /// Whether the overlay exists: its viewports were registered on the
    /// last pass (egui), or the native bar was driven.
    overlay_registered: bool,
    /// Visibility last sent to the bar.
    overlay_shown: bool,
    /// Since when the bar has been fading out, before its window goes.
    overlay_leaving: Option<Instant>,
    /// What the slots were last built from: every known character, then
    /// the running ones in order, then the main one. Rebuilt only when it
    /// changes.
    overlay_slots_from: (Vec<SlotKey>, Vec<OverlaySlotSource>, Option<SlotKey>),
    /// Full-size class heads, decoded on first use (`decode_overlay_icon`).
    /// egui renderer only: a native one draws `assets::CLASS_PNGS` itself.
    overlay_icons: HashMap<&'static str, (egui::TextureHandle, Vec<f32>)>,
    /// Startup check for a newer release, never on without the user's yes.
    update_check: bool,
    /// The one-time question about `update_check` is on screen: the config
    /// had no answer yet.
    update_prompt: bool,
    /// False while the first-launch card (`ui::welcome`) is on screen.
    welcome_seen: bool,
    /// False while the "What's new?" card (`ui::news`) is to be read.
    news_seen: bool,
    tray_prompt_seen: bool,
    /// The offer to hide in the notification area is on screen.
    tray_prompt: bool,
    indicator: movemode::Placement,
    /// Character the last mount toast names.
    mount_name: String,
    /// Answer of the check running in the background.
    update_rx: Option<Receiver<Result<Option<Release>, ()>>>,
    /// A check was started this launch: one per launch, whatever the
    /// option does meanwhile.
    update_started: bool,
    /// Newer release the check found, shown while the option is on.
    update_found: Option<Release>,
    /// The user clicked "check for updates" this launch.
    update_asked: bool,
    /// Answer of the last check: None while none has come back.
    update_failed: Option<bool>,
    install_rx: Option<Receiver<Option<PathBuf>>>,
    install_failed: bool,
    /// Share of the new exe downloaded so far.
    install_percent: Arc<AtomicU8>,
    /// Banner closed by the user, until the next launch.
    update_dismissed: bool,
    /// Autofocus and auto-accept choices, mirrored into `notify`.
    autofocus: notify::Prefs,
    notify: Arc<notify::Shared>,
    /// Activates KrosmOrganizer as soon as it starts.
    activate_on_launch: bool,
    shorten_titles: bool,
    /// Head chosen for each Dofus Rétro character, by name.
    retro_icons: BTreeMap<String, String>,
    overlay_colors: BTreeMap<String, String>,
    /// Indicator and delay of each mode, in `Mode::ALL` order.
    mode_overlay: [bool; 2],
    mode_delay_ms: [u32; 2],
    /// Name of the character the main shortcut brings forward. Kept while that
    /// character is not connected.
    main_character: Option<SlotKey>,
    /// The launch activation is still to be done, on the first `logic` pass.
    launch_pending: bool,
    /// The taskbar buttons no longer match `cycle_order`.
    taskbar_stale: bool,
    /// The order last given to the taskbar.
    taskbar_order: Vec<WindowId>,
    /// Until when the "order applied" note stays on screen.
    toast: Option<(Toast, Instant)>,
    autostart: bool,
    /// Passes left before hiding, for a start in the background: eframe shows
    /// the window after its first frame, so hiding at once would not hold.
    hide_after: Option<u8>,
    /// Interface scale, in percent.
    ui_scale: u32,
    /// When the last resize was asked, and how often for the same height.
    resize_asked_at: f64,
    resize_tries: u8,
    /// The content is taller than the screen.
    list_scrolls: bool,
    /// Height of the main screen's content, measured by the last pass.
    content_height: f32,
    last_synced_zoom: f32,
}

/// Every setting, with the value a missing one takes.
struct Settings {
    theme: Theme,
    lang: Lang,
    bindings: HashMap<BindingTarget, Trigger>,
    cycle_order: Vec<SlotKey>,
    title_regex: Option<String>,
    shortcuts_only_in_dofus: bool,
    no_animations: bool,
    minimize_to_taskbar: bool,
    always_on_top: bool,
    window_pos: Option<(i32, i32)>,
    overlay_enabled: bool,
    overlay_layout: Layout,
    overlay_display: Display,
    overlay_visibility: overlay::Visibility,
    overlay_head: f32,
    overlay_pos: Option<(i32, i32)>,
    update_prompt: bool,
    update_check: bool,
    welcome_seen: bool,
    tray_prompt_seen: bool,
    indicator: movemode::Placement,
    autofocus: notify::Prefs,
    activate_on_launch: bool,
    ui_scale: u32,
    shorten_titles: bool,
    retro_icons: BTreeMap<String, String>,
    overlay_colors: BTreeMap<String, String>,
    retro_exe: Option<String>,
    unity_exe: Option<String>,
    maximize_retro: bool,
    /// Indicator and delay of each mode, in `Mode::ALL` order.
    mode_overlay: [bool; 2],
    mode_delay_ms: [u32; 2],
    main_character: Option<SlotKey>,
}

impl Settings {
    fn from_stored(stored: Option<StoredConfig>) -> Self {
        let shortcuts_only_in_dofus = stored.as_ref().is_none_or(|c| c.shortcuts_only_in_dofus);
        let no_animations = stored.as_ref().is_some_and(|c| c.no_animations);
        let minimize_to_taskbar = stored.as_ref().is_some_and(|c| !c.hide_to_tray);
        let always_on_top = stored.as_ref().is_some_and(|c| c.always_on_top);
        let window_pos = stored.as_ref().and_then(|c| c.window_pos);
        let overlay_enabled = stored.as_ref().is_none_or(|c| c.overlay_enabled);
        let overlay_layout = stored.as_ref().map_or_else(Layout::default, |c| c.overlay_layout);
        let overlay_display = stored.as_ref().map_or_else(Display::default, |c| c.overlay_display);
        let overlay_visibility =
            stored.as_ref().map_or_else(overlay::Visibility::default, |c| c.overlay_visibility);
        let overlay_head = stored.as_ref().map_or(overlay::HEAD_DEFAULT, |c| {
            c.overlay_head_size.clamp(overlay::HEAD_MIN, overlay::HEAD_MAX)
        });
        let overlay_pos = stored.as_ref().and_then(|c| c.overlay_pos);
        let update_prompt = stored.as_ref().is_none_or(|c| c.update_check.is_none());
        let update_check = stored.as_ref().and_then(|c| c.update_check).unwrap_or(false);
        let welcome_seen = stored.as_ref().is_some_and(|c| c.welcome_seen);
        let tray_prompt_seen = stored.as_ref().is_some_and(|c| c.tray_prompt_seen);
        let indicator = stored.as_ref().map_or_else(movemode::Placement::default, |c| {
            movemode::Placement {
                corner: c.indicator_pos,
                scale: movemode::valid_scale(c.indicator_scale),
            }
        });
        let autofocus = stored.as_ref().map(|c| c.autofocus.clone()).unwrap_or_default();
        let activate_on_launch = stored.as_ref().is_none_or(|c| c.activate_on_launch);
        let ui_scale = stored.as_ref().map_or(125, |c| config::valid_ui_scale(c.ui_scale));
        let shorten_titles = stored.as_ref().is_none_or(|c| c.shorten_titles);
        let retro_icons = stored.as_ref().map(|c| c.retro_icons.clone()).unwrap_or_default();
        let overlay_colors = stored.as_ref().map(|c| c.overlay_colors.clone()).unwrap_or_default();
        let retro_exe = stored.as_ref().and_then(|c| c.retro_exe.clone());
        let maximize_retro = stored.as_ref().is_none_or(|c| c.maximize_retro);
        let mode_overlay =
            stored.as_ref().map_or([true; 2], |c| [c.move_overlay, c.quest_overlay]);
        let mode_delay_ms = stored.as_ref().map_or([movemode::DELAY_DEFAULT; 2], |c| {
            [c.move_delay_ms, c.quest_delay_ms].map(movemode::valid_delay)
        });
        let main_character = stored.as_ref().and_then(|c| c.main_character.clone());
        let main_key = stored.as_ref().and_then(|c| c.main_key);
        let overlay_key = stored.as_ref().and_then(|c| c.overlay_key);
        let quest_key = stored.as_ref().and_then(|c| c.quest_key);
        let unity_exe = stored.as_ref().and_then(|c| c.unity_exe.clone());
        let (theme, lang, mut bindings, cycle_order, title_regex) = match stored {
            Some(cfg) => (
                cfg.theme,
                cfg.lang,
                cfg.bindings.into_iter().collect::<HashMap<_, _>>(),
                cfg.cycle_order,
                // Drop a regex that won't compile so the watcher can't panic
                // at startup. The user's broken value is replaced by None in
                // memory; the next save flushes `null` to disk.
                validate_title_regex(cfg.title_regex),
            ),
            None => (
                Theme::Dark,
                platform::detect_system_lang(),
                HashMap::new(),
                Vec::new(),
                None,
            ),
        };
        if let Some(key) = main_key {
            bindings.insert(BindingTarget::Main, key);
        }
        if let Some(key) = overlay_key {
            bindings.insert(BindingTarget::ToggleOverlay, key);
        }
        if let Some(key) = quest_key {
            bindings.insert(BindingTarget::QuestMode, key);
        }
        Self { theme, lang, bindings, cycle_order, title_regex, shortcuts_only_in_dofus, minimize_to_taskbar, always_on_top, window_pos, overlay_enabled, overlay_layout, overlay_display, overlay_visibility, overlay_head, overlay_pos, update_prompt, update_check, welcome_seen, tray_prompt_seen, indicator, autofocus, activate_on_launch, ui_scale, no_animations, shorten_titles, retro_icons, overlay_colors, retro_exe, unity_exe, maximize_retro, mode_overlay, mode_delay_ms, main_character }
    }
}

/// What an overlay slot is built from: account, window, class, head, shortcut.
type OverlaySlotSource = (SlotKey, WindowId, Game, Option<String>, Option<&'static str>, Option<Trigger>);

#[derive(Default, PartialEq, Eq)]
struct SyncSnapshot {
    accounts: Vec<(SlotKey, WindowId)>,
    cycle_hwnds: Vec<WindowId>,
}


impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        instance: single_instance::SingleInstanceGuard,
    ) -> Self {
        let main_window = cc
            .window_handle()
            .ok()
            .and_then(|h| MainWindow::from_raw_handle(h.as_raw()));
        if let Some(window) = main_window {
            platform::register_main_window(window);
        }

        egui_extras::install_image_loaders(&cc.egui_ctx);
        let about_icon = decode_about_icon(&cc.egui_ctx);
        let class_icons = decode_class_icons(&cc.egui_ctx);

        // Load persisted config if any (silently falls back to defaults).
        let config_path = config::default_path();
        let stored = config_path.as_ref().and_then(|p| config::load(p));
        let first_launch = stored.is_none();
        // Nothing is new to someone who has just met the program.
        let news_seen = stored.as_ref().is_none_or(|c| c.news_seen == ui::news::VERSION);
        let Settings { theme, lang, bindings, cycle_order, title_regex, shortcuts_only_in_dofus, minimize_to_taskbar, always_on_top, window_pos, overlay_enabled, overlay_layout, overlay_display, overlay_visibility, overlay_head, overlay_pos, update_prompt, update_check, welcome_seen, tray_prompt_seen, indicator, autofocus, activate_on_launch, ui_scale, no_animations, shorten_titles, retro_icons, overlay_colors, retro_exe, unity_exe, maximize_retro, mode_overlay, mode_delay_ms, main_character } = Settings::from_stored(stored);
        cc.egui_ctx.add_plugin(ui::shadow::TextShadow);
        for mode in Mode::ALL {
            movemode::set_show_indicator(mode, mode_overlay[mode as usize]);
            movemode::set_delay(mode, mode_delay_ms[mode as usize]);
        }
        movemode::set_placement(indicator);
        movemode::init(cc.egui_ctx.clone());
        overlay::init_toggle(cc.egui_ctx.clone());
        // Before the watcher starts: its first scan already applies it.
        platform::set_short_titles(shorten_titles);
        theme::install_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_zoom_factor(config::zoom(ui_scale));
        if always_on_top {
            cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                egui::WindowLevel::AlwaysOnTop,
            ));
        }
        if let (Some(window), Some(pos)) = (main_window, window_pos) {
            platform::placement::restore(window, pos);
        }

        i18n::set_lang(lang);

        let (tray_tx, tray_rx) = channel();
        let tray = tray::install(cc.egui_ctx.clone(), tray_tx.clone())
            .expect("failed to install tray icon");

        let waiter_ctx = cc.egui_ctx.clone();
        let waiter_tx = tray_tx;
        single_instance::spawn_waiter(instance, move || {
            platform::show_main_window();
            let _ = waiter_tx.send(TrayEvent::ShowRequested);
            waiter_ctx.request_repaint();
        });

        let windows: WindowsSnapshot = Arc::new(ArcSwap::from_pointee(Clients::default()));
        let regex_src = title_regex
            .clone()
            .unwrap_or_else(|| DEFAULT_TITLE_REGEX.to_string());
        let (refresh_tx, refresh_rx) = channel();
        platform::spawn_watcher(windows.clone(), cc.egui_ctx.clone(), regex_src, refresh_rx);

        let notify = Arc::new(notify::Shared::default());
        notify.set_prefs(autofocus.clone());
        let file = Self::turn_sound_file(config_path.as_ref());
        crate::turn::set_own_sound(file.filter(|_| autofocus.turn_own_sound));
        platform::spawn_notifications(notify.clone(), windows.clone(), cc.egui_ctx.clone());

        let hooks = crate::hooks::install(shortcuts_only_in_dofus);

        Self {
            theme,
            lang,
            tray_rx,
            tray,
            visuals_applied: false,
            windows,
            refresh_tx,
            bindings,
            capture_state: None,
            cycle_order,
            cycle_current: None,
            last_synced_state: SyncSnapshot::default(),
            last_synced_height: 0.0,
            update_to_say: false,
            config_path,
            // Asked once: the question counts as answered "no" from the
            // moment it shows, even if the user quits without a click.
            last_dirty_at: (first_launch || update_prompt).then(Instant::now),
            is_active: false,
            last_status_count: usize::MAX, // forces an initial set_status push
            hooks,
            conflicts_cache: None,
            title_regex,
            show_settings: false,
            settings_tab: ui::settings::Tab::Options,
            shortcuts_only_in_dofus,
            no_animations,
            minimize_to_taskbar,
            always_on_top,
            main_window,
            window_pos,
            about_icon,
            class_icons,
            game_icons: HashMap::new(),
            retro_exe,
            unity_exe,
            logos_tried: false,
            maximize_retro,
            maximized: HashSet::new(),
            overlay_enabled,
            overlay_layout,
            overlay_display,
            overlay_visibility,
            overlay_head,
            overlay_pos,
            overlay: overlay::Shared::default(),
            overlay_gate: overlay::ShowGate::default(),
            overlay_registered: false,
            overlay_shown: false,
            overlay_leaving: None,
            overlay_slots_from: Default::default(),
            overlay_icons: HashMap::new(),
            update_prompt,
            update_check,
            welcome_seen,
            news_seen,
            tray_prompt_seen,
            tray_prompt: false,
            indicator,
            mount_name: String::new(),
            update_rx: None,
            update_started: false,
            update_found: None,
            update_asked: false,
            update_failed: None,
            install_rx: None,
            install_failed: false,
            install_percent: Arc::default(),
            update_dismissed: false,
            autofocus,
            notify,
            activate_on_launch,
            shorten_titles,
            retro_icons,
            overlay_colors,
            mode_overlay,
            mode_delay_ms,
            mode_watch: Default::default(),
            main_character,
            launch_pending: activate_on_launch,
            taskbar_stale: false,
            taskbar_order: Vec::new(),
            toast: None,
            autostart: {
                let on = first_launch || platform::autostart();
                // The program may have moved since the option was ticked.
                if on {
                    platform::set_autostart(true);
                }
                on
            },
            hide_after: std::env::args().any(|a| a == crate::BACKGROUND_ARG).then_some(3),
            ui_scale,
            resize_asked_at: 0.0,
            resize_tries: 0,
            list_scrolls: false,
            content_height: 0.0,
            last_synced_zoom: 0.0,
        }
    }

    pub fn class_icon(&self, name: &str) -> Option<&egui::TextureHandle> {
        self.class_icons.get(name)
    }

    /// The head of the client `w`: read in the title for Dofus 3, chosen by
    /// the user for Dofus Rétro.
    pub fn head_name(&self, w: &DetectedWindow) -> Option<&'static str> {
        match w.game {
            Game::Unity => w.class.as_deref().and_then(crate::class_icon::class_filename),
            Game::Retro => self.retro_icons.get(&w.slot_key).and_then(|stem| crate::assets::retro_head(stem)),
        }
    }

    pub fn set_retro_icon(&mut self, name: SlotKey, head: Option<&'static str>) {
        let changed = match head {
            Some(head) => self.retro_icons.insert(name, head.to_string()).as_deref() != Some(head),
            None => self.retro_icons.remove(&name).is_some(),
        };
        if changed {
            self.mark_dirty();
        }
    }

    pub fn game_icon(&self, game: Game) -> Option<&egui::TextureHandle> {
        self.game_icons.get(&game)
    }

    fn load_game_icons(&mut self, ctx: &egui::Context) {
        let snap = self.windows.load();
        for w in &snap.accounts {
            if !self.game_icons.contains_key(&w.game)
                && let Some(path) = platform::window_exe_path(w.hwnd)
                && let Some(icon) = platform::exe_icon(&path)
            {
                self.add_game_icon(ctx, w.game, icon);
                let known = match w.game {
                    Game::Retro => &mut self.retro_exe,
                    Game::Unity => &mut self.unity_exe,
                };
                if known.as_ref() != Some(&path) {
                    *known = Some(path);
                    self.mark_dirty();
                }
            }
        }
        // A client is closed: its logo from where it was last.
        if !std::mem::replace(&mut self.logos_tried, true) {
            let seen = [(Game::Retro, &self.retro_exe), (Game::Unity, &self.unity_exe)];
            let found: Vec<(Game, (usize, Vec<u8>))> = seen
                .into_iter()
                .filter(|(game, _)| !self.game_icons.contains_key(game))
                .filter_map(|(game, path)| Some((game, platform::exe_icon(path.as_deref()?)?)))
                .collect();
            for (game, icon) in found {
                self.add_game_icon(ctx, game, icon);
            }
        }
    }

    fn add_game_icon(&mut self, ctx: &egui::Context, game: Game, (size, rgba): (usize, Vec<u8>)) {
        let image = egui::ColorImage::from_rgba_unmultiplied([size, size], &rgba);
        let tex = ctx.load_texture(format!("game-{game:?}"), image, ui::widgets::SMOOTH);
        self.game_icons.insert(game, tex);
    }

    pub fn maximize_retro(&self) -> bool {
        self.maximize_retro
    }

    pub fn set_maximize_retro(&mut self, on: bool) {
        if self.maximize_retro != on {
            self.maximize_retro = on;
            self.mark_dirty();
        }
    }

    /// Each Dofus Rétro window is maximized when it appears, on its login
    /// screen already, and once more when a character is connected.
    fn maximize_new_windows(&mut self) {
        let snap = self.windows.load();
        let logins = snap.retro_logins.iter().map(|&w| (w, false));
        let accounts = snap.accounts.iter().filter(|w| w.game == Game::Retro).map(|w| (w.hwnd, true));
        let new: Vec<WindowId> = logins
            .chain(accounts)
            .filter(|seen| self.maximized.insert(*seen))
            .map(|(w, _)| w)
            .collect();
        if self.maximize_retro && !new.is_empty() {
            platform::maximize_windows(new);
        }
    }

    pub fn theme(&self) -> Theme {
        self.theme
    }

    pub fn is_active(&self) -> bool {
        self.is_active
    }

    pub fn is_settings_open(&self) -> bool {
        self.show_settings
    }

    /// Opens on the Options tab: the gear is first a settings button.
    pub fn open_settings(&mut self) {
        self.show_settings = true;
        self.settings_tab = ui::settings::Tab::Options;
    }

    pub fn close_settings(&mut self) {
        self.show_settings = false;
    }

    pub fn settings_tab(&self) -> ui::settings::Tab {
        self.settings_tab
    }

    pub fn set_settings_tab(&mut self, tab: ui::settings::Tab) {
        self.settings_tab = tab;
    }

    pub fn shortcuts_only_in_dofus(&self) -> bool {
        self.shortcuts_only_in_dofus
    }

    pub fn set_shortcuts_only_in_dofus(&mut self, on: bool) {
        if self.shortcuts_only_in_dofus != on {
            self.shortcuts_only_in_dofus = on;
            self.hooks.set_dofus_only(on);
            self.mark_dirty();
        }
    }

    pub fn minimize_to_taskbar(&self) -> bool {
        self.minimize_to_taskbar
    }

    pub fn set_minimize_to_taskbar(&mut self, on: bool) {
        if self.minimize_to_taskbar != on {
            self.minimize_to_taskbar = on;
            self.mark_dirty();
        }
    }

    pub fn always_on_top(&self) -> bool {
        self.always_on_top
    }

    /// Applied right away, no restart needed.
    pub fn set_always_on_top(&mut self, ctx: &egui::Context, on: bool) {
        if self.always_on_top != on {
            self.always_on_top = on;
            let level = if on {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
            self.mark_dirty();
        }
    }

    pub fn autofocus(&self) -> &notify::Prefs {
        &self.autofocus
    }

    pub fn notify(&self) -> &notify::Shared {
        &self.notify
    }

    /// Lets notifications bring windows forward only while they are acted
    /// on. Lifting the protection works from a click in KrosmOrganizer,
    /// which is what leads here.
    fn sync_foreground_lock(&self) {
        if self.is_active && self.autofocus.listening() {
            platform::unlock_foreground();
        } else {
            platform::restore_foreground_lock();
        }
    }

    pub fn animations(&self) -> bool {
        !self.no_animations
    }

    pub fn set_animations(&mut self, on: bool) {
        if self.no_animations == on {
            self.no_animations = !on;
            self.mark_dirty();
        }
    }

    /// Applied right away, from a click in the settings card.
    pub fn set_autofocus(&mut self, prefs: notify::Prefs) {
        if self.autofocus != prefs {
            self.notify.set_prefs(prefs.clone());
            self.autofocus = prefs;
            let file = Self::turn_sound_file(self.config_path.as_ref());
            crate::turn::set_own_sound(file.filter(|_| self.autofocus.turn_own_sound));
            self.sync_foreground_lock();
            self.mark_dirty();
        }
    }

    /// Where the player's own turn sound is kept: beside the settings.
    fn turn_sound_file(config_path: Option<&PathBuf>) -> Option<PathBuf> {
        Some(config_path?.with_file_name(crate::turn::OWN_FILE))
    }

    /// Copies a sound the user picks beside the settings, and plays it.
    pub fn pick_turn_sound(&mut self) {
        let Some(picked) = platform::pick_sound() else { return };
        let copied = Self::turn_sound_file(self.config_path.as_ref()).is_some_and(|file| {
            std::fs::read(&picked).is_ok_and(|sound| {
                crate::turn::is_sound(&sound)
                    && file.parent().is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
                    && std::fs::write(&file, sound).is_ok()
            })
        });
        if !copied {
            self.show_toast(Toast::SoundFailed);
            return;
        }
        let prefs = notify::Prefs { turn_sound: true, turn_own_sound: true, ..self.autofocus.clone() };
        self.set_autofocus(prefs);
        self.play_turn_sound();
    }

    pub fn play_turn_sound(&self) {
        platform::try_turn(None, false, self.autofocus.turn_chime());
    }

    /// Shows the "your turn" banner as it will be: over the first Rétro
    /// client, or on the screen when none runs.
    pub fn try_turn(&self, prefs: &notify::Prefs) {
        let accounts = &self.windows.load().accounts;
        let client = accounts.iter().find(|w| w.game == Game::Retro).map(|w| w.hwnd);
        platform::try_turn(client, prefs.turn_banner, prefs.turn_chime());
    }

    pub fn welcome_open(&self) -> bool {
        !self.welcome_seen
    }

    pub fn close_welcome(&mut self) {
        self.welcome_seen = true;
        self.mark_dirty();
    }

    /// After the welcome card, for those who see both.
    pub fn news_open(&self) -> bool {
        !self.news_seen && !self.welcome_open()
    }

    /// Asked after the other two cards, never over them.
    pub fn update_prompt_open(&self) -> bool {
        self.update_prompt && !self.welcome_open() && !self.news_open()
    }

    pub fn answer_update_prompt(&mut self, ctx: &egui::Context, check: bool) {
        self.update_prompt = false;
        self.set_update_check(ctx, check);
    }

    pub fn close_news(&mut self) {
        self.news_seen = true;
        self.mark_dirty();
    }

    pub fn update_check(&self) -> bool {
        self.update_check
    }

    /// Turned on, the check runs at once (`poll_update_check`) unless one
    /// already ran this launch. Turned off, the banner goes; a check still
    /// running finishes, its answer kept for a change of mind.
    pub fn set_update_check(&mut self, ctx: &egui::Context, on: bool) {
        self.update_check = on;
        self.mark_dirty();
        ctx.request_repaint();
    }

    /// Newer release to announce: found, asked for, banner not closed.
    pub fn update_available(&self) -> Option<Release> {
        self.update_found
            .filter(|_| (self.update_check || self.update_asked) && !self.update_dismissed)
    }

    /// Hides the banner until the next launch.
    pub fn dismiss_update(&mut self) {
        self.update_dismissed = true;
    }

    /// The "check for updates" button.
    pub fn check_for_update(&mut self, ctx: &egui::Context) {
        self.update_asked = true;
        self.update_dismissed = false;
        self.update_started = true;
        self.update_failed = None;
        self.update_to_say = true;
        self.update_rx = Some(update::spawn_check(ctx.clone()));
    }

    pub fn update_status(&self) -> UpdateStatus {
        if self.install_rx.is_some() {
            UpdateStatus::Installing
        } else if self.install_failed {
            UpdateStatus::InstallFailed
        } else if self.update_rx.is_some() {
            UpdateStatus::Checking
        } else if self.update_found.is_some() {
            UpdateStatus::Available
        } else {
            match self.update_failed {
                None => UpdateStatus::Unknown,
                Some(true) => UpdateStatus::CheckFailed,
                Some(false) => UpdateStatus::UpToDate,
            }
        }
    }

    /// The release found, whether or not its banner was closed.
    pub fn update_found(&self) -> Option<Release> {
        self.update_found
    }

    /// 0 to 100 while installing.
    pub fn install_percent(&self) -> u8 {
        self.install_percent.load(Ordering::Relaxed)
    }

    /// The "update" button. A release with no checksum can't be verified:
    /// its page opens instead.
    pub fn install_update(&mut self, ctx: &egui::Context) {
        let Some(release) = self.update_found else { return };
        if release.sha256.is_none() {
            let _ = webbrowser::open(&release.version.release_page());
        } else if self.install_rx.is_none() {
            self.install_failed = false;
            self.install_percent.store(0, Ordering::Relaxed);
            let percent = self.install_percent.clone();
            self.install_rx = Some(update::spawn_install(ctx.clone(), release, percent));
        }
    }

    /// Starts the launch's check once allowed, then collects the answers.
    /// From `logic`: the worker's repaint wakes it even while the window is
    /// hidden.
    fn poll_update_check(&mut self, ctx: &egui::Context) {
        if self.update_check && !self.update_started {
            self.update_started = true;
            self.update_rx = Some(update::spawn_check(ctx.clone()));
        }
        if let Some(rx) = &self.update_rx {
            match rx.try_recv() {
                Ok(answer) => {
                    self.update_failed = Some(answer.is_err());
                    if let Ok(found) = answer {
                        self.update_found = found;
                    }
                    self.update_rx = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.update_failed = Some(true);
                    self.update_rx = None;
                }
                Err(TryRecvError::Empty) => {}
            }
            if self.update_rx.is_none() && std::mem::take(&mut self.update_to_say) {
                self.show_toast(match (self.update_failed, self.update_found) {
                    (Some(true), _) => Toast::CheckFailed,
                    (_, Some(release)) => Toast::UpdateFound(release.version),
                    _ => Toast::UpToDate,
                });
            }
        }
        if let Some(rx) = &self.install_rx {
            match rx.try_recv() {
                Ok(Some(exe)) => {
                    self.install_rx = None;
                    let _ = crate::RELAUNCH.set(exe);
                    self.request_close(ctx);
                }
                Ok(None) | Err(TryRecvError::Disconnected) => {
                    self.install_rx = None;
                    self.install_failed = true;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    /// Parent of the persisted config file, used by the settings modal to
    /// open the directory in Explorer or the Finder. None when no usable
    /// config dir could be detected.
    pub fn config_dir(&self) -> Option<&std::path::Path> {
        self.config_path.as_ref().and_then(|p| p.parent())
    }

    pub fn about_icon(&self) -> Option<&egui::TextureHandle> {
        self.about_icon.as_ref()
    }

    pub fn overlay_enabled(&self) -> bool {
        self.overlay_enabled
    }

    pub fn set_overlay_enabled(&mut self, on: bool) {
        if self.overlay_enabled != on {
            self.overlay_enabled = on;
            self.mark_dirty();
        }
    }

    pub fn overlay_layout(&self) -> Layout {
        self.overlay_layout
    }

    pub fn set_overlay_layout(&mut self, layout: Layout) {
        if self.overlay_layout != layout {
            self.overlay_layout = layout;
            self.mark_dirty();
        }
    }

    pub fn overlay_display(&self) -> Display {
        self.overlay_display
    }

    pub fn set_overlay_display(&mut self, display: Display) {
        if self.overlay_display != display {
            self.overlay_display = display;
            self.mark_dirty();
        }
    }

    pub fn overlay_visibility(&self) -> overlay::Visibility {
        self.overlay_visibility
    }

    pub fn set_overlay_visibility(&mut self, visibility: overlay::Visibility) {
        if self.overlay_visibility != visibility {
            self.overlay_visibility = visibility;
            self.mark_dirty();
        }
    }

    pub fn request_activate(&mut self, ctx: &egui::Context) {
        self.switch(true);
        if self.activate_puts_away() {
            self.put_away(ctx);
        } else if !self.tray_prompt_seen {
            // Offered once, at the first activation.
            self.tray_prompt = true;
        }
    }

    pub fn tray_prompt_open(&self) -> bool {
        self.tray_prompt
            && !self.welcome_open()
            && !self.news_open()
            && !self.update_prompt_open()
    }

    /// Yes switches the option on and puts the window away at once, as
    /// "Activate" will from now on.
    pub fn answer_tray_prompt(&mut self, ctx: &egui::Context, accept: bool) {
        self.tray_prompt = false;
        self.tray_prompt_seen = true;
        self.mark_dirty();
        if accept {
            self.set_minimize_to_taskbar(false);
            if self.is_active {
                self.put_away(ctx);
            }
        }
    }

    /// Whether activating also takes the window off screen: on Windows only
    /// for those who asked for the notification area.
    pub fn activate_puts_away(&self) -> bool {
        !self.minimize_to_taskbar
    }

    /// Takes the window off screen the way the user chose: minimized to the
    /// taskbar, or hidden in the system tray.
    fn put_away(&self, ctx: &egui::Context) {
        if self.minimize_to_taskbar {
            platform::minimize_main_window(ctx);
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    /// Brings the window back, whichever way it was put away.
    fn bring_back(ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    pub fn request_deactivate(&mut self) {
        self.switch(false);
    }

    /// What the user asks for, confirmed on screen.
    fn switch(&mut self, active: bool) {
        if self.is_active == active {
            return;
        }
        self.set_active(active);
        let label = if active { t!("main.enabled") } else { t!("main.disabled") };
        platform::confirm(active, label.into_owned());
    }

    fn set_active(&mut self, active: bool) {
        if self.is_active == active {
            return;
        }
        self.is_active = active;
        self.hooks.set_enabled(active);
        if !active {
            movemode::stop_all();
        }
        self.notify.set_active(active);
        self.sync_foreground_lock();
        self.tray.set_active(active);
        self.update_tray_status(true);
    }

    fn update_tray_status(&mut self, force: bool) {
        let count = self.windows.load().accounts.len();
        if !force && count == self.last_status_count {
            return;
        }
        self.last_status_count = count;
        self.tray.set_status(self.is_active, count);
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub fn set_lang(&mut self, l: Lang) {
        if self.lang != l {
            self.lang = l;
            i18n::set_lang(l);
            // `relocalize` rebuilds the status label from its cached
            // (active, count) so the new locale shows up immediately.
            self.tray.relocalize();
            self.mark_dirty();
        }
    }

    pub fn set_theme(&mut self, theme: Theme) {
        if self.theme != theme {
            self.theme = theme;
            self.visuals_applied = false;
            self.mark_dirty();
        }
    }

    pub fn windows_snapshot(&self) -> WindowsSnapshot {
        self.windows.clone()
    }

    pub fn cycle_order(&self) -> &[SlotKey] {
        &self.cycle_order
    }

    /// The button: says so, the list often looking the same after.
    pub fn refresh_list(&mut self) {
        self.request_refresh();
        self.show_toast(Toast::Refreshed);
    }

    pub fn request_refresh(&self) {
        let _ = self.refresh_tx.send(());
    }

    /// Reorders the taskbar buttons of the live accounts to match
    /// `cycle_order`, on a background thread. A change made while a reorder
    /// runs is applied once it ends: the repaint brings `logic` back here.
    fn sync_taskbar(&mut self, ctx: &egui::Context) {
        if !self.taskbar_stale || platform::taskbar::is_sorting() {
            return;
        }
        // The list reorders live while a row is dragged: the taskbar moves
        // once, when it is dropped, not at every row passed over.
        if ctx.input(|i| i.pointer.any_down()) {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        self.taskbar_stale = false;
        let snap = self.windows.load();
        let hwnds: Vec<WindowId> =
            grouped(&self.cycle_order, &snap).iter().map(|w| w.hwnd).collect();
        // Dropped back where it was: nothing to move.
        if hwnds == self.taskbar_order {
            return;
        }
        self.taskbar_order.clone_from(&hwnds);
        let ctx = ctx.clone();
        platform::taskbar::reorder(hwnds, move || ctx.request_repaint());
    }

    /// Records where the user left the window. Skipped while it is minimized
    /// or hidden, where Windows reports a parking spot.
    fn track_window_pos(&mut self) {
        let pos = self.main_window.and_then(platform::placement::position);
        if pos.is_some() && pos != self.window_pos {
            self.window_pos = pos;
            self.mark_dirty();
        }
    }

    pub fn request_minimize(&self, ctx: &egui::Context) {
        self.put_away(ctx);
    }

    /// The header's cross: hides by the clock for those who asked for it,
    /// quits otherwise.
    pub fn close_button(&self, ctx: &egui::Context) {
        if self.minimize_to_taskbar {
            self.request_close(ctx);
        } else {
            self.put_away(ctx);
        }
    }

    pub fn request_close(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub fn binding_for(&self, target: &BindingTarget) -> Option<Trigger> {
        self.bindings.get(target).copied()
    }

    pub fn binding_for_account(&self, slot: &str) -> Option<Trigger> {
        self.bindings
            .get(&BindingTarget::Account(slot.to_string()))
            .copied()
    }

    /// Set of triggers assigned to ≥ 2 wired BindingTargets. Used by the UI
    /// to highlight conflicting rows + render the banner. Cached — the
    /// expensive part is the HashMap counting, not the small final clone.
    /// Invalidated on binding mutations and on snapshot changes.
    pub fn conflicting_triggers(&mut self) -> HashSet<Trigger> {
        if self.conflicts_cache.is_none() {
            let snap = self.windows.load();
            let live: Vec<&str> = snap.accounts.iter().map(|w| w.slot_key.as_str()).collect();
            self.conflicts_cache = Some(compute_conflicts(&self.bindings, &live));
        }
        self.conflicts_cache.as_ref().unwrap().clone()
    }

    fn invalidate_conflicts_cache(&mut self) {
        self.conflicts_cache = None;
    }

    pub fn capture_state(&self) -> Option<&BindingTarget> {
        self.capture_state.as_ref()
    }

    pub fn bind_target(&mut self, target: BindingTarget) {
        self.capture_state = Some(target);
    }

    pub fn cancel_capture(&mut self) {
        self.capture_state = None;
    }

    pub fn commit_binding(&mut self, target: BindingTarget, trigger: Trigger) {
        self.bindings.insert(target, trigger);
        self.capture_state = None;
        self.invalidate_conflicts_cache();
        self.sync_state_to_hooks(true);
        self.mark_dirty();
    }

    pub fn clear_binding(&mut self, target: &BindingTarget) {
        if self.bindings.remove(target).is_some() {
            self.invalidate_conflicts_cache();
            self.sync_state_to_hooks(true);
            self.mark_dirty();
        }
    }

    /// Aligns the cycler cursor with the manually-focused account so a
    /// subsequent cycle_next/prev starts from there.
    pub fn main_character(&self) -> Option<&str> {
        self.main_character.as_deref()
    }

    pub fn set_main_character(&mut self, slot: Option<SlotKey>) {
        if self.main_character != slot {
            self.main_character = slot;
            self.sync_state_to_hooks(true);
            self.mark_dirty();
        }
    }

    pub fn set_cycle_current(&mut self, slot: SlotKey) {
        self.cycle_current = Some(slot);
        // Push only the cursor — bindings & hwnds didn't change.
        self.push_cycle_index_to_hooks();
    }

    /// Replaces the user-defined cycle order. Called by the drag&drop UI.
    /// The hook auto-remaps its cycle_index based on cycle_current_hwnd, so
    /// no explicit index push is needed here.
    pub fn apply_drag_drop(&mut self, new_order: Vec<SlotKey>) {
        self.cycle_order = new_order;
        self.sync_state_to_hooks(true);
        self.mark_dirty();
        self.taskbar_stale = platform::HAS_TASKBAR_SORT;
        self.show_toast(Toast::OrderApplied);
    }

    fn show_toast(&mut self, toast: Toast) {
        self.toast = Some((toast, Instant::now() + TOAST_DURATION));
    }

    pub fn autostart(&self) -> bool {
        self.autostart
    }

    pub fn set_autostart(&mut self, on: bool) {
        if platform::set_autostart(on) {
            self.autostart = on;
        }
    }

    /// One click, one Shift+D, to this client alone. The toast names what
    /// was sent, not the mount's state: the game is never read.
    pub fn send_mount(&mut self, window: WindowId, name: &str) {
        platform::send_mount_key(window, platform::foreground_window());
        self.mount_name = name.to_string();
        self.show_toast(Toast::MountSent);
    }

    pub fn mount_name(&self) -> &str {
        &self.mount_name
    }

    /// The main character's client, when it is an open Dofus 3 one: where the
    /// others are invited from.
    pub fn inviter(&self) -> Option<WindowId> {
        let windows = self.windows.load();
        let main = windows.accounts.iter().find(|w| Some(&w.slot_key) == self.main_character.as_ref())?;
        (main.game == Game::Unity).then_some(main.hwnd)
    }

    /// Copies the command that invites `name`, and brings the main character
    /// forward: the user pastes it there, nothing is typed for them.
    pub fn copy_invite(&mut self, name: &str) {
        let copied = platform::set_clipboard(&format!("/invite {name}"));
        self.show_toast(if copied { Toast::InviteCopied } else { Toast::CopyFailed });
        if copied && let (Some(window), Some(main)) = (self.inviter(), self.main_character.clone()) {
            platform::focus_window(window);
            self.set_cycle_current(main);
        }
    }

    pub fn toast(&self) -> Option<(Toast, Instant)> {
        self.toast
    }

    pub fn activate_on_launch(&self) -> bool {
        self.activate_on_launch
    }

    pub fn set_activate_on_launch(&mut self, on: bool) {
        if self.activate_on_launch != on {
            self.activate_on_launch = on;
            self.mark_dirty();
        }
    }

    pub fn shorten_titles(&self) -> bool {
        self.shorten_titles
    }

    pub fn set_shorten_titles(&mut self, on: bool) {
        if self.shorten_titles != on {
            self.shorten_titles = on;
            platform::set_short_titles(on);
            self.request_refresh();
            self.mark_dirty();
        }
    }

    pub fn mode_overlay(&self, mode: Mode) -> bool {
        self.mode_overlay[mode as usize]
    }

    pub fn set_mode_overlay(&mut self, mode: Mode, on: bool) {
        if self.mode_overlay(mode) != on {
            self.mode_overlay[mode as usize] = on;
            movemode::set_show_indicator(mode, on);
            self.mark_dirty();
        }
    }

    pub fn mode_delay_ms(&self, mode: Mode) -> u32 {
        self.mode_delay_ms[mode as usize]
    }

    pub fn set_mode_delay_ms(&mut self, mode: Mode, ms: u32) {
        let ms = movemode::valid_delay(ms);
        if self.mode_delay_ms(mode) != ms {
            self.mode_delay_ms[mode as usize] = ms;
            movemode::set_delay(mode, ms);
            self.mark_dirty();
        }
    }

    pub fn ui_scale(&self) -> u32 {
        self.ui_scale
    }

    pub fn set_ui_scale(&mut self, ctx: &egui::Context, percent: u32) {
        let percent = config::valid_ui_scale(percent);
        if self.ui_scale != percent {
            self.ui_scale = percent;
            ctx.set_zoom_factor(config::zoom(percent));
            self.mark_dirty();
        }
    }

    /// Whether the list is taller than the screen lets the window be.
    pub fn list_scrolls(&self) -> bool {
        self.list_scrolls
    }

    /// Height of the main screen's content, without the room left in it.
    pub fn content_height(&self) -> f32 {
        self.content_height
    }

    pub fn set_content_height(&mut self, ctx: &egui::Context, height: f32) {
        if (self.content_height - height).abs() > 0.5 {
            self.content_height = height;
            // The room left was worked out from the height before: what is under
            // the list would be seen too low, then come back.
            ctx.request_discard("another height");
            ctx.request_repaint();
        }
    }

    /// Asks every game client to quit, as its close button would.
    pub fn close_all(&mut self) {
        let snap = self.windows.load();
        let accounts = snap.accounts.iter().map(|w| w.hwnd);
        for window in accounts.chain(snap.logins.iter().copied()) {
            platform::close_window(window, false);
        }
    }

    fn push_cycle_index_to_hooks(&self) {
        let snap = self.windows.load();
        let live_order: Vec<&SlotKey> = grouped(&self.cycle_order, &snap)
            .iter()
            .map(|w| &w.slot_key)
            .collect();
        let idx = self
            .cycle_current
            .as_ref()
            .and_then(|cur| live_order.iter().position(|s| s.as_str() == cur.as_str()))
            .unwrap_or(0);
        self.hooks.set_cycle_index(idx);
    }

    /// Ensure every detected slot exists in `cycle_order` (newly detected ones
    /// are appended at the end so the user's drag-ordered prefix is preserved).
    /// Short-circuit when no clone is needed: most frames see no new slots.
    fn ensure_cycle_order_covers_snapshot(&mut self) {
        let snap = self.windows.load();
        // Fast path: every snapshot slot already in cycle_order → nothing
        // to add. Avoids a Vec clone per frame.
        let already_covered = snap
            .accounts
            .iter()
            .all(|w| self.cycle_order.iter().any(|s| s == &w.slot_key));
        if already_covered {
            return;
        }
        let mut changed = false;
        for w in snap.accounts.iter() {
            if !self.cycle_order.iter().any(|s| s == &w.slot_key) {
                self.cycle_order.push(w.slot_key.clone());
                changed = true;
            }
        }
        drop(snap);
        if changed {
            self.sync_state_to_hooks(true);
            self.mark_dirty();
        }
    }

    fn mark_dirty(&mut self) {
        self.last_dirty_at = Some(Instant::now());
    }

    /// Saves once the state has been still for `SAVE_DEBOUNCE`. Runs from
    /// `logic`, which also runs while the window is hidden (the overlay
    /// moves then), and asks for the pass that will save.
    fn flush_if_due(&mut self, ctx: &egui::Context) {
        let Some(when) = self.last_dirty_at else { return };
        let waited = when.elapsed();
        if waited < SAVE_DEBOUNCE {
            ctx.request_repaint_after(SAVE_DEBOUNCE - waited);
            return;
        }
        self.persist_config();
        self.last_dirty_at = None;
    }

    /// The overlay viewports exist while the overlay is on and KrosmOrganizer
    /// active; whether the bar shows is `overlay_gate`'s call.
    fn overlay_wanted(&self) -> bool {
        platform::HAS_OVERLAY && self.overlay_enabled && self.is_active
    }

    /// Runs from `logic`, so also while the main window is hidden: applies
    /// what the overlay did, hands it the current state and decides whether
    /// the bar shows.
    fn update_overlay(&mut self, ctx: &egui::Context) {
        let events = std::mem::take(&mut overlay::lock(&self.overlay).events);
        for event in events {
            match event {
                overlay::Event::Moved(pos) => {
                    if self.overlay_pos != Some(pos) {
                        self.overlay_pos = Some(pos);
                        self.mark_dirty();
                    }
                }
                overlay::Event::Resized(head) => {
                    if self.overlay_head != head {
                        self.overlay_head = head;
                        self.mark_dirty();
                    }
                }
                overlay::Event::Menu(overlay::MenuAction::Layout(l)) => self.set_overlay_layout(l),
                overlay::Event::Menu(overlay::MenuAction::Display(d)) => self.set_overlay_display(d),
                overlay::Event::Menu(overlay::MenuAction::Visibility(v)) => {
                    self.set_overlay_visibility(v);
                }
                overlay::Event::Menu(overlay::MenuAction::OpenMain) => {
                    // The main window may be hidden, with the eframe loop
                    // only running `logic`: show it natively, as the tray does.
                    platform::show_main_window();
                    Self::bring_back(ctx);
                }
                overlay::Event::Menu(overlay::MenuAction::Disable) => self.set_overlay_enabled(false),
                overlay::Event::Menu(overlay::MenuAction::CloseAll) => self.close_all(),
                // Never queued: "No" changes nothing, the other opens a menu.
                overlay::Event::Menu(overlay::MenuAction::Cancel | overlay::MenuAction::Colors(_)) => {}
                overlay::Event::Menu(overlay::MenuAction::Paint(window, color)) => {
                    self.set_overlay_color(window, color);
                }
                overlay::Event::Menu(overlay::MenuAction::Close(window)) => {
                    crate::close::request(window);
                }
                // The player stays on the character they picked.
                overlay::Event::Mount(window) => platform::send_mount_key(window, None),
                // `pick` turns it into the event above.
                overlay::Event::Menu(overlay::MenuAction::Mount(_)) => {}
                overlay::Event::Focused(slot) => self.set_cycle_current(slot),
            }
        }

        let bar = overlay::overlay_viewport();
        if !self.overlay_wanted() {
            if self.overlay_shown {
                self.fade_overlay(ctx, false);
            }
            if self.overlay_registered && !self.overlay_still_leaving(ctx) {
                // egui closes the windows at the end of the next root pass
                // that doesn't register them; they come back as new windows.
                ctx.send_viewport_cmd_to(bar, egui::ViewportCommand::Visible(false));
                ui::overlay::close_popups(ctx, &mut overlay::lock(&self.overlay));
                let mut st = overlay::lock(&self.overlay);
                st.window = None;
                st.tip_window = None;
                st.menu_window = None;
                st.sub_window = None;
                st.sent_size = None;
                st.gesture = None;
                st.pending_front = None;
                self.overlay_registered = false;
            }
            return;
        }

        self.refresh_overlay_slots(ctx);
        let live = self.overlay_slots_from.1.len();
        let attached = {
            let mut st = overlay::lock(&self.overlay);
            let theme = Some(self.theme);
            // During a resize the bar owns the size; `Resized` hands it over
            // on release.
            let resizing = matches!(st.gesture, Some(overlay::Gesture::Resize { .. }));
            let head = if resizing { st.head } else { self.overlay_head };
            if st.layout != self.overlay_layout
                || st.display != self.overlay_display
                || st.visibility != self.overlay_visibility
                || st.head != head
                || st.theme != theme
            {
                st.layout = self.overlay_layout;
                st.display = self.overlay_display;
                st.visibility = self.overlay_visibility;
                st.head = head;
                st.theme = theme;
                ctx.request_repaint_of(bar);
            }
            st.saved_pos = self.overlay_pos;
            st.window.is_some()
        };
        // Registered by `ui`, so the viewport only exists from the second
        // pass.
        if !self.overlay_registered {
            return;
        }
        if !attached {
            // Created hidden, and a hidden viewport isn't painted: its first
            // pass, which attaches and places the window, has to be asked
            // for.
            ctx.send_viewport_cmd_to(bar, egui::ViewportCommand::RequestPaintWhileHidden);
        }

        let front = match platform::foreground_window() {
            Some(w) if platform::is_own_window(w) => overlay::Front::Own,
            Some(w) if platform::is_dofus_window(w) => overlay::Front::Dofus,
            // `Always`: whoever is in front, the bar stays.
            _ if self.overlay_visibility == overlay::Visibility::Always => overlay::Front::Dofus,
            _ => overlay::Front::Other,
        };
        let eligible = live > 0;
        let (show, again) =
            self.overlay_gate.decide(Instant::now(), eligible, front, self.overlay_shown);
        if let Some(delay) = again {
            ctx.request_repaint_after(delay);
        }
        let show = show && attached;
        if show != self.overlay_shown {
            self.fade_overlay(ctx, show);
        }
        if self.overlay_leaving.is_some() && !self.overlay_still_leaving(ctx) {
            ctx.send_viewport_cmd_to(bar, egui::ViewportCommand::Visible(false));
        }
    }

    /// The colour behind a character's head. None: picked for it.
    fn set_overlay_color(&mut self, window: WindowId, color: Option<crate::tint::Chosen>) {
        let key = overlay::lock(&self.overlay)
            .slots
            .iter()
            .find(|slot| slot.window == window)
            .map(|slot| slot.key.clone());
        let Some(key) = key else { return };
        match color {
            Some(color) => self.overlay_colors.insert(key, color.name().to_string()),
            None => self.overlay_colors.remove(&key),
        };
        // Built again, with everyone's colours.
        self.overlay_slots_from = Default::default();
        self.mark_dirty();
    }

    /// Starts bringing the bar into view, or out of it.
    fn fade_overlay(&mut self, ctx: &egui::Context, show: bool) {
        let mut st = overlay::lock(&self.overlay);
        if let Some(window) = st.window {
            platform::overlay::fade(window, show, ui::motion::fade_time());
        }
        if show {
            ctx.send_viewport_cmd_to(overlay::overlay_viewport(), egui::ViewportCommand::Visible(true));
        } else {
            ui::overlay::close_popups(ctx, &mut st);
        }
        drop(st);
        self.overlay_shown = show;
        self.overlay_leaving = (!show).then(Instant::now);
    }

    /// Whether the bar is still fading out: another pass comes at its end.
    fn overlay_still_leaving(&mut self, ctx: &egui::Context) -> bool {
        let Some(since) = self.overlay_leaving else { return false };
        let left = ui::motion::fade_time().saturating_sub(since.elapsed());
        if left.is_zero() {
            self.overlay_leaving = None;
            return false;
        }
        ctx.request_repaint_after(left);
        true
    }

    /// Rebuilds the overlay slots when the running clients, their order,
    /// their shortcuts or the set of known characters changed.
    fn refresh_overlay_slots(&mut self, ctx: &egui::Context) {
        let snap = self.windows.load();
        let mut known = self.cycle_order.clone();
        // Detected this pass, not yet appended by `ensure_cycle_order_covers_snapshot`.
        known.extend(
            snap.accounts
                .iter()
                .filter(|w| !self.cycle_order.contains(&w.slot_key))
                .map(|w| w.slot_key.clone()),
        );
        let running: Vec<_> = grouped(&known, &snap)
            .into_iter()
            .map(|w| {
                let head = self.head_name(w);
                // A Retro title names no class: the chosen head does.
                let class = w.class.clone().or_else(|| head.map(class_label));
                (w.slot_key.clone(), w.hwnd, w.game, class, head, self.binding_for_account(&w.slot_key))
            })
            .collect();
        drop(snap);
        let from = (known, running, self.main_character.clone());
        if from == self.overlay_slots_from {
            return;
        }

        let names: Vec<&str> = from.0.iter().map(String::as_str).collect();
        let initials = overlay::initials(&names);
        for name in from.1.iter().filter_map(|(_, _, _, _, head, _)| *head) {
            if !self.overlay_icons.contains_key(name)
                && let Some(icon) = decode_overlay_icon(ctx, name)
            {
                self.overlay_icons.insert(name, icon);
            }
        }
        let live = !from.1.is_empty();
        let icons = &self.overlay_icons;
        let chosen = |key: &str| self.overlay_colors.get(key).and_then(|name| crate::tint::Chosen::named(name));
        // By name: moving a character in the list changes no colour.
        let mut heads: Vec<_> = from
            .1
            .iter()
            .filter(|(key, ..)| chosen(key).is_none())
            .filter_map(|(key, _, _, _, head, _)| Some((key, icons.get((*head)?)?.1.as_slice())))
            .collect();
        heads.sort_unstable_by_key(|(key, _)| key.as_str());
        let taken: Vec<f32> = from.1.iter().filter_map(|(key, ..)| chosen(key)?.hue()).collect();
        let given = crate::tint::distinct(&heads.iter().map(|(_, hues)| *hues).collect::<Vec<_>>(), &taken);
        let hues: HashMap<_, _> = heads.iter().map(|(key, _)| *key).zip(given).collect();
        let slots = from
            .1
            .iter()
            .map(|(key, window, game, class, head, trigger)| overlay::Slot {
                key: key.clone(),
                window: *window,
                mount: *game == Game::Retro && platform::HAS_MOUNT,
                icon: head.and_then(|name| Some(icons.get(name)?.0.clone())),
                hue: hues.get(key).copied().flatten(),
                chosen: chosen(key),
                main: from.2.as_ref() == Some(key),
                initials: initials.get(key.as_str()).cloned().unwrap_or_default(),
                class: class.clone(),
                binding: trigger.map(|t| t.display_label()),
            })
            .collect();
        // The last client is gone: the bar leaves with the heads it had.
        if live {
            overlay::lock(&self.overlay).slots = slots;
        }
        self.overlay_slots_from = from;
        ctx.request_repaint_of(overlay::overlay_viewport());
    }

    fn persist_config(&self) {
        let Some(path) = &self.config_path else { return };
        let _ = config::save_atomic(path, &self.stored_config());
    }

    /// Writes the settings to a file the user picks.
    pub fn export_settings(&mut self) {
        let Some(path) = platform::pick_file(true, &t!("settings.file_name")) else { return };
        let done = config::save_atomic(&path, &self.stored_config()).is_ok();
        self.show_toast(if done { Toast::Exported } else { Toast::FileFailed });
    }

    /// Replaces the settings with those of a file the user picks. A file that
    /// doesn't read changes nothing.
    pub fn import_settings(&mut self, ctx: &egui::Context) {
        let Some(path) = platform::pick_file(false, "") else { return };
        let Some(imported) = config::load(&path) else {
            self.show_toast(Toast::FileFailed);
            return;
        };
        self.apply_settings(ctx, Settings::from_stored(Some(imported)));
        self.show_toast(Toast::Imported);
    }

    /// Puts every setting back to its default.
    pub fn reset_settings(&mut self, ctx: &egui::Context) {
        self.apply_settings(ctx, Settings::from_stored(None));
        self.set_autostart(true);
        self.show_toast(Toast::Reset);
    }

    /// Puts `new` in force at once. The window and the overlay stay where they
    /// are, and a title pattern changed by hand waits for the next start.
    fn apply_settings(&mut self, ctx: &egui::Context, new: Settings) {
        self.set_lang(new.lang);
        self.set_theme(new.theme);
        self.set_ui_scale(ctx, new.ui_scale);
        self.set_always_on_top(ctx, new.always_on_top);
        self.set_shorten_titles(new.shorten_titles);
        self.set_shortcuts_only_in_dofus(new.shortcuts_only_in_dofus);
        self.no_animations = new.no_animations;
        self.set_autofocus(new.autofocus);
        for mode in Mode::ALL {
            self.set_mode_overlay(mode, new.mode_overlay[mode as usize]);
            self.set_mode_delay_ms(mode, new.mode_delay_ms[mode as usize]);
        }
        self.minimize_to_taskbar = new.minimize_to_taskbar;
        self.activate_on_launch = new.activate_on_launch;
        self.maximize_retro = new.maximize_retro;
        self.overlay_enabled = new.overlay_enabled;
        self.overlay_layout = new.overlay_layout;
        self.overlay_display = new.overlay_display;
        self.overlay_visibility = new.overlay_visibility;
        self.overlay_head = new.overlay_head;
        self.overlay_pos = new.overlay_pos;
        self.update_prompt = new.update_prompt;
        self.update_check = new.update_check;
        self.welcome_seen = new.welcome_seen;
        self.tray_prompt_seen = new.tray_prompt_seen;
        self.tray_prompt = false;
        self.indicator = new.indicator;
        movemode::set_placement(new.indicator);
        self.title_regex = new.title_regex;
        self.retro_icons = new.retro_icons;
        self.overlay_colors = new.overlay_colors;
        self.overlay_slots_from = Default::default();
        // Where the client was last seen is not a choice: kept.
        self.retro_exe = new.retro_exe.or(self.retro_exe.take());
        self.unity_exe = new.unity_exe.or(self.unity_exe.take());
        self.main_character = new.main_character;
        self.bindings = new.bindings;
        self.capture_state = None;
        self.invalidate_conflicts_cache();
        self.cycle_order = new.cycle_order;
        self.cycle_current = None;
        self.ensure_cycle_order_covers_snapshot();
        self.taskbar_stale = true;
        self.sync_state_to_hooks(true);
        self.mark_dirty();
        ctx.request_repaint();
    }

    fn stored_config(&self) -> StoredConfig {
        // Sort bindings deterministically so identical app state yields
        // byte-identical JSON across saves (clean diffs / VCS).
        let mut bindings: Vec<(BindingTarget, Trigger)> = self
            .bindings
            .iter()
            .filter(|(k, _)| {
                use BindingTarget::{Main, QuestMode, ToggleOverlay};
                !matches!(k, Main | ToggleOverlay | QuestMode)
            })
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        bindings.sort_by(|a, b| binding_target_sort_key(&a.0).cmp(&binding_target_sort_key(&b.0)));
        StoredConfig {
            version: config::current_version(),
            bindings,
            cycle_order: self.cycle_order.clone(),
            lang: self.lang,
            theme: self.theme,
            title_regex: self.title_regex.clone(),
            shortcuts_only_in_dofus: self.shortcuts_only_in_dofus,
            no_animations: self.no_animations,
            minimize_to_taskbar: self.minimize_to_taskbar,
            hide_to_tray: !self.minimize_to_taskbar,
            always_on_top: self.always_on_top,
            window_pos: self.window_pos,
            overlay_enabled: self.overlay_enabled,
            overlay_layout: self.overlay_layout,
            overlay_display: self.overlay_display,
            overlay_visibility: self.overlay_visibility,
            overlay_head_size: self.overlay_head,
            overlay_pos: self.overlay_pos,
            update_check: Some(self.update_check),
            welcome_seen: self.welcome_seen,
            news_seen: if self.news_seen { ui::news::VERSION.into() } else { String::new() },
            tray_prompt_seen: self.tray_prompt_seen,
            indicator_pos: self.indicator.corner,
            indicator_scale: self.indicator.scale,
            autofocus: self.autofocus.clone(),
            activate_on_launch: self.activate_on_launch,
            shorten_titles: self.shorten_titles,
            retro_icons: self.retro_icons.clone(),
            overlay_colors: self.overlay_colors.clone(),
            retro_exe: self.retro_exe.clone(),
            maximize_retro: self.maximize_retro,
            move_overlay: self.mode_overlay(Mode::Move),
            move_delay_ms: self.mode_delay_ms(Mode::Move),
            quest_overlay: self.mode_overlay(Mode::Quest),
            quest_delay_ms: self.mode_delay_ms(Mode::Quest),
            main_character: self.main_character.clone(),
            main_key: self.bindings.get(&BindingTarget::Main).copied(),
            overlay_key: self.bindings.get(&BindingTarget::ToggleOverlay).copied(),
            quest_key: self.bindings.get(&BindingTarget::QuestMode).copied(),
            unity_exe: self.unity_exe.clone(),
            ui_scale: self.ui_scale,
        }
    }

    /// A mode left on goes off once the last client of its game is closed.
    fn stop_modes_of_closed_games(&mut self, ctx: &egui::Context) {
        let snap = self.windows.load();
        for mode in Mode::ALL {
            let retro = mode.game() == Game::Retro;
            let open = snap.accounts.iter().any(|w| w.game == mode.game())
                || snap.logins.iter().any(|w| snap.retro_logins.contains(w) == retro);
            let on = movemode::is_active(mode);
            match self.mode_watch[mode as usize].check(Instant::now(), on, open) {
                movemode::Verdict::Keep => {}
                movemode::Verdict::Wait(left) => ctx.request_repaint_after(left),
                movemode::Verdict::Stop => movemode::set_active(mode, false),
            }
        }
    }

    /// Resolves bindings + cycle order against the current window snapshot
    /// and pushes them to the hook state. Does NOT touch the hook's
    /// `cycle_index` — that lives independently. Skipped when nothing has
    /// changed unless `force` is true.
    fn sync_state_to_hooks(&mut self, force: bool) {
        let snap = self.windows.load();
        let accounts: Vec<(SlotKey, WindowId)> = snap
            .accounts
            .iter()
            .map(|w| (w.slot_key.clone(), w.hwnd))
            .collect();
        let cycle_hwnds = cycle_windows(&self.cycle_order, &snap);
        let ordered = grouped(&self.cycle_order, &snap);
        for mode in Mode::ALL {
            let windows = ordered.iter().filter(|w| w.game == mode.game()).map(|w| w.hwnd);
            movemode::set_windows(mode, windows.collect());
        }
        drop(ordered);
        drop(snap);

        let new_state = SyncSnapshot {
            accounts: accounts.clone(),
            cycle_hwnds: cycle_hwnds.clone(),
        };
        if !force && new_state == self.last_synced_state {
            return;
        }
        self.last_synced_state = new_state;
        // The live slot set feeds conflict detection too.
        self.invalidate_conflicts_cache();

        let mut bindings: Vec<(Trigger, BindingAction)> =
            Vec::with_capacity(self.bindings.len());

        // 1. Account bindings ordered by cycle_order — the topmost slot wins
        //    on a conflict, and the user controls that order via drag&drop.
        for slot in &self.cycle_order {
            if let Some(trig) = self.bindings.get(&BindingTarget::Account(slot.clone()))
                && let Some(hwnd) = accounts
                    .iter()
                    .find(|(s, _)| s == slot)
                    .map(|(_, h)| *h)
            {
                bindings.push((*trig, BindingAction::Focus(hwnd)));
            }
        }
        if let Some(trig) = self.bindings.get(&BindingTarget::Main)
            && let Some((_, hwnd)) =
                accounts.iter().find(|(s, _)| Some(s) == self.main_character.as_ref())
        {
            bindings.push((*trig, BindingAction::Main(*hwnd)));
        }
        if platform::HAS_OVERLAY
            && let Some(trig) = self.bindings.get(&BindingTarget::ToggleOverlay)
        {
            bindings.push((*trig, BindingAction::ToggleOverlay));
        }
        // 2. Cycle bindings come after — Account always wins on conflict.
        if let Some(trig) = self.bindings.get(&BindingTarget::CycleNext) {
            bindings.push((*trig, BindingAction::CycleNext));
        }
        if let Some(trig) = self.bindings.get(&BindingTarget::CyclePrev) {
            bindings.push((*trig, BindingAction::CyclePrev));
        }
        for mode in Mode::ALL {
            if platform::HAS_MOVE_MODE
                && let Some(trig) = self.bindings.get(&mode.target())
            {
                bindings.push((*trig, BindingAction::ToggleMove(mode)));
            }
        }

        self.hooks.set_bindings_and_cycle(bindings, cycle_hwnds);
    }

    /// Resize the OS window to fit the content the last pass measured, within
    /// what the screen holds; the list scrolls beyond that. Sizes are in
    /// points, so a new scale resizes the window too.
    fn apply_dynamic_height(&mut self, ctx: &egui::Context) {
        const TITLE_BAR: f32 = ui::header::HEIGHT;
        let mut desired = TITLE_BAR + self.content_height;
        // Always room for the settings: opening them never resizes the window,
        // which Windows answers with a picture frozen for a moment.
        desired = desired.max(TITLE_BAR + ui::settings::CARD_HEIGHT + 20.0);
        if self.welcome_open() {
            desired = desired.max(TITLE_BAR + ui::welcome::card_height(ctx) + 20.0);
        }
        if self.news_open() {
            desired = desired.max(ui::news::card_height(ctx) + 20.0);
        }
        if self.update_prompt_open() {
            desired = desired.max(ui::update::prompt_card_height(ctx) + 20.0);
        }
        if self.tray_prompt_open() {
            desired = desired.max(ui::update::tray_card_height(ctx) + 20.0);
        }
        // What the screen holds above the taskbar.
        let ppp = ctx.pixels_per_point();
        let screen = self
            .main_window
            .and_then(platform::placement::work_height)
            .map_or(800.0, |px| px as f32 / ppp);
        self.list_scrolls = TITLE_BAR + self.content_height > screen + 0.5;
        let desired = desired.max(MIN_HEIGHT).min(screen);
        // Narrower than usual on a screen that can't hold the full width.
        let width = self
            .main_window
            .and_then(platform::placement::work_width)
            .map_or(ui::WINDOW_WIDTH, |px| ui::WINDOW_WIDTH.min(px as f32 / ppp));

        // Windows drops or undoes a resize asked of a minimized window, and
        // the bottom of the content would stay cut off: ask again until the
        // window has the height, a few times at most.
        let now = ctx.input(|i| i.time);
        let (minimized, actual) = ctx.input(|i| {
            let viewport = i.viewport();
            let height = viewport.inner_rect.map(|r| r.height());
            (viewport.minimized == Some(true), height)
        });
        if minimized {
            return;
        }
        let zoom = ctx.zoom_factor();
        let changed =
            (desired - self.last_synced_height).abs() > 0.5 || zoom != self.last_synced_zoom;
        if changed {
            self.last_synced_height = desired;
            self.last_synced_zoom = zoom;
            self.resize_tries = 0;
        }
        let off = !changed && actual.is_some_and(|h| (h - desired).abs() > 2.0);
        if !changed && !off {
            self.resize_tries = 0;
        }
        let again = off && self.resize_tries < 5 && now - self.resize_asked_at > 0.3;
        if off && self.resize_tries < 5 {
            ctx.request_repaint_after(std::time::Duration::from_millis(350));
        }
        if again {
            self.resize_tries += 1;
        }
        if changed || again {
            self.resize_asked_at = now;
            if let Some(window) = self.main_window {
                platform::placement::resize(
                    window,
                    (width * ppp).round() as i32,
                    (desired * ppp).round() as i32,
                );
            }
        }
    }
}

impl eframe::App for App {
    /// Also runs while the main window is hidden, when `ui` doesn't: a
    /// client started meanwhile must still join the cycle, its shortcut and
    /// the tray status.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if std::mem::take(&mut self.launch_pending) {
            // The window stays up: only "Activer" puts it away.
            self.set_active(true);
        }
        if let Some(left) = self.hide_after {
            self.hide_after = left.checked_sub(1);
            if self.hide_after.is_none() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            } else {
                ctx.request_repaint();
            }
        }
        if let Some(moved) = movemode::take_moved() {
            self.indicator = moved;
            self.mark_dirty();
        }
        if overlay::take_toggle() {
            self.set_overlay_enabled(!self.overlay_enabled);
        }
        self.load_game_icons(ctx);
        self.maximize_new_windows();
        self.sync_taskbar(ctx);
        self.ensure_cycle_order_covers_snapshot();
        self.sync_state_to_hooks(false);
        self.stop_modes_of_closed_games(ctx);
        self.update_tray_status(false);
        self.update_overlay(ctx);
        self.flush_if_due(ctx);
        self.poll_update_check(ctx);
    }

    /// Shared by every viewport: the overlay ones are transparent windows
    /// and must clear to nothing. The main window paints its whole surface.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        while let Ok(ev) = self.tray_rx.try_recv() {
            match ev {
                TrayEvent::ShowRequested => Self::bring_back(ctx),
                TrayEvent::ToggleRequested { was_away } => {
                    // The tray callback already called Win32 ShowWindow to
                    // wake the parked eframe loop. eframe's tracked
                    // visibility state can be stale at this point, so we
                    // *always* send Visible(true) first to resync, then
                    // apply the desired final state. Without the resync,
                    // a later Visible(false) gets deduplicated when eframe
                    // already thinks the viewport is hidden.
                    let new_active = !self.is_active;
                    self.switch(new_active);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    if new_active {
                        // Tray Activer: back where it was, or away if the
                        // option says so.
                        if was_away || self.activate_puts_away() {
                            self.put_away(ctx);
                        }
                    } else {
                        // Tray Désactiver: bring the window forward.
                        Self::bring_back(ctx);
                    }
                }
            }
        }

        if !self.visuals_applied {
            theme::apply(ctx, self.theme);
            self.visuals_applied = true;
        }

        ui::motion::set_enabled(ctx, self.animations());
        self.apply_dynamic_height(ctx);
        self.track_window_pos();

        ui::widgets::background(ctx, self.theme());
        ui::header::draw(ui, self);
        ui::main_view::draw(ui, self);
        ui::settings::draw(ctx, self);
        // Above the settings card, which can ask for a shortcut too.
        ui::capture::draw(ctx, self);
        ui::update::draw_tray_prompt(ctx, self);
        ui::update::draw_prompt(ctx, self);
        ui::news::draw(ctx, self);
        ui::welcome::draw(ctx, self);

        // Until the end of its fade once it is turned off.
        if self.overlay_wanted() || self.overlay_leaving.is_some() {
            ui::overlay::register(ctx, &self.overlay);
            if !self.overlay_registered {
                // Next pass: `logic` asks the new, hidden bar to attach.
                ctx.request_repaint();
            }
            self.overlay_registered = true;
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        platform::restore_foreground_lock();
        let snap = self.windows.load();
        platform::restore_titles(snap.accounts.iter().map(|w| w.hwnd));
        self.track_window_pos();
        if self.last_dirty_at.is_some() {
            self.persist_config();
            self.last_dirty_at = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::triggers::{BindingTarget, MouseBtn, Trigger};

    fn account(name: &str) -> BindingTarget {
        BindingTarget::Account(name.to_string())
    }

    #[test]
    fn one_key_for_both_modes_is_no_conflict() {
        let key = Trigger::Key(0x70);
        let mut bindings = HashMap::new();
        bindings.insert(BindingTarget::MoveMode, key);
        bindings.insert(BindingTarget::QuestMode, key);
        assert!(compute_conflicts(&bindings, &[]).is_empty());
        // A third use of the key still is one.
        bindings.insert(BindingTarget::CycleNext, key);
        assert!(compute_conflicts(&bindings, &[]).contains(&key));
    }

    #[test]
    fn no_bindings_have_no_conflicts() {
        let bindings: HashMap<BindingTarget, Trigger> = HashMap::new();
        assert!(compute_conflicts(&bindings, &[]).is_empty());
    }

    #[test]
    fn single_binding_has_no_conflict() {
        let mut bindings = HashMap::new();
        bindings.insert(account("A"), Trigger::Key(0x70));
        assert!(compute_conflicts(&bindings, &["A"]).is_empty());
    }

    #[test]
    fn distinct_triggers_have_no_conflict() {
        let mut bindings = HashMap::new();
        bindings.insert(account("A"), Trigger::Key(0x70));
        bindings.insert(account("B"), Trigger::Key(0x71));
        bindings.insert(BindingTarget::CycleNext, Trigger::Mouse(MouseBtn::X1));
        assert!(compute_conflicts(&bindings, &["A", "B"]).is_empty());
    }

    #[test]
    fn two_targets_same_trigger_yields_one_conflict() {
        let mut bindings = HashMap::new();
        bindings.insert(account("A"), Trigger::Key(0x70));
        bindings.insert(account("B"), Trigger::Key(0x70));
        let conflicts = compute_conflicts(&bindings, &["A", "B"]);
        assert_eq!(conflicts.len(), 1);
        assert!(conflicts.contains(&Trigger::Key(0x70)));
    }

    #[test]
    fn three_targets_two_distinct_triggers_one_overlap() {
        let mut bindings = HashMap::new();
        bindings.insert(account("A"), Trigger::Key(0x70));
        bindings.insert(account("B"), Trigger::Key(0x71));
        bindings.insert(BindingTarget::CycleNext, Trigger::Key(0x70));
        let conflicts = compute_conflicts(&bindings, &["A", "B"]);
        assert_eq!(conflicts, [Trigger::Key(0x70)].into());
    }

    #[test]
    fn three_targets_all_same_trigger_one_conflict_entry() {
        let mut bindings = HashMap::new();
        bindings.insert(account("A"), Trigger::Key(0x70));
        bindings.insert(account("B"), Trigger::Key(0x70));
        bindings.insert(BindingTarget::CycleNext, Trigger::Key(0x70));
        let conflicts = compute_conflicts(&bindings, &["A", "B"]);
        // Conflict set is "trigger has more than one assignment", not a count.
        assert_eq!(conflicts.len(), 1);
    }

    #[test]
    fn account_and_cycle_with_same_trigger_conflict() {
        let mut bindings = HashMap::new();
        bindings.insert(account("A"), Trigger::Mouse(MouseBtn::X1));
        bindings.insert(BindingTarget::CyclePrev, Trigger::Mouse(MouseBtn::X1));
        let conflicts = compute_conflicts(&bindings, &["A"]);
        assert_eq!(conflicts, [Trigger::Mouse(MouseBtn::X1)].into());
    }

    #[test]
    fn offline_account_does_not_conflict_with_live_one() {
        // The reported bug: reassigning a key held by a client that isn't
        // running must not light up the banner.
        let mut bindings = HashMap::new();
        bindings.insert(account("Live"), Trigger::Key(0x70));
        bindings.insert(account("Offline"), Trigger::Key(0x70));
        assert!(compute_conflicts(&bindings, &["Live"]).is_empty());
    }

    #[test]
    fn two_offline_accounts_do_not_conflict() {
        let mut bindings = HashMap::new();
        bindings.insert(account("A"), Trigger::Key(0x70));
        bindings.insert(account("B"), Trigger::Key(0x70));
        assert!(compute_conflicts(&bindings, &[]).is_empty());
    }

    #[test]
    fn offline_account_does_not_conflict_with_cycle() {
        let mut bindings = HashMap::new();
        bindings.insert(account("Offline"), Trigger::Key(0x70));
        bindings.insert(BindingTarget::CycleNext, Trigger::Key(0x70));
        assert!(compute_conflicts(&bindings, &["Other"]).is_empty());
    }

    #[test]
    fn both_cycles_conflict_without_any_live_account() {
        // Cycle bindings are always pushed to the hook, so they collide even
        // when no client is running.
        let mut bindings = HashMap::new();
        bindings.insert(BindingTarget::CycleNext, Trigger::Key(0x70));
        bindings.insert(BindingTarget::CyclePrev, Trigger::Key(0x70));
        assert_eq!(compute_conflicts(&bindings, &[]), [Trigger::Key(0x70)].into());
    }

    #[test]
    fn conflict_reappears_when_the_offline_account_comes_back() {
        let mut bindings = HashMap::new();
        bindings.insert(account("A"), Trigger::Key(0x70));
        bindings.insert(account("B"), Trigger::Key(0x70));
        assert!(compute_conflicts(&bindings, &["A"]).is_empty());
        assert_eq!(
            compute_conflicts(&bindings, &["A", "B"]),
            [Trigger::Key(0x70)].into()
        );
    }

    #[test]
    fn validate_title_regex_passes_through_none() {
        assert_eq!(validate_title_regex(None), None);
    }

    #[test]
    fn validate_title_regex_keeps_valid_pattern() {
        let valid = "^Dofus - .+$".to_string();
        assert_eq!(validate_title_regex(Some(valid.clone())), Some(valid));
    }

    #[test]
    fn validate_title_regex_drops_invalid_pattern() {
        // Unbalanced paren — won't compile, must be dropped to None so the
        // watcher falls back on DEFAULT_TITLE_REGEX instead of panicking.
        assert_eq!(validate_title_regex(Some("((".to_string())), None);
    }

    #[test]
    fn validate_title_regex_keeps_default_pattern() {
        // The built-in default must always be considered valid — sanity check
        // against future drift between the constant and the validator.
        assert_eq!(
            validate_title_regex(Some(DEFAULT_TITLE_REGEX.to_string())),
            Some(DEFAULT_TITLE_REGEX.to_string()),
        );
    }

    #[test]
    fn binding_target_sort_key_orders_account_before_cycle() {
        // Persistence relies on this ordering: byte-stable JSON requires
        // accounts to come first, then CycleNext, then CyclePrev.
        let mut targets = vec![
            BindingTarget::CyclePrev,
            BindingTarget::Account("B".into()),
            BindingTarget::CycleNext,
            BindingTarget::Account("A".into()),
        ];
        targets.sort_by(|a, b| binding_target_sort_key(a).cmp(&binding_target_sort_key(b)));
        assert_eq!(
            targets,
            vec![
                BindingTarget::Account("A".into()),
                BindingTarget::Account("B".into()),
                BindingTarget::CycleNext,
                BindingTarget::CyclePrev,
            ]
        );
    }

    #[test]
    fn binding_target_sort_key_orders_accounts_alphabetically() {
        let mut targets = vec![
            BindingTarget::Account("Charlie".into()),
            BindingTarget::Account("Alpha".into()),
            BindingTarget::Account("Bravo".into()),
        ];
        targets.sort_by(|a, b| binding_target_sort_key(a).cmp(&binding_target_sort_key(b)));
        assert_eq!(
            targets,
            vec![
                BindingTarget::Account("Alpha".into()),
                BindingTarget::Account("Bravo".into()),
                BindingTarget::Account("Charlie".into()),
            ]
        );
    }

    #[test]
    fn a_client_takes_its_place_in_the_cycle_once_its_character_is_picked() {
        let w = WindowId::test;
        let on = |slot: &str, n| crate::dofus::DetectedWindow {
            game: crate::dofus::Game::Retro,
            hwnd: w(n),
            slot_key: slot.into(),
            class: None,
        };
        let order: Vec<SlotKey> = vec!["Bob".into(), "Alice".into()];

        // Bob's client (2) still on the character selection screen.
        let logging_in = Clients { accounts: vec![on("Alice", 1)], logins: vec![w(2), w(3)], ..Default::default() };
        assert_eq!(cycle_windows(&order, &logging_in), [w(1), w(2), w(3)]);

        // Bob picked: his client leaves the tail for his place, ahead of Alice.
        let picked = Clients { accounts: vec![on("Alice", 1), on("Bob", 2)], logins: vec![w(3)], ..Default::default() };
        assert_eq!(cycle_windows(&order, &picked), [w(2), w(1), w(3)]);

        // Dofus 3 accounts come before Rétro ones, whatever the order says.
        let mixed = Clients {
            accounts: vec![
                on("Bob", 2),
                crate::dofus::DetectedWindow { game: crate::dofus::Game::Unity, ..on("Alice", 1) },
            ],
            logins: vec![],
            ..Default::default()
        };
        assert_eq!(cycle_windows(&order, &mixed), [w(1), w(2)]);
    }
}
