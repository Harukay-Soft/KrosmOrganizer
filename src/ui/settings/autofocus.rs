//! "Rétro" tab of the settings card: autofocus and auto-accept on the left,
//! move mode on the right. And the "Dofus 3" tab, quest mode, which is
//! move mode for that game. Which notifications bring which character
//! forward is chosen on the main screen, row by row.

use std::borrow::Cow;

use eframe::egui;
use rust_i18n::t;

use super::{action_row, help_mark, more, option_content, step_button, OPTION_MARGIN, ROW_GAP};
use crate::app::App;
use crate::banner;
use crate::dofus::Game;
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

/// A mode's switch, shortcut, delay and banner, in one pane.
fn draw_mode(ui: &mut egui::Ui, theme: Theme, app: &mut App, mode: Mode) {
    widgets::section(ui, widgets::game_color(theme, mode.game()), &mode.title());
    ui.add_space(4.0);
    widgets::pane(ui, theme, OPTION_MARGIN, |ui| {
        ui.set_width(ui.available_width());
        with_more(ui, theme, tile_text(mode.hint(), theme), &t!("move.more"));
        ui.add_space(5.0);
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
            let (text, color) = if !app.is_active() {
                (t!("move.need_active"), theme::text_secondary(theme))
            } else {
                let text = if on { t!("move.state_on") } else { t!("move.state_off") };
                (text, widgets::state_color(on))
            };
            ui.label(egui::RichText::new(text).size(13.0).strong().color(color));
        });
        ui.add_space(5.0);
        setting(ui, theme, &t!("move.shortcut"), |ui| {
            let binding = app.binding_for(&mode.target());
            let conflicts = app.conflicting_triggers();
            let conflict = binding.is_some_and(|t| conflicts.contains(&t));
            if binding_pill(ui, theme, binding, conflict).clicked() {
                app.bind_target(mode.target());
            }
        });
        ui.add_space(4.0);
        setting(ui, theme, &t!("move.delay"), |ui| {
            let ms = app.mode_delay_ms(mode);
            if ui.add_enabled(ms < movemode::DELAY_MAX, step_button("+")).clicked() {
                app.set_mode_delay_ms(mode, ms + movemode::DELAY_STEP);
            }
            ui.label(plain(format!("{ms} ms"), theme));
            if ui.add_enabled(ms > movemode::DELAY_MIN, step_button("\u{2212}")).clicked() {
                app.set_mode_delay_ms(mode, ms - movemode::DELAY_STEP);
            }
        });
        line(ui);
        let mut show = app.mode_overlay(mode);
        let (label, hint) = (t!("move.banner"), t!("move.banner_hint"));
        if option_content(ui, theme, mode.picture(), &mut show, &label, &hint) {
            app.set_mode_overlay(mode, show);
        }
        ui.add_space(3.0);
        draw_banners(ui, theme, mode, show);
    });
}

/// The mode's banner as it will show, on and off: side by side, or one under
/// the other where that would make them too small to read. Sunk in the pane
/// and captioned, for nobody to take them for buttons.
fn draw_banners(ui: &mut egui::Ui, theme: Theme, mode: Mode, shown: bool) {
    const GAP: f32 = 8.0;
    let most = banner::WIDTH as f32;
    let sunk = egui::Frame::new()
        .fill(egui::Color32::from_black_alpha(90))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(8, 4));
    sunk.show(ui, |ui| {
        let room = ui.available_width();
        ui.set_width(room);
        let beside = (room - GAP) / 2.0 > 0.6 * most;
        let width = (if beside { (room - GAP) / 2.0 } else { room }).min(0.72 * most);
        let size = egui::vec2(width, width * banner::LINE_HEIGHT as f32 / most);
        let faded = egui::Color32::WHITE.gamma_multiply(if shown { 1.0 } else { 0.4 });
        ui.spacing_mut().item_spacing = egui::vec2(GAP, 1.0);
        ui.spacing_mut().interact_size.y = size.y;
        let draw = |ui: &mut egui::Ui| {
            for on in [true, false] {
                if let Some(texture) = banner_texture(ui.ctx(), mode, on, size) {
                    ui.add(egui::Image::new((texture.id(), size)).tint(faded));
                }
            }
        };
        ui.vertical_centered(|ui| {
            ui.label(small(t!("move.banner_preview"), theme));
            if beside {
                ui.horizontal(|ui| {
                    ui.add_space((room - 2.0 * width - GAP) / 2.0);
                    draw(ui);
                });
            } else {
                draw(ui);
            }
        });
    });
}

/// Drawn once for each size and language.
fn banner_texture(ctx: &egui::Context, mode: Mode, on: bool, size: egui::Vec2) -> Option<egui::TextureHandle> {
    let pixels = (size * ctx.pixels_per_point()).round();
    let (width, height) = (pixels.x as u32, pixels.y as u32);
    let line = mode.line(on);
    let id = egui::Id::unique(("mode-banner", mode as usize, on));
    let drawn_for = (width, line.text.clone());
    type Kept = ((u32, String), egui::TextureHandle);
    if let Some((same, texture)) = ctx.data(|d| d.get_temp::<Kept>(id))
        && same == drawn_for
    {
        return Some(texture);
    }
    let mut picture = platform::mode_banner(&line, width, height)?;
    for pixel in picture.bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let image = egui::ColorImage::from_rgba_premultiplied(
        [picture.width as usize, picture.height as usize],
        &picture.bgra,
    );
    let texture = ctx.load_texture("mode-banner", image, widgets::SMOOTH);
    ctx.data_mut(|d| d.insert_temp::<Kept>(id, (drawn_for, texture.clone())));
    Some(texture)
}

/// Between two parts of a pane.
fn line(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(6.0);
}

/// A name on the left, its control on the right.
fn setting(ui: &mut egui::Ui, theme: Theme, name: &str, control: impl FnOnce(&mut egui::Ui)) {
    // As high as the controls, for the name to be level with them.
    ui.spacing_mut().interact_size.y = 26.0;
    ui.horizontal(|ui| {
        ui.label(plain(name, theme));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

/// `text`, with a "?" at its right for the rest.
fn with_more(ui: &mut egui::Ui, theme: Theme, text: egui::RichText, rest: &str) {
    ui.horizontal_top(|ui| {
        let width = ui.available_width() - 26.0;
        ui.allocate_ui(egui::vec2(width, 0.0), |ui| {
            ui.set_width(width);
            ui.add(egui::Label::new(text).wrap());
        });
        more(ui, theme, rest);
    });
}

/// The "Dofus 3" tab: quest mode, as wide as the card.
pub fn draw_quest(ui: &mut egui::Ui, theme: Theme, app: &mut App) {
    draw_mode(ui, theme, app, Mode::Quest);
}

/// An explanation on a tile of its own: in the full text colour, to be read.
fn tile_text(text: impl Into<String>, theme: Theme) -> egui::RichText {
    egui::RichText::new(text).size(12.0).color(theme::text_primary(theme))
}

fn plain(text: impl Into<String>, theme: Theme) -> egui::RichText {
    egui::RichText::new(text).size(14.0).color(theme::text_primary(theme))
}

pub fn draw(ui: &mut egui::Ui, theme: Theme, app: &mut App) {
    if !platform::HAS_MOVE_MODE {
        draw_autofocus(ui, theme, app, 0.0);
        return;
    }
    let app = std::cell::RefCell::new(app);
    widgets::even_columns(
        ui,
        "retro",
        |ui, extra| draw_autofocus(ui, theme, &mut app.borrow_mut(), extra),
        |ui, extra| {
            let app = &mut app.borrow_mut();
            draw_mode(ui, theme, app, Mode::Move);
            if platform::HAS_MAXIMIZE {
                ui.add_space(ROW_GAP);
                let mut maximize = app.maximize_retro();
                let (label, hint) = (t!("autofocus.maximize"), t!("autofocus.maximize_hint"));
                widgets::pane(ui, theme, OPTION_MARGIN, |ui| {
                    if option_content(ui, theme, "maximize", &mut maximize, &label, &hint) {
                        app.set_maximize_retro(maximize);
                    }
                    ui.add_space(extra);
                });
            }
        },
    );
}

/// `extra`: what the column needs to end level with the other one, shared
/// between its gaps rather than left empty at the bottom.
fn draw_autofocus(ui: &mut egui::Ui, theme: Theme, app: &mut App, extra: f32) {
    let mut prefs = app.autofocus().clone();
    let air = extra / 7.0;
    widgets::section(ui, widgets::game_color(theme, Game::Retro), &t!("autofocus.title"));
    ui.add_space(4.0);
    // What a request or a message does, all from the game's notifications.
    widgets::pane(ui, theme, OPTION_MARGIN, |ui| {
        ui.set_width(ui.available_width());
        for (n, text) in [t!("autofocus.hint"), t!("autofocus.need"), t!("autofocus.per_row")]
            .into_iter()
            .enumerate()
        {
            ui.add_space(if n > 0 { 3.0 + air } else { 0.0 });
            ui.label(tile_text(text, theme));
        }
        ui.add_space(air);
        line(ui);
        ui.add_space(air);
        let (label, hint) = (t!("autofocus.accept"), t!("autofocus.accept_hint"));
        option_content(ui, theme, "accept", &mut prefs.auto_accept, &label, &hint);
        ui.add_space(3.0 + air);
        ui.horizontal(|ui| {
            ui.add_space(38.0);
            ui.add_enabled_ui(prefs.auto_accept, |ui| {
                widgets::switch(ui, &mut prefs.return_to_sender);
                ui.label(plain(t!("autofocus.return"), theme));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                more(ui, theme, &t!("autofocus.accept_more"));
            });
        });
    });
    ui.add_space(ROW_GAP);
    // What becomes of the notifications, in Dofus then in Windows.
    widgets::pane(ui, theme, OPTION_MARGIN, |ui| {
        let (label, hint) = (t!("autofocus.remove"), t!("autofocus.remove_hint"));
        option_content(ui, theme, "message", &mut prefs.remove_notification, &label, &hint);
        ui.add_space(6.0 + air);
        ui.label(tile_text(t!("autofocus.dnd_why"), theme));
        ui.add_space(5.0 + air);
        ui.horizontal(|ui| {
            let size = egui::vec2(ui.available_width() - 26.0, 32.0);
            let open = ui.allocate_ui(size, |ui| {
                action_row(ui, theme, &t!("autofocus.dnd_open"), "\u{2699}", true)
            });
            if open.inner.clicked() {
                platform::open_notification_settings();
            }
            help_mark(ui, theme).on_hover_ui(|ui| draw_windows_settings(ui, theme));
        });
        draw_last_notification(ui, theme, app);
    });
    app.set_autofocus(prefs);
}

/// What to turn on in Windows, as a small picture of its settings: in the
/// system's own greys, under a window's title bar, for nobody to take it for
/// this program's switches.
fn draw_windows_settings(ui: &mut egui::Ui, theme: Theme) {
    const WIDTH: f32 = 262.0;
    const BAR: f32 = 22.0;
    const ROW: f32 = 30.0;
    const PAD: f32 = 5.0;
    let gray = egui::Color32::from_gray;
    let font = egui::FontId::proportional;
    ui.set_width(WIDTH);
    ui.label(tile_text(t!("autofocus.windows_both"), theme));
    ui.add_space(4.0);
    let size = egui::vec2(WIDTH, BAR + 2.0 * (ROW + PAD));
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();
    painter.rect(rect, 6.0, gray(0x1C), egui::Stroke::new(1.0, gray(0x78)), egui::StrokeKind::Inside);
    let bar = egui::Rect::from_min_size(rect.min, egui::vec2(WIDTH, BAR));
    let left = egui::Align2::LEFT_CENTER;
    let title = bar.left_center() + egui::vec2(9.0, 0.0);
    painter.text(title, left, t!("autofocus.windows_preview"), font(11.0), gray(0xB8));
    // The window's three buttons.
    let line = egui::Stroke::new(1.0, gray(0xB8));
    let at = |n: f32| bar.right_center() - egui::vec2(12.0 + 17.0 * n, 0.0);
    let (d, close) = (3.0, at(0.0));
    painter.line_segment([close + egui::vec2(-d, -d), close + egui::vec2(d, d)], line);
    painter.line_segment([close + egui::vec2(-d, d), close + egui::vec2(d, -d)], line);
    let square = egui::Rect::from_center_size(at(1.0), egui::Vec2::splat(2.0 * d));
    painter.rect_stroke(square, 0.0, line, egui::StrokeKind::Middle);
    painter.line_segment([at(2.0) - egui::vec2(d, 0.0), at(2.0) + egui::vec2(d, 0.0)], line);
    for (n, (picture, label)) in [
        ("bell", t!("autofocus.windows_notif")),
        ("bell_quiet", t!("autofocus.windows_dnd")),
    ]
    .into_iter()
    .enumerate()
    {
        let top = bar.bottom() + n as f32 * (ROW + PAD);
        let row = egui::Rect::from_min_size(
            egui::pos2(rect.left() + PAD, top),
            egui::vec2(WIDTH - 2.0 * PAD, ROW),
        );
        painter.rect_filled(row, 4.0, gray(0x33));
        let icon = egui::Rect::from_center_size(row.left_center() + egui::vec2(16.0, 0.0), egui::Vec2::splat(16.0));
        widgets::paint_glyph(ui, picture, icon, 1.0);
        painter.text(row.left_center() + egui::vec2(32.0, 0.0), left, label, font(13.0), gray(0xFF));
        // Windows' own switch, on.
        let knob = egui::Rect::from_center_size(row.right_center() - egui::vec2(23.0, 0.0), egui::vec2(28.0, 14.0));
        painter.rect_filled(knob, 7.0, egui::Color32::from_rgb(0x4C, 0xC2, 0xFF));
        painter.circle_filled(knob.right_center() - egui::vec2(7.0, 0.0), 4.5, egui::Color32::BLACK);
        let state = knob.left_center() - egui::vec2(7.0, 0.0);
        painter.text(state, egui::Align2::RIGHT_CENTER, t!("autofocus.windows_on"), font(11.5), gray(0xD8));
    }
    ui.add_space(4.0);
    ui.label(small(t!("autofocus.windows_real"), theme));
}

/// What the last notification led to, if any came.
fn draw_last_notification(ui: &mut egui::Ui, theme: Theme, app: &App) {
    let status = app.notify();
    if status.access() == Access::Denied {
        ui.add_space(5.0);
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
        ui.add_space(5.0);
        ui.label(small(line, theme));
    }
}
