//! The update check's two surfaces: the one-time question over the main
//! view, and the banner announcing a newer release.

use std::sync::Arc;

use eframe::egui;
use egui::{
    Color32, CornerRadius, Frame, Galley, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
    pos2, vec2,
};
use rust_i18n::t;

use crate::app::{App, UpdateStatus};
use crate::theme::{self, Theme};
use crate::ui::widgets;

const CARD_WIDTH: f32 = 300.0;
const PAD_X: f32 = 18.0;
const PAD_Y: f32 = 16.0;
const TITLE_GAP: f32 = 8.0;
const BODY_GAP: f32 = 16.0;
const BUTTON_HEIGHT: f32 = 30.0;
const BUTTON_GAP: f32 = 8.0;

const BANNER_BUTTON_HEIGHT: f32 = 24.0;
const BANNER_GAP_BELOW: f32 = 10.0;

/// Title and body, wrapped to the card. Laid out rather than left to egui
/// so that the card, and the window under it, take exactly their height
/// in every language.
fn prompt_text(
    ctx: &egui::Context,
    theme: Theme,
    title: String,
    body: String,
) -> (Arc<Galley>, Arc<Galley>) {
    let wrap = CARD_WIDTH - 2.0 * PAD_X;
    ctx.fonts_mut(|f| {
        (
            f.layout(
                title,
                egui::FontId::proportional(16.0),
                theme::text_primary(theme),
                wrap,
            ),
            f.layout(
                body,
                egui::FontId::proportional(13.5),
                theme::text_secondary(theme),
                wrap,
            ),
        )
    })
}

fn card_height(title: &Galley, body: &Galley) -> f32 {
    PAD_Y + title.size().y + TITLE_GAP + body.size().y + BODY_GAP + BUTTON_HEIGHT + PAD_Y
}

fn update_text(ctx: &egui::Context, theme: Theme) -> (Arc<Galley>, Arc<Galley>) {
    let title = t!("update.prompt_title").to_string();
    prompt_text(ctx, theme, title, t!("update.prompt_body").to_string())
}

fn tray_text(ctx: &egui::Context, theme: Theme) -> (Arc<Galley>, Arc<Galley>) {
    let title = t!("tray_prompt.title").to_string();
    prompt_text(ctx, theme, title, t!("tray_prompt.body").to_string())
}

/// Height of the question's card, for `App::apply_dynamic_height`.
pub fn prompt_card_height(ctx: &egui::Context) -> f32 {
    let (title, body) = update_text(ctx, Theme::Dark);
    card_height(&title, &body)
}

pub fn tray_card_height(ctx: &egui::Context) -> f32 {
    let (title, body) = tray_text(ctx, Theme::Dark);
    card_height(&title, &body)
}

/// The question, while the config holds no answer. "Yes" is the highlighted
/// button, but nothing is checked without that click: Escape answers "no".
pub fn draw_prompt(ctx: &egui::Context, app: &mut App) {
    if !app.update_prompt_open() {
        return;
    }
    let theme = app.theme();
    let text = update_text(ctx, theme);
    let labels = (t!("update.prompt_no"), t!("update.prompt_yes"));
    if let Some(check) = question(ctx, theme, "update_prompt", text, labels) {
        app.answer_update_prompt(ctx, check);
    }
}

/// The offer to hide in the notification area, at the first activation.
pub fn draw_tray_prompt(ctx: &egui::Context, app: &mut App) {
    if !app.tray_prompt_open() {
        return;
    }
    let theme = app.theme();
    let text = tray_text(ctx, theme);
    let labels = (t!("tray_prompt.no"), t!("tray_prompt.yes"));
    if let Some(accept) = question(ctx, theme, "tray_prompt", text, labels) {
        app.answer_tray_prompt(ctx, accept);
    }
}

/// A card over the whole window with two buttons. `Some(true)` for the
/// highlighted one; Escape answers the other.
fn question(
    ctx: &egui::Context,
    theme: Theme,
    id: &str,
    (title, body): (Arc<Galley>, Arc<Galley>),
    (no_label, yes_label): (std::borrow::Cow<'_, str>, std::borrow::Cow<'_, str>),
) -> Option<bool> {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(false);
    }

    let screen_rect = ctx.content_rect();
    let card = Rect::from_center_size(
        screen_rect.center(),
        vec2(CARD_WIDTH, card_height(&title, &body)),
    );
    let (backdrop, card_bg, card_border) = match theme {
        Theme::Dark | Theme::Black => (
            Color32::from_rgba_unmultiplied(0x05, 0x08, 0x18, 0xCC),
            theme::BG_ROW_DARK,
            theme::BORDER_STRONG_DARK,
        ),
        Theme::Light => (
            Color32::from_rgba_unmultiplied(0xCB, 0xD5, 0xEE, 0xCC),
            theme::BG_ROW_LIGHT,
            theme::BORDER_STRONG_LIGHT,
        ),
    };

    let mut answer = None;
    egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Foreground)
        .fixed_pos(screen_rect.left_top())
        .show(ctx, |ui| {
            // Swallows every click around the card: only a button answers.
            // It covers the title bar, so it takes over moving the window.
            let drag = ui.interact(
                screen_rect,
                egui::Id::unique((id, "backdrop")),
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
            let (title_h, body_h) = (title.size().y, body.size().y);
            painter.galley(pos2(x, y), title, theme::text_primary(theme));
            y += title_h + TITLE_GAP;
            painter.galley(pos2(x, y), body, theme::text_secondary(theme));
            y += body_h + BODY_GAP;

            let width = (CARD_WIDTH - 2.0 * PAD_X - BUTTON_GAP) / 2.0;
            let no = Rect::from_min_size(pos2(x, y), vec2(width, BUTTON_HEIGHT));
            let yes = no.translate(vec2(width + BUTTON_GAP, 0.0));
            if prompt_button(ui, theme, no, (id, "no"), &no_label, false).clicked() {
                answer = Some(false);
            }
            if prompt_button(ui, theme, yes, (id, "yes"), &yes_label, true)
                .clicked()
            {
                answer = Some(true);
            }
        });

    answer
}

fn prompt_button(
    ui: &mut egui::Ui,
    theme: Theme,
    rect: Rect,
    id: (&str, &str),
    label: &str,
    primary: bool,
) -> egui::Response {
    let response = ui.interact(rect, egui::Id::unique(id), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let (bg, txt, border) = if primary {
        let (bg, txt) = theme::button_primary(theme);
        let bg = if hovered {
            match theme {
                Theme::Dark | Theme::Black => Color32::from_rgb(0xE4, 0xF0, 0xFF),
                Theme::Light => Color32::from_rgb(0x24, 0x30, 0x5A),
            }
        } else {
            bg
        };
        (bg, txt, Color32::TRANSPARENT)
    } else {
        refusal_palette(theme, hovered)
    };
    let painter = ui.painter();
    painter.rect(rect, 6.0, bg, Stroke::new(1.0, border), StrokeKind::Inside);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(14.0),
        txt,
    );
    response
}

/// `(bg, text, border)` of "No": a quiet dark red.
fn refusal_palette(theme: Theme, hovered: bool) -> (Color32, Color32, Color32) {
    match theme {
        Theme::Dark | Theme::Black => (
            if hovered {
                Color32::from_rgb(0x5A, 0x24, 0x33)
            } else {
                Color32::from_rgb(0x44, 0x1B, 0x28)
            },
            theme::TEXT_PRIMARY_DARK,
            Color32::from_rgb(0x7C, 0x36, 0x45),
        ),
        Theme::Light => (
            if hovered {
                Color32::from_rgb(0xEF, 0xC4, 0xC9)
            } else {
                Color32::from_rgb(0xF5, 0xD8, 0xDB)
            },
            theme::TEXT_PRIMARY_LIGHT,
            Color32::from_rgb(0xC0, 0x7A, 0x82),
        ),
    }
}

/// One row while a newer release is known: its version, a button installing
/// it, and a cross hiding the row until next launch.
pub fn draw_banner(ui: &mut egui::Ui, app: &mut App) {
    let Some(release) = app.update_available() else {
        return;
    };
    let status = app.update_status();
    let version = release.version.to_string();
    let (text, button) = match status {
        UpdateStatus::Installing => (
            t!("update.installing", percent = app.install_percent()),
            None,
        ),
        UpdateStatus::InstallFailed => (t!("update.failed"), Some(t!("update.download"))),
        _ => (
            t!("update.available", version = version),
            Some(t!("update.install")),
        ),
    };
    let theme = app.theme();
    let accent = match theme {
        Theme::Dark | Theme::Black => theme::ACTIVE_DARK,
        Theme::Light => theme::ACTIVE_LIGHT,
    };
    let bg = match theme {
        Theme::Dark | Theme::Black => theme::BG_ROW_DARK,
        Theme::Light => theme::BG_ROW_LIGHT,
    };
    let mut act = false;
    let mut dismiss = false;
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(6))
        .stroke(Stroke::new(1.0, accent))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            // The frame already took its margins out of the width: the row
            // fills what is left, as wide as the account rows.
            let row = vec2(ui.available_width(), BANNER_BUTTON_HEIGHT);
            ui.allocate_ui_with_layout(row, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(text)
                        .size(13.5)
                        .color(theme::text_primary(theme)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // A download under way can't be hidden: it ends in a restart.
                    if status != UpdateStatus::Installing {
                        dismiss = dismiss_button(ui, theme)
                            .on_hover_text(t!("update.dismiss"))
                            .clicked();
                    }
                    if let Some(label) = &button {
                        let mut response = banner_button(ui, theme, label);
                        if status != UpdateStatus::InstallFailed {
                            response = response.on_hover_text(t!("update.install_hint"));
                        }
                        act = response.clicked();
                    }
                });
            });
            if status == UpdateStatus::Installing {
                ui.add_space(6.0);
                widgets::progress_bar(ui, theme, app.install_percent());
            }
        });
    ui.add_space(BANNER_GAP_BELOW);
    if act {
        if status == UpdateStatus::InstallFailed {
            let _ = webbrowser::open(&release.version.release_page());
        } else {
            let ctx = ui.ctx().clone();
            app.install_update(&ctx);
        }
    }
    if dismiss {
        app.dismiss_update();
    }
}

fn banner_button(ui: &mut egui::Ui, theme: Theme, label: &str) -> egui::Response {
    let (bg, txt) = theme::button_primary(theme);
    let label = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(13.5),
        txt,
    );
    let size = Vec2::new(label.size().x + 20.0, BANNER_BUTTON_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let bg = if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        match theme {
            Theme::Dark | Theme::Black => Color32::from_rgb(0xE4, 0xF0, 0xFF),
            Theme::Light => Color32::from_rgb(0x24, 0x30, 0x5A),
        }
    } else {
        bg
    };
    ui.painter().rect_filled(rect, 6.0, bg);
    ui.painter()
        .galley(rect.center() - label.size() / 2.0, label, txt);
    response
}

fn dismiss_button(ui: &mut egui::Ui, theme: Theme) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(18.0, BANNER_BUTTON_HEIGHT), Sense::click());
    let color = if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        theme::text_primary(theme)
    } else {
        theme::text_tertiary(theme)
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "\u{00D7}",
        egui::FontId::proportional(17.0),
        color,
    );
    response
}
