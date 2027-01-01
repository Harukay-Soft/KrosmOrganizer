//! The first-launch card: what the app does and what to switch on for it to
//! work. Closed by its button (or Escape), then never shown again.

use std::sync::Arc;

use eframe::egui;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Galley, Rect, Sense, Vec2, pos2, vec2};
use rust_i18n::t;

use crate::app::App;
use crate::theme::{self, Theme};
use crate::ui::{motion, widgets};

const CARD_WIDTH: f32 = 470.0;
const PAD_X: f32 = 26.0;
const PAD_Y: f32 = 22.0;
const LOGO: f32 = 60.0;
const BUTTON_WIDTH: f32 = 230.0;
const BUTTON_HEIGHT: f32 = 38.0;
const BUTTON_GAP: f32 = 18.0;
/// The picture of a line and what it pushes the text by.
const PICTURE: f32 = 28.0;
const INDENT: f32 = 42.0;

/// One paragraph of the card: its text and the space above it. Centred, or
/// beside its picture.
struct Block {
    galley: Arc<Galley>,
    above: f32,
    picture: Option<&'static str>,
}

impl Block {
    fn height(&self) -> f32 {
        let text = self.galley.size().y;
        if self.picture.is_some() { text.max(PICTURE) } else { text }
    }
}

/// Laid out rather than left to egui so that the card, and the window under
/// it, take exactly their height in every language.
fn blocks(ctx: &egui::Context, theme: Theme) -> Vec<Block> {
    let strong = theme::text_primary(theme);
    let soft = theme::text_secondary(theme);
    let wrap = CARD_WIDTH - 2.0 * PAD_X;
    let centred = |text: &str, size: f32, color: Color32, above: f32| {
        let font = egui::FontId::proportional(size);
        let mut job = LayoutJob::simple(text.to_owned(), font, color, wrap);
        job.halign = egui::Align::Center;
        Block { galley: ctx.fonts_mut(|f| f.layout_job(job)), above, picture: None }
    };
    // What to do in white, why below it.
    let line = |picture: &'static str, what: &str, why: &str, above: f32| {
        let format = |size, color| TextFormat::simple(egui::FontId::proportional(size), color);
        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap - INDENT;
        job.append(&format!("{what}\n"), 0.0, format(15.0, strong));
        job.append(why, 0.0, format(13.0, soft));
        Block { galley: ctx.fonts_mut(|f| f.layout_job(job)), above, picture: Some(picture) }
    };
    let lavender = widgets::lavender(theme);
    vec![
        centred(&t!("welcome.title"), 21.0, strong, 8.0),
        centred(&t!("welcome.intro"), 13.5, soft, 4.0),
        centred(&t!("welcome.start").to_uppercase(), 13.0, lavender, 18.0),
        line("launch", &t!("welcome.games"), &t!("welcome.games_why"), 10.0),
        line("shortcuts", &t!("welcome.keys"), &t!("welcome.keys_why"), 11.0),
        line("accept", &t!("welcome.enable"), &t!("welcome.enable_why"), 11.0),
        centred(&t!("welcome.setup").to_uppercase(), 13.0, lavender, 18.0),
        line("autofocus", &t!("welcome.game"), &t!("welcome.game_why"), 10.0),
        line("message", &t!("welcome.windows"), &t!("welcome.windows_why"), 11.0),
        centred(&t!("welcome.privacy"), 12.5, widgets::accent(theme), 18.0),
    ]
}

fn height_of(blocks: &[Block]) -> f32 {
    let text: f32 = blocks.iter().map(|b| b.above + b.height()).sum();
    PAD_Y + LOGO + text + BUTTON_GAP + BUTTON_HEIGHT + PAD_Y
}

/// Height of the card, for `App::apply_dynamic_height`.
pub fn card_height(ctx: &egui::Context) -> f32 {
    height_of(&blocks(ctx, Theme::Dark))
}

pub fn draw(ctx: &egui::Context, app: &mut App) {
    let Some(shown) = motion::window_card(ctx, "welcome", app.welcome_open()) else { return };
    let theme = app.theme();
    if !shown.leaving && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.close_welcome();
    }

    let mut blocks = blocks(ctx, theme);
    let logo = app.about_icon().map(egui::TextureHandle::id);
    let screen_rect = ctx.content_rect();
    // A small screen keeps the window short: the gaps give way first, so
    // that the button stays in reach.
    let gaps: f32 = blocks.iter().map(|b| b.above).sum();
    let over = height_of(&blocks) - screen_rect.height();
    if over > 0.0 {
        let keep = (1.0 - over / gaps).max(0.2);
        blocks.iter_mut().for_each(|b| b.above *= keep);
    }
    let card = Rect::from_center_size(screen_rect.center(), vec2(CARD_WIDTH, height_of(&blocks)));
    let mut close = false;
    egui::Area::new(egui::Id::unique("welcome"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen_rect.left_top())
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.multiply_opacity(shown.t);
            // Swallows every click around the card: only the button closes it.
            // It covers the title bar, so it takes over moving the window.
            let drag = ui.interact(
                screen_rect,
                egui::Id::unique("welcome_backdrop"),
                Sense::click_and_drag(),
            );
            if drag.drag_started() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            ui.painter().rect_filled(screen_rect, 0.0, widgets::backdrop(theme));
            motion::grow(ui, shown.t, card, |ui| {
                let painter = ui.painter();
                painter.add(widgets::card(theme, card));
                let (x, middle) = (card.left() + PAD_X, card.center().x);
                let mut y = card.top() + PAD_Y;
                if let Some(logo) = logo {
                    let spot = pos2(middle, y + LOGO / 2.0);
                    let spot = Rect::from_center_size(spot, Vec2::splat(LOGO));
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    painter.image(logo, spot, uv, Color32::WHITE);
                }
                y += LOGO;
                for block in blocks {
                    y += block.above;
                    let (height, text) = (block.height(), block.galley.size().y);
                    if let Some(picture) = block.picture {
                        let spot = pos2(x + PICTURE / 2.0, y + height / 2.0);
                        let spot = Rect::from_center_size(spot, Vec2::splat(PICTURE));
                        widgets::paint_glyph(ui, picture, spot, 1.0);
                        let at = pos2(x + INDENT, y + (height - text) / 2.0);
                        painter.galley(at, block.galley, Color32::WHITE);
                    } else {
                        painter.galley(pos2(middle, y), block.galley, Color32::WHITE);
                    }
                    y += height;
                }

                let button = Rect::from_center_size(
                    pos2(middle, y + BUTTON_GAP + BUTTON_HEIGHT / 2.0),
                    vec2(BUTTON_WIDTH, BUTTON_HEIGHT),
                );
                let id = egui::Id::unique("welcome_ok");
                close = widgets::card_button(ui, theme, button, id, &t!("welcome.ok"), true).clicked();
            });
            if shown.leaving {
                motion::shield(ui, "welcome", screen_rect);
            }
        });

    if close && !shown.leaving {
        app.close_welcome();
    }
}
