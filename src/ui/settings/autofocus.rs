//! "Rétro" tab of the settings card: move mode on the left, autofocus and
//! auto-accept on the right. And the "Dofus 3" tab, quest mode, which is
//! move mode for that game. Which notifications bring which character
//! forward is chosen on the main screen, row by row.

use std::borrow::Cow;

use eframe::egui;
use rust_i18n::t;

use super::{action_row, option_row, option_content, OPTION_MARGIN, step_button};
use crate::app::App;
use crate::movemode::{self, Mode};
use crate::platform;
use crate::ui::main_view::binding_pill;
use crate::notify::{Access, Kind, Outcome};
use crate::theme::{self, Theme};
use crate::ui::widgets;

pub(crate) fn full_label(kind: Kind) -> Cow<'static, str> {
    match kind {
        Kind::Combat => t!("autofocus.combat"),
        Kind::PrivateMessage => t!("autofocus.mp"),
        Kind::Group => t!("autofocus.group"),
        Kind::Trade => t!("autofocus.trade"),
        Kind::Craft => t!("autofocus.craft"),
        Kind::Challenge => t!("autofocus.challenge"),
        Kind::Perceptor => t!("autofocus.perceptor"),
    }
}

fn small(text: impl Into<String>, theme: Theme) -> egui::RichText {
    egui::RichText::new(text).size(12.0).color(theme::text_tertiary(theme))
}

/// A mode's switch and shortcut.
fn draw_mode_switch(ui: &mut egui::Ui, theme: Theme, app: &mut App, mode: Mode) {
    widgets::section(ui, theme, &mode.title());
    ui.add_space(4.0);
    widgets::pane(ui, theme, TILE, |ui| {
        ui.set_width(ui.available_width());
        ui.label(tile_text(mode.hint(), theme));
        ui.add_space(8.0);
        let on = movemode::is_active(mode);
        ui.horizontal(|ui| {
            let label = if on { t!("move.deactivate") } else { t!("move.activate") };
            let fill = if on { widgets::ON_FILL } else { widgets::OFF_FILL };
            let button = egui::Button::new(egui::RichText::new(label).color(egui::Color32::WHITE))
                .fill(fill)
                .min_size(egui::vec2(0.0, 28.0));
            if ui.add_enabled(app.is_active(), button).clicked() {
                movemode::toggle(mode);
            }
            let text = if on { t!("move.state_on") } else { t!("move.state_off") };
            let color = widgets::state_color(on);
            ui.label(egui::RichText::new(text).size(13.0).strong().color(color));
        });
        if !app.is_active() {
            ui.label(tile_text(t!("move.need_active"), theme));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(plain(t!("move.shortcut"), theme));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let binding = app.binding_for(&mode.target());
                let conflicts = app.conflicting_triggers();
                let conflict = binding.is_some_and(|t| conflicts.contains(&t));
                if binding_pill(ui, theme, binding, conflict).clicked() {
                    app.bind_target(mode.target());
                }
            });
        });
        ui.add_space(6.0);
        let other = match mode {
            Mode::Move => "Dofus 3".into(),
            Mode::Quest => t!("settings.tab_autofocus"),
        };
        ui.label(tile_text(t!("move.shared_key", tab = other), theme));
    });
}

/// A mode's indicator and delay.
fn draw_mode_options(ui: &mut egui::Ui, theme: Theme, app: &mut App, mode: Mode) {
    let mut show = app.mode_overlay(mode);
    let label = t!("move.overlay");
    if option_row(ui, theme, mode.picture(), &mut show, &label, &t!("move.overlay_hint")) {
        app.set_mode_overlay(mode, show);
    }
    ui.add_space(10.0);
    widgets::pane(ui, theme, TILE, |ui| {
        ui.set_width(ui.available_width());
        // The label gets its own line: with the stepper it doesn't fit in
        // every language.
        ui.label(plain(t!("move.delay"), theme));
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ms = app.mode_delay_ms(mode);
                if ui.add_enabled(ms < movemode::DELAY_MAX, step_button("+")).clicked() {
                    app.set_mode_delay_ms(mode, ms + movemode::DELAY_STEP);
                }
                ui.label(plain(format!("{ms} ms"), theme));
                if ui.add_enabled(ms > movemode::DELAY_MIN, step_button("\u{2212}")).clicked() {
                    app.set_mode_delay_ms(mode, ms - movemode::DELAY_STEP);
                }
            });
        });
    });
}

/// The "Dofus 3" tab: quest mode, its switch on the left and its options on
/// the right.
pub fn draw_quest(ui: &mut egui::Ui, theme: Theme, app: &mut App) {
    let app = std::cell::RefCell::new(app);
    widgets::two_columns(
        ui,
        |ui| draw_mode_switch(ui, theme, &mut app.borrow_mut(), Mode::Quest),
        |ui| draw_mode_options(ui, theme, &mut app.borrow_mut(), Mode::Quest),
    );
}

/// An explanation on a tile of its own: in the full text colour, to be read.
fn tile_text(text: impl Into<String>, theme: Theme) -> egui::RichText {
    egui::RichText::new(text).size(12.0).color(theme::text_primary(theme))
}

/// Inside margin of the tab's tiles, that of the option rows.
const TILE: egui::Margin = egui::Margin::symmetric(12, 11);

/// Between the autofocus tiles: tight, so that the last one needs no scrolling.
const TILE_GAP: f32 = 7.0;

fn plain(text: impl Into<String>, theme: Theme) -> egui::RichText {
    egui::RichText::new(text).size(14.0).color(theme::text_primary(theme))
}

pub fn draw(ui: &mut egui::Ui, theme: Theme, app: &mut App) {
    if !platform::HAS_MOVE_MODE {
        draw_autofocus(ui, theme, app);
        return;
    }
    let app = std::cell::RefCell::new(app);
    widgets::two_columns(
        ui,
        |ui| {
            let app = &mut app.borrow_mut();
            draw_mode_switch(ui, theme, app, Mode::Move);
            ui.add_space(10.0);
            draw_mode_options(ui, theme, app, Mode::Move);
            // Not an autofocus option: here, where the column has room.
            if platform::HAS_MAXIMIZE {
                ui.add_space(TILE_GAP);
                let mut maximize = app.maximize_retro();
                let label = t!("autofocus.maximize");
                let hint = t!("autofocus.maximize_hint");
                if option_row(ui, theme, "maximize", &mut maximize, &label, &hint) {
                    app.set_maximize_retro(maximize);
                }
            }
        },
        |ui| draw_autofocus(ui, theme, &mut app.borrow_mut()),
    );
}

fn draw_autofocus(ui: &mut egui::Ui, theme: Theme, app: &mut App) {
    let mut prefs = app.autofocus().clone();
    widgets::section(ui, theme, &t!("autofocus.title"));
    ui.add_space(4.0);
    widgets::pane(ui, theme, TILE, |ui| {
        ui.set_width(ui.available_width());
        ui.label(tile_text(t!("autofocus.hint"), theme));
        ui.add_space(3.0);
        ui.label(tile_text(t!("autofocus.need"), theme));
        ui.add_space(3.0);
        ui.label(tile_text(t!("autofocus.per_row"), theme));
    });
    ui.add_space(TILE_GAP);

    option_row(
        ui,
        theme,
        "message",
        &mut prefs.remove_notification,
        &t!("autofocus.remove"),
        &t!("autofocus.remove_hint"),
    );
    ui.add_space(TILE_GAP);
    widgets::pane(ui, theme, TILE, |ui| {
        ui.set_width(ui.available_width());
        ui.label(tile_text(t!("autofocus.dnd_why"), theme));
        ui.add_space(5.0);
        if action_row(ui, theme, &t!("autofocus.dnd_open"), "\u{2699}").clicked() {
            platform::open_notification_settings();
        }
    });
    ui.add_space(TILE_GAP);
    widgets::pane(ui, theme, OPTION_MARGIN, |ui| {
        option_content(
            ui,
            theme,
            "accept",
            &mut prefs.auto_accept,
            &t!("autofocus.accept"),
            &t!("autofocus.accept_hint"),
        );
        ui.add_space(3.0);
        ui.add_enabled_ui(prefs.auto_accept, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(38.0);
                widgets::switch(ui, &mut prefs.return_to_sender);
                ui.label(plain(t!("autofocus.return"), theme));
            });
        });
    });

    ui.add_space(12.0);
    let status = app.notify();
    if status.access() == Access::Denied {
        ui.label(small(t!("autofocus.denied"), theme));
    } else if let Some(last) = status.last() {
        let outcome = match last.outcome {
            Outcome::Accepted => t!("autofocus.accepted"),
            Outcome::Focused => t!("autofocus.focused"),
            Outcome::FocusRefused => t!("autofocus.refused"),
            Outcome::NoWindow => t!("autofocus.no_window"),
            Outcome::TurnedOff => t!("autofocus.off"),
        };
        let line = t!(
            "autofocus.last",
            kind = full_label(last.kind),
            name = last.character,
            outcome = outcome
        );
        ui.label(small(line, theme));
    }

    app.set_autofocus(prefs);
}
