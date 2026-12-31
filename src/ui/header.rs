use eframe::egui;
use egui::{Sense, Stroke};
use rust_i18n::t;

use crate::app::App;
use crate::i18n::Lang;
use crate::platform;
use crate::theme::{self, Theme};
use crate::ui::widgets;

pub const HEIGHT: f32 = 42.0;
/// The content is centred between the window's rim above and the line that
/// closes the header below.
const ABOVE: f32 = 5.0;
const BELOW: f32 = 1.0;

pub fn draw(ui: &mut egui::Ui, app: &mut App) {
    let theme = app.theme();
    let ctx = ui.ctx().clone();
    let ctx = &ctx;
    egui::Panel::top("title_bar")
        .exact_size(HEIGHT)
        .frame(
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(0, 0)),
        )
        .show_separator_line(false)
        .show(ui, |ui| {
            let rect = ui.max_rect();
            let drag_response = ui.interact(
                rect,
                egui::Id::unique("title_bar_drag"),
                Sense::click_and_drag(),
            );
            if drag_response.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }

            widgets::separator(ui.painter(), theme, rect.x_range(), rect.bottom() - 1.0);
            let content = rect
                .with_min_y(rect.top() + ABOVE)
                .with_max_y(rect.bottom() - BELOW);
            ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(8.0);
                    let settings_resp = settings_button(ui, theme)
                        .on_hover_text(t!("header.tooltip_settings").to_string());
                    if settings_resp.clicked() {
                        app.open_settings();
                    }
                    ui.add_space(6.0);
                    title(ui, app, theme);

                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.add_space(6.0);
                            let close = titlebar_button(ui, "\u{00D7}", theme).on_hover_text(
                                if app.minimize_to_taskbar() {
                                    t!("header.tooltip_close")
                                } else {
                                    t!("header.tooltip_minimize")
                                }
                                .to_string(),
                            );
                            if close.clicked() {
                                app.close_button(ctx);
                            }
                            let mini = titlebar_button(ui, "\u{2013}", theme).on_hover_text(
                                if app.minimize_to_taskbar() {
                                    t!("header.tooltip_minimize_taskbar")
                                } else {
                                    t!("header.tooltip_minimize")
                                }
                                .to_string(),
                            );
                            if mini.clicked() {
                                app.request_minimize(ctx);
                            }
                            ui.add_space(2.0);
                            draw_theme_menu(ui, app, theme);
                            if platform::HAS_OVERLAY {
                                draw_overlay_eye(ui, app, theme);
                            }
                            draw_pin(ui, app, theme);
                            draw_lang_dropdown(ui, app, theme);
                        },
                    );
                });
            });
        });
}

/// The eye shows or hides the character overlay; crossed out when hidden.
fn draw_overlay_eye(ui: &mut egui::Ui, app: &mut App, theme: Theme) {
    let on = app.overlay_enabled();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 24.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 4.0, theme::hover_bg(theme));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let picture = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(22.0));
    widgets::paint_glyph(ui, if on { "eye" } else { "eye_off" }, picture, 1.0);
    let hint = if on { t!("header.tooltip_overlay_hide") } else { t!("header.tooltip_overlay_show") };
    if response.on_hover_text(hint.to_string()).clicked() {
        app.set_overlay_enabled(!on);
    }
}

/// The pin keeps the window above every other one; lit when it does.
fn draw_pin(ui: &mut egui::Ui, app: &mut App, theme: Theme) {
    let on = app.always_on_top();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 24.0), Sense::click());
    if on {
        let accent = widgets::accent(theme);
        ui.painter().rect(
            rect,
            6.0,
            accent.gamma_multiply(0.22),
            Stroke::new(1.5, accent),
            egui::StrokeKind::Inside,
        );
    }
    if response.hovered() {
        if !on {
            ui.painter().rect_filled(rect, 6.0, theme::hover_bg(theme));
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let picture = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(18.0));
    widgets::paint_glyph(ui, "on_top", picture, if on { 1.0 } else { 0.55 });
    let tip = if on { t!("header.tooltip_pin_off") } else { t!("header.tooltip_pin") };
    if response.on_hover_text(tip.to_string()).clicked() {
        let ctx = ui.ctx().clone();
        app.set_always_on_top(&ctx, !on);
    }
}

fn titlebar_button(ui: &mut egui::Ui, glyph: &str, theme: Theme) -> egui::Response {
    let size = egui::vec2(28.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 4.0, theme::hover_bg(theme));
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(15.0),
        theme::text_primary(theme),
    );
    response
}

/// Procedurally drawn gear (settings icon). Drawn rather than embedded
/// as SVG so the look stays consistent with the sun/moon theme button
/// and we don't ship an extra asset.
fn settings_button(ui: &mut egui::Ui, theme: Theme) -> egui::Response {
    let size = egui::vec2(36.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let accent = widgets::accent(theme);
    // A filled, rimmed key, so that the way to the settings stands out.
    let fill = if response.hovered() { 0.42 } else { 0.22 };
    ui.painter().rect(
        rect,
        9.0,
        accent.gamma_multiply(fill),
        Stroke::new(2.0, accent),
        egui::StrokeKind::Inside,
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let center = rect.center();
    let tint = theme::text_primary(theme);
    let stroke = Stroke::new(2.0, tint);

    // 8 short teeth radiating from a ring. Offset by half a step so the
    // teeth sit in between the cardinal axes — visually closer to a real
    // gear than aligned spokes.
    let teeth_stroke = Stroke::new(3.2, tint);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0 + std::f32::consts::FRAC_PI_8;
        let dir = egui::vec2(a.cos(), a.sin());
        let p1 = center + dir * 7.0;
        let p2 = center + dir * 10.5;
        ui.painter().line_segment([p1, p2], teeth_stroke);
    }
    // Outer ring + inner hole — gives the gear its hollow centre.
    ui.painter().circle_stroke(center, 7.0, stroke);
    ui.painter().circle_stroke(center, 2.8, stroke);

    response
}

/// The app's icon and its name, drawn with its gradient.
fn title(ui: &mut egui::Ui, app: &App, theme: Theme) {
    if let Some(icon) = app.about_icon() {
        ui.add(egui::Image::new(icon).fit_to_exact_size(egui::Vec2::splat(28.0)));
    }
    ui.add_space(2.0);
    // The drawing is 7.22 times as wide as high.
    let size = egui::vec2(148.0, 20.5);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    // Darker on the light theme, where the pale end would fade out.
    let tint = match theme {
        Theme::Light => egui::Color32::from_gray(170),
        Theme::Dark | Theme::Black => egui::Color32::WHITE,
    };
    egui::Image::from_bytes("bytes://wordmark.svg", crate::assets::WORDMARK_SVG)
        .tint(tint)
        .paint_at(ui, rect);
    ui.add_space(8.0);
    let ink = theme::text_secondary(theme);
    let galley = ui.painter().layout_no_wrap(
        t!("header.slogan").to_string(),
        egui::FontId::proportional(12.0),
        ink,
    );
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    // A touch low: it lines up with the name's letters, not with their box.
    ui.painter().galley(rect.min + egui::vec2(0.0, 1.5), galley, ink);
}

fn theme_name(theme: Theme) -> std::borrow::Cow<'static, str> {
    match theme {
        Theme::Dark => t!("theme.krosmoz"),
        Theme::Light => t!("theme.light"),
        Theme::Black => t!("theme.dark"),
    }
}

/// A small picture of a theme: a spark for Krosmoz, a sun, a crescent.
fn theme_mark(ui: &egui::Ui, mark: Theme, centre: egui::Pos2, current: Theme) {
    let painter = ui.painter();
    let ink = theme::text_primary(current);
    match mark {
        Theme::Dark => {
            let colour = widgets::accent(current);
            for (x, y) in [(8.0, 2.0), (2.0, 8.0)] {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        centre + egui::vec2(0.0, -y),
                        centre + egui::vec2(x, 0.0),
                        centre + egui::vec2(0.0, y),
                        centre + egui::vec2(-x, 0.0),
                    ],
                    colour,
                    Stroke::NONE,
                ));
            }
        }
        Theme::Black => {
            painter.circle_filled(centre, 7.0, ink);
            painter.circle_filled(
                centre + egui::vec2(2.8, -2.2),
                6.0,
                theme::window_bg(current),
            );
        }
        Theme::Light => {
            let stroke = Stroke::new(1.4, ink);
            painter.circle_stroke(centre, 4.5, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let dir = egui::vec2(a.cos(), a.sin());
                painter.line_segment([centre + dir * 6.5, centre + dir * 9.0], stroke);
            }
        }
    }
}

fn draw_theme_menu(ui: &mut egui::Ui, app: &mut App, current: Theme) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(28.0, 24.0), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 4.0, theme::hover_bg(current));
    }
    theme_mark(ui, current, rect.center(), current);
    let response = response.on_hover_text(t!("header.tooltip_theme").to_string());
    egui::Popup::from_toggle_button_response(&response)
        .id(ui.make_persistent_id("theme_popup"))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.set_min_width(130.0);
            for theme in Theme::ALL {
                let row = ui.horizontal(|ui| {
                    let (spot, _) =
                        ui.allocate_exact_size(egui::vec2(20.0, 22.0), Sense::hover());
                    theme_mark(ui, theme, spot.center(), current);
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(theme_name(theme)).size(15.0).color(
                        if theme == current {
                            theme::text_primary(current)
                        } else {
                            theme::text_secondary(current)
                        },
                    ));
                });
                let id = ui.make_persistent_id(("theme_row", theme_name(theme)));
                let click = ui.interact(row.response.rect, id, Sense::click());
                if click.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if click.clicked() {
                    app.set_theme(theme);
                }
            }
        });
}

fn draw_lang_dropdown(ui: &mut egui::Ui, app: &mut App, theme: Theme) {
    let current = app.lang();
    let resp = lang_button(ui, current, theme)
        .on_hover_text(rust_i18n::t!("header.tooltip_lang").to_string());

    // `from_toggle_button_response` gère lui-même le toggle sur clic : ajouter
    // un `Popup::toggle_id` en plus inverserait deux fois et le popup ne
    // s'ouvrirait jamais.
    egui::Popup::from_toggle_button_response(&resp)
        .id(ui.make_persistent_id("lang_popup"))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.set_min_width(120.0);
            for lang in Lang::ALL {
                let row = ui.horizontal(|ui| {
                    ui.add_space(2.0);
                    ui.add(
                        egui::Image::from_bytes(lang.flag_uri(), lang.flag_bytes())
                            .fit_to_exact_size(egui::vec2(18.0, 13.0)),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(lang.label())
                            .size(15.0)
                            .color(if lang == current {
                                theme::text_primary(theme)
                            } else {
                                theme::text_secondary(theme)
                            }),
                    );
                });
                let row_id = ui.make_persistent_id(("lang_row", lang.code()));
                let click = ui.interact(row.response.rect, row_id, Sense::click());
                if click.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if click.clicked() {
                    app.set_lang(lang);
                }
            }
        });
}

fn lang_button(ui: &mut egui::Ui, current: Lang, theme: Theme) -> egui::Response {
    let size = egui::vec2(34.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 4.0, theme::hover_bg(theme));
    }
    let flag_size = egui::vec2(18.0, 13.0);
    let flag_rect = egui::Rect::from_min_size(
        rect.left_center() + egui::vec2(2.0, -flag_size.y / 2.0),
        flag_size,
    );
    egui::Image::from_bytes(current.flag_uri(), current.flag_bytes())
        .fit_to_exact_size(flag_size)
        .paint_at(ui, flag_rect);
    // Tiny chevron drawn manually — the default egui font lacks U+25BE.
    let cx = rect.right() - 7.0;
    let cy = rect.center().y;
    let stroke = Stroke::new(1.2, theme::text_secondary(theme));
    ui.painter().line_segment(
        [egui::pos2(cx - 3.0, cy - 1.5), egui::pos2(cx, cy + 1.5)],
        stroke,
    );
    ui.painter().line_segment(
        [egui::pos2(cx, cy + 1.5), egui::pos2(cx + 3.0, cy - 1.5)],
        stroke,
    );
    response
}
