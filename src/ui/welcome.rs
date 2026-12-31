//! The first-launch card: what the app does and what to switch on for it to
//! work. Closed by its button (or Escape), then never shown again.

use std::sync::Arc;

use eframe::egui;
use egui::{Color32, CornerRadius, Galley, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use rust_i18n::t;

use crate::app::App;
use crate::theme::{self, Theme};

const CARD_WIDTH: f32 = 420.0;
const PAD_X: f32 = 24.0;
const PAD_Y: f32 = 22.0;
const BUTTON_HEIGHT: f32 = 32.0;
const BUTTON_GAP: f32 = 24.0;
const BULLET_INDENT: f32 = 14.0;

/// One paragraph of the card: its text, the space above it, whether it is a
/// list item.
struct Block {
    galley: Arc<Galley>,
    above: f32,
    bullet: bool,
}

/// Laid out rather than left to egui so that the card, and the window under
/// it, take exactly their height in every language.
fn blocks(ctx: &egui::Context, theme: Theme) -> Vec<Block> {
    let title = theme::text_primary(theme);
    let body = theme::text_secondary(theme);
    let parts: [(String, f32, Color32, f32, bool); 12] = [
        (t!("welcome.title").to_string(), 18.0, title, 0.0, false),
        (t!("welcome.intro").to_string(), 13.5, body, 12.0, false),
        (t!("welcome.shortcuts").to_string(), 13.5, body, 18.0, true),
        (t!("welcome.overlay").to_string(), 13.5, body, 12.0, true),
        (t!("welcome.retro").to_string(), 13.5, body, 12.0, true),
        (t!("welcome.modes").to_string(), 13.5, body, 12.0, true),
        (t!("welcome.privacy").to_string(), 13.5, body, 12.0, true),
        (t!("welcome.enable").to_string(), 13.5, title, 24.0, false),
        (t!("welcome.setup").to_string(), 15.0, title, 24.0, false),
        (t!("welcome.game").to_string(), 13.5, body, 14.0, true),
        (t!("welcome.windows").to_string(), 13.5, body, 12.0, true),
        (t!("welcome.access").to_string(), 13.5, body, 12.0, true),
    ];
    let wrap = CARD_WIDTH - 2.0 * PAD_X;
    ctx.fonts_mut(|f| {
        parts
            .into_iter()
            .map(|(text, size, color, above, bullet)| {
                let width = if bullet { wrap - BULLET_INDENT } else { wrap };
                let galley = f.layout(text, egui::FontId::proportional(size), color, width);
                Block { galley, above, bullet }
            })
            .collect()
    })
}

fn height_of(blocks: &[Block]) -> f32 {
    let text: f32 = blocks.iter().map(|b| b.above + b.galley.size().y).sum();
    PAD_Y + text + BUTTON_GAP + BUTTON_HEIGHT + PAD_Y
}

/// Height of the card, for `App::apply_dynamic_height`.
pub fn card_height(ctx: &egui::Context) -> f32 {
    height_of(&blocks(ctx, Theme::Dark))
}

pub fn draw(ctx: &egui::Context, app: &mut App) {
    if !app.welcome_open() {
        return;
    }
    let theme = app.theme();
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.close_welcome();
        return;
    }

    let mut blocks = blocks(ctx, theme);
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
    let (backdrop, card_bg, card_border, accent) = match theme {
        Theme::Dark | Theme::Black => (
            Color32::from_rgba_unmultiplied(0x05, 0x08, 0x18, 0xE0),
            theme::BG_ROW_DARK,
            theme::BORDER_STRONG_DARK,
            theme::ACTIVE_DARK,
        ),
        Theme::Light => (
            Color32::from_rgba_unmultiplied(0xCB, 0xD5, 0xEE, 0xE0),
            theme::BG_ROW_LIGHT,
            theme::BORDER_STRONG_LIGHT,
            theme::ACTIVE_LIGHT,
        ),
    };

    let mut close = false;
    egui::Area::new(egui::Id::unique("welcome"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen_rect.left_top())
        .show(ctx, |ui| {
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
            let painter = ui.painter();
            painter.rect_filled(screen_rect, CornerRadius::same(14), backdrop);
            painter.rect(
                card,
                CornerRadius::same(10),
                card_bg,
                Stroke::new(1.0, card_border),
                StrokeKind::Inside,
            );
            let x = card.left() + PAD_X;
            let mut y = card.top() + PAD_Y;
            for Block { galley, above, bullet } in blocks {
                y += above;
                let height = galley.size().y;
                if bullet {
                    painter.circle_filled(pos2(x + 4.0, y + 8.0), 2.5, accent);
                    painter.galley(pos2(x + BULLET_INDENT, y), galley, Color32::WHITE);
                } else {
                    painter.galley(pos2(x, y), galley, Color32::WHITE);
                }
                y += height;
            }

            let button = Rect::from_min_size(
                pos2(x, y + BUTTON_GAP),
                vec2(CARD_WIDTH - 2.0 * PAD_X, BUTTON_HEIGHT),
            );
            let response = ui.interact(button, egui::Id::unique("welcome_ok"), Sense::click());
            let (mut bg, txt) = theme::button_primary(theme);
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                bg = match theme {
                    Theme::Dark | Theme::Black => Color32::from_rgb(0xE4, 0xF0, 0xFF),
                    Theme::Light => Color32::from_rgb(0x24, 0x30, 0x5A),
                };
            }
            ui.painter().rect_filled(button, 6.0, bg);
            ui.painter().text(
                button.center(),
                egui::Align2::CENTER_CENTER,
                t!("welcome.ok"),
                egui::FontId::proportional(14.5),
                txt,
            );
            close = response.clicked();
        });

    if close {
        app.close_welcome();
    }
}
