//! Move mode (Dofus Rétro), after Dracoon's, and quest mode (Dofus 3), the
//! same thing for that game: while one is on, each left click of the user on
//! a window of its game brings the next one forward, a moment later, so that
//! a group can be walked from map to map. No click is ever sent to the game:
//! the only one it gets is the user's own.
//!
//! The platform backend watches the clicks and draws the indicator.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui;
use rust_i18n::t;

use crate::dofus::Game;
use crate::platform::{self, WindowId};
use crate::triggers::BindingTarget;

pub const DELAY_MIN: u32 = 90;
pub const DELAY_MAX: u32 = 300;
pub const DELAY_STEP: u32 = 10;
pub const DELAY_DEFAULT: u32 = 150;
/// A click closer than this to the one before switches nothing.
const COOLDOWN: Duration = Duration::from_millis(96);

/// Size of the indicator, in percent.
pub const SCALE_MIN: u32 = 60;
pub const SCALE_MAX: u32 = 200;
pub const SCALE_DEFAULT: u32 = 100;

/// Where the user left the indicator, and how large. The bottom right
/// corner is kept, so that a second line grows upwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// Screen pixels. None: the bottom right corner of the main screen.
    pub corner: Option<(i32, i32)>,
    pub scale: u32,
}

impl Default for Placement {
    fn default() -> Self {
        Self { corner: None, scale: SCALE_DEFAULT }
    }
}

static PLACEMENT: Mutex<Placement> =
    Mutex::new(Placement { corner: None, scale: SCALE_DEFAULT });
/// Set once the user has moved or resized the indicator, until App reads it.
static MOVED: AtomicBool = AtomicBool::new(false);

pub fn valid_scale(percent: u32) -> u32 {
    percent.clamp(SCALE_MIN, SCALE_MAX)
}

pub fn placement() -> Placement {
    *PLACEMENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// From the settings: at start, after a reset or an import.
pub fn set_placement(new: Placement) {
    let changed = {
        let mut current = PLACEMENT.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::replace(&mut *current, new) != new
    };
    if changed {
        platform::refresh_indicator();
    }
}

/// From the indicator, when the user lets go of it.
pub fn moved(new: Placement) {
    *PLACEMENT.lock().unwrap_or_else(|e| e.into_inner()) = new;
    MOVED.store(true, Ordering::Release);
    if let Some(ctx) = REPAINT.get() {
        ctx.request_repaint();
    }
}

pub fn take_moved() -> Option<Placement> {
    MOVED.swap(false, Ordering::AcqRel).then(placement)
}

/// The two modes, one for each game. Each has its own switch, shortcut,
/// indicator and delay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Move mode, Dofus Rétro.
    Move,
    /// Quest mode, Dofus 3.
    Quest,
}

impl Mode {
    /// In the order their settings are kept (`mode as usize`).
    pub const ALL: [Mode; 2] = [Mode::Move, Mode::Quest];

    /// The game whose windows the mode walks through.
    pub fn game(self) -> Game {
        match self {
            Mode::Move => Game::Retro,
            Mode::Quest => Game::Unity,
        }
    }

    /// What the mode's shortcut is bound to.
    pub fn target(self) -> BindingTarget {
        match self {
            Mode::Move => BindingTarget::MoveMode,
            Mode::Quest => BindingTarget::QuestMode,
        }
    }

    /// The name of the mode's picture (`assets::GLYPHS`).
    pub fn picture(self) -> &'static str {
        match self {
            Mode::Move => "move",
            Mode::Quest => "book",
        }
    }

    pub fn title(self) -> Cow<'static, str> {
        match self {
            Mode::Move => t!("move.title"),
            Mode::Quest => t!("quest.title"),
        }
    }

    pub fn hint(self) -> Cow<'static, str> {
        match self {
            Mode::Move => t!("move.hint"),
            Mode::Quest => t!("quest.hint"),
        }
    }

    fn indicator_text(self, on: bool) -> String {
        match (self, on) {
            (Mode::Move, true) => t!("move.indicator_on"),
            (Mode::Move, false) => t!("move.indicator_off"),
            (Mode::Quest, true) => t!("quest.indicator_on"),
            (Mode::Quest, false) => t!("quest.indicator_off"),
        }
        .into_owned()
    }
}

/// What a mode is set to, and the windows it goes through.
struct State {
    active: AtomicBool,
    show_indicator: AtomicBool,
    delay_ms: AtomicU32,
    /// The running accounts of the mode's game, in the order of the list.
    windows: Mutex<Vec<WindowId>>,
}

impl State {
    const fn new() -> Self {
        Self {
            active: AtomicBool::new(false),
            show_indicator: AtomicBool::new(true),
            delay_ms: AtomicU32::new(DELAY_DEFAULT),
            windows: Mutex::new(Vec::new()),
        }
    }
}

static STATES: [State; 2] = [State::new(), State::new()];
static LAST_CLICK: Mutex<Option<Instant>> = Mutex::new(None);
/// Repainted when a shortcut switches a mode, for the settings card.
static REPAINT: OnceLock<egui::Context> = OnceLock::new();

fn state(mode: Mode) -> &'static State {
    &STATES[mode as usize]
}

/// One line of the on-screen indicator: green while its mode is on, red for
/// a few seconds once it is off.
pub struct Line {
    pub text: String,
    pub on: bool,
}

/// A delay read from the config, brought within range.
pub fn valid_delay(ms: u32) -> u32 {
    ms.clamp(DELAY_MIN, DELAY_MAX)
}

pub fn init(ctx: egui::Context) {
    let _ = REPAINT.set(ctx);
    platform::spawn_move_mode();
}

pub fn is_active(mode: Mode) -> bool {
    state(mode).active.load(Ordering::Relaxed)
}

/// Whether the user's clicks are to be watched.
pub fn any_active() -> bool {
    Mode::ALL.into_iter().any(is_active)
}

pub fn delay(mode: Mode) -> Duration {
    Duration::from_millis(u64::from(state(mode).delay_ms.load(Ordering::Relaxed)))
}

pub fn set_delay(mode: Mode, ms: u32) {
    state(mode).delay_ms.store(valid_delay(ms), Ordering::Relaxed);
}

pub fn set_show_indicator(mode: Mode, show: bool) {
    if state(mode).show_indicator.swap(show, Ordering::Relaxed) != show && is_active(mode) {
        show_state(&[]);
    }
}

pub fn set_windows(mode: Mode, windows: Vec<WindowId>) {
    if let Ok(mut current) = state(mode).windows.lock() {
        *current = windows;
    }
}

pub fn set_active(mode: Mode, active: bool) {
    if state(mode).active.swap(active, Ordering::Relaxed) == active {
        return;
    }
    let off: &[Mode] = if active { &[] } else { &[mode] };
    changed(off);
}

pub fn toggle(mode: Mode) {
    set_active(mode, !is_active(mode));
}

/// The key bound to both modes: switches the one of the game `front` belongs
/// to, and leaves the other alone. Neither for a window with no character.
pub fn toggle_for(front: WindowId) {
    if let Some(mode) = mode_of(front) {
        toggle(mode);
    }
}

fn mode_of(window: WindowId) -> Option<Mode> {
    Mode::ALL
        .into_iter()
        .find(|&mode| state(mode).windows.lock().is_ok_and(|w| w.contains(&window)))
}

/// Switches both modes off, when KrosmOrganizer is deactivated.
pub fn stop_all() {
    let off: Vec<Mode> = Mode::ALL
        .into_iter()
        .filter(|&mode| state(mode).active.swap(false, Ordering::Relaxed))
        .collect();
    if !off.is_empty() {
        changed(&off);
    }
}

fn changed(off: &[Mode]) {
    show_state(off);
    if let Some(ctx) = REPAINT.get() {
        ctx.request_repaint();
    }
}

/// Redraws the indicator. `off`: the modes that have just been switched off.
fn show_state(off: &[Mode]) {
    let lines = Mode::ALL
        .into_iter()
        .filter(|&mode| state(mode).show_indicator.load(Ordering::Relaxed))
        .filter_map(|mode| {
            let on = is_active(mode);
            (on || off.contains(&mode)).then(|| Line { text: mode.indicator_text(on), on })
        })
        .collect();
    platform::move_indicator(lines);
}

/// The window to bring forward after a click of the user on `clicked`, and
/// the mode that asks for it. `None` when `clicked` is not an account of a
/// mode that is on, there is no other one, or the click follows the previous
/// one too closely.
pub fn on_click(clicked: WindowId) -> Option<(Mode, WindowId)> {
    let (mode, next) = Mode::ALL.into_iter().filter(|&mode| is_active(mode)).find_map(|mode| {
        let next = next_after(&state(mode).windows.lock().ok()?, clicked)?;
        Some((mode, next))
    })?;
    let mut last = LAST_CLICK.lock().ok()?;
    accept(&mut last, Instant::now()).then_some((mode, next))
}

fn next_after(windows: &[WindowId], clicked: WindowId) -> Option<WindowId> {
    let at = windows.iter().position(|&w| w == clicked)?;
    let next = windows[(at + 1) % windows.len()];
    (next != clicked).then_some(next)
}

fn accept(last: &mut Option<Instant>, now: Instant) -> bool {
    if last.is_some_and(|previous| now.duration_since(previous) < COOLDOWN) {
        return false;
    }
    *last = Some(now);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(n: i16) -> WindowId {
        WindowId::test(n)
    }

    #[test]
    fn a_click_goes_on_to_the_next_window_and_wraps() {
        let windows = [w(1), w(2), w(3)];
        assert_eq!(next_after(&windows, w(1)), Some(w(2)));
        assert_eq!(next_after(&windows, w(3)), Some(w(1)));
    }

    #[test]
    fn nothing_to_switch_to() {
        assert_eq!(next_after(&[w(1)], w(1)), None);
        assert_eq!(next_after(&[w(1), w(2)], w(9)), None);
        assert_eq!(next_after(&[], w(1)), None);
    }

    #[test]
    fn a_double_click_switches_once() {
        let start = Instant::now();
        let mut last = None;
        assert!(accept(&mut last, start));
        assert!(!accept(&mut last, start + Duration::from_millis(50)));
        assert!(accept(&mut last, start + Duration::from_millis(200)));
    }

    #[test]
    fn the_delay_stays_within_range() {
        assert_eq!(valid_delay(0), DELAY_MIN);
        assert_eq!(valid_delay(150), 150);
        assert_eq!(valid_delay(9000), DELAY_MAX);
    }

    /// Both modes on at once: each walks through its own game only. The only
    /// test that touches the shared state.
    #[test]
    fn each_mode_keeps_to_its_game() {
        set_windows(Mode::Move, vec![w(11), w(12)]);
        set_windows(Mode::Quest, vec![w(21), w(22), w(23)]);
        set_active(Mode::Move, true);
        set_active(Mode::Quest, true);
        let click = |n| {
            *LAST_CLICK.lock().unwrap() = None;
            on_click(w(n))
        };
        assert_eq!(click(11), Some((Mode::Move, w(12))));
        assert_eq!(click(23), Some((Mode::Quest, w(21))));
        assert_eq!(click(99), None);
        set_active(Mode::Quest, false);
        assert_eq!(click(21), None);
        assert_eq!(click(12), Some((Mode::Move, w(11))));
        stop_all();
        assert!(!any_active());
        assert_eq!(click(11), None);
        // One key for both: only the mode of the game in front switches.
        toggle_for(w(22));
        assert!(is_active(Mode::Quest) && !is_active(Mode::Move));
        toggle_for(w(99));
        assert!(is_active(Mode::Quest) && !is_active(Mode::Move));
        toggle_for(w(11));
        assert!(is_active(Mode::Quest) && is_active(Mode::Move));
        stop_all();
    }
}
