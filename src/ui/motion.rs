//! The interface's transitions: cards that open and close, tabs that change,
//! switches that flip. All short, and asking for frames only while they run:
//! a window at rest is not repainted.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui;
use egui::emath::{TSTransform, easing};
use egui::{Id, Pos2, Rect, Vec2};

/// Cards, tabs.
const CARD: f32 = 0.16;
/// Switches, buttons.
const SWITCH: f32 = 0.12;
/// One turn of the "refresh" arrow.
const TURN: f64 = 0.6;
/// Size a card grows from.
const FROM_SCALE: f32 = 0.96;
/// How far a tab's content comes from.
const TAB_SLIDE: f32 = 18.0;
/// Opacity a tab's content starts at.
const FROM_OPACITY: f32 = 0.75;

/// The user's "disable animations" option.
static OFF: AtomicBool = AtomicBool::new(false);

/// Also rules egui's own fades (tooltips, menus), all in the main window.
pub fn set_enabled(ctx: &egui::Context, on: bool) {
    if OFF.swap(!on, Ordering::Relaxed) == on {
        let time = if on { egui::Style::default().animation_time } else { 0.0 };
        ctx.all_styles_mut(|style| style.animation_time = time);
    }
}

/// Whether the user lets things move.
pub fn enabled() -> bool {
    !OFF.load(Ordering::Relaxed)
}

/// How long the overlay and the mode banner take to come and go.
pub fn fade_time() -> std::time::Duration {
    std::time::Duration::from_secs_f32(lasting(CARD))
}

fn lasting(seconds: f32) -> f32 {
    if OFF.load(Ordering::Relaxed) { 0.0 } else { seconds }
}

/// A card over the window, while it is on screen.
#[derive(Clone, Copy)]
pub struct Card {
    /// How open it is, 0 to 1.
    pub t: f32,
    /// On its way out: it no longer listens.
    pub leaving: bool,
}

/// The card `id`, or none when it is closed.
pub fn window_card(ctx: &egui::Context, id: &str, open: bool) -> Option<Card> {
    let t = card(ctx, id, open);
    (open || t > 0.0).then_some(Card { t, leaving: !open })
}

/// How open a card is, 0 to 1. To be called on every frame, while it is
/// closed too: it then knows where to start from.
pub fn card(ctx: &egui::Context, id: &str, open: bool) -> f32 {
    let time = lasting(CARD);
    ctx.animate_bool_with_time_and_easing(Id::unique(("card", id)), open, time, easing::cubic_out)
}

/// How far a switch or a button is towards "on", 0 to 1.
pub fn toggle(ctx: &egui::Context, id: Id, on: bool) -> f32 {
    let time = lasting(SWITCH);
    ctx.animate_bool_with_time_and_easing(id.with("motion"), on, time, easing::quadratic_out)
}

/// Lays `add` out as a card `open` from 0 to 1: it fades in while growing to
/// its size around `rect`'s centre. Only what is painted moves.
pub fn grow<R>(ui: &mut egui::Ui, open: f32, rect: Rect, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if open >= 1.0 {
        return add(ui);
    }
    let scale = egui::lerp(FROM_SCALE..=1.0, open);
    let centre = rect.center().to_vec2();
    let transform = TSTransform::new(centre - centre * scale, scale);
    ui.with_visual_transform(transform, add).inner
}

/// A value that glides to `target`, or jumps there when `still`.
pub fn glide(ctx: &egui::Context, id: Id, target: f32, still: bool) -> f32 {
    ctx.animate_value_with_time(id, target, if still { 0.0 } else { lasting(SWITCH) })
}

/// Angle of an arrow that turns once when `clicked`, and for as long as
/// `busy`, always ending on a full turn.
pub fn spin(ctx: &egui::Context, id: Id, clicked: bool, busy: bool) -> f32 {
    let id = id.with("spin");
    let now = ctx.input(|i| i.time);
    let mut start = ctx.data(|d| d.get_temp::<f64>(id)).unwrap_or(f64::NEG_INFINITY);
    if clicked || (busy && now - start >= TURN) {
        start = now;
        ctx.data_mut(|d| d.insert_temp(id, start));
    }
    let part = ((now - start) / TURN) as f32;
    if part >= 1.0 || !enabled() {
        return 0.0;
    }
    ctx.request_repaint();
    easing::quadratic_in_out(part) * std::f32::consts::TAU
}

/// The tab shown, since when, and the side it comes from.
#[derive(Clone, Copy)]
struct Arrival {
    tab: usize,
    since: f64,
    side: f32,
}

/// Lays `add` out as the content of tab number `tab`, which slides in from the
/// side its button is on when it has just replaced another. Not when `still`.
/// It starts nearly whole: from nothing, every change of tab blinks.
pub fn tab<R>(
    ui: &mut egui::Ui,
    id: Id,
    tab: usize,
    still: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let (now, ahead) = ui.input(|i| (i.time, i.predicted_dt));
    let before = ui.data(|d| d.get_temp::<Arrival>(id));
    let arrival = match before {
        Some(a) if a.tab == tab && !still => a,
        Some(a) if !still => Arrival { tab, since: now, side: if tab > a.tab { 1.0 } else { -1.0 } },
        _ => Arrival { tab, since: f64::NEG_INFINITY, side: 0.0 },
    };
    ui.data_mut(|d| d.insert_temp(id, arrival));
    let time = lasting(CARD);
    let age = (now - arrival.since) as f32 + ahead;
    if age >= time {
        return add(ui);
    }
    ui.ctx().request_repaint();
    let t = easing::cubic_out(age / time);
    ui.multiply_opacity(egui::lerp(FROM_OPACITY..=1.0, t));
    let aside = Vec2::new(TAB_SLIDE * arrival.side * (1.0 - t), 0.0);
    ui.with_visual_transform(TSTransform::from_translation(aside), add).inner
}

/// Opacity of a note that goes in `left` seconds, and asks for the frames of
/// its end.
pub fn leaving(ctx: &egui::Context, left: f32) -> f32 {
    let time = lasting(CARD);
    if left < time {
        ctx.request_repaint();
        left / time
    } else {
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(left - time));
        1.0
    }
}

/// Over a card on its way out: its clicks do nothing any more.
pub fn shield(ui: &egui::Ui, id: &str, rect: Rect) {
    ui.interact(rect, Id::unique(("shield", id)), egui::Sense::click_and_drag());
}

/// The point `t` of the way from `a` to `b`.
pub fn between(a: Pos2, b: Pos2, t: f32) -> Pos2 {
    a + (b - a) * t
}
