//! The "What's new?" card, shown once after an update. Its texts are those of
//! `VERSION`: a version with news of its own rewrites them and changes it.

use std::sync::Arc;

use eframe::egui;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Galley, Rect, Sense, Vec2, pos2, vec2};
use rust_i18n::t;

use crate::app::App;
use crate::theme::{self, Theme};
use crate::ui::{motion, widgets};

/// The version the card tells about.
pub const VERSION: &str = "1.2.0";

const CARD_WIDTH: f32 = 690.0;
const PAD: f32 = 18.0;
const LOGO: f32 = 46.0;
/// Between the header, the panes and the button.
const GAP: f32 = 14.0;
const PANE_GAP: f32 = 12.0;
const PANE: f32 = (CARD_WIDTH - 2.0 * PAD - PANE_GAP) / 2.0;
const PANE_PAD: f32 = 16.0;
const SECTION: f32 = 18.0;
const ROW_GAP: f32 = 10.0;
/// The picture beside each title, and what it pushes the text by.
const PICTURE: f32 = 17.0;
const INDENT: f32 = 25.0;
const BUTTON_WIDTH: f32 = 230.0;
const BUTTON_HEIGHT: f32 = 38.0;

/// Drawn by `widgets::paint_star`, where the other pictures are glyphs.
const STAR: &str = "star";

/// What is new on the left, what is better on the right: a picture, and the
/// name of its texts.
const PANES: [(&str, [(&str, &str); 6]); 2] = [
    (
        "news.new",
        [
            ("bell", "turn"),
            ("overlay", "overlay"),
            ("mount", "mount"),
            (STAR, "main"),
            ("close", "confirm"),
            ("autostart", "restart"),
        ],
    ),
    (
        "news.better",
        [
            ("options", "settings"),
            ("motion", "smooth"),
            ("move", "modes"),
            ("group", "invite"),
            ("accept", "defaults"),
            ("shortcuts", "removed"),
        ],
    ),
];

/// Laid out ahead, for the card to take exactly its height in every language.
struct Text {
    title: Arc<Galley>,
    version: Arc<Galley>,
    panes: [Vec<Arc<Galley>>; 2],
}

fn text(ctx: &egui::Context, theme: Theme) -> Text {
    let strong = theme::text_primary(theme);
    let soft = theme::text_secondary(theme);
    let format = |size, color| TextFormat::simple(egui::FontId::proportional(size), color);
    let lay = |job: LayoutJob| ctx.fonts_mut(|f| f.layout_job(job));
    let single = |text: String, size, color| lay(LayoutJob::single_section(text, format(size, color)));
    let row = |name: &str| {
        let mut job = LayoutJob::default();
        job.wrap.max_width = PANE - 2.0 * PANE_PAD - INDENT;
        job.append(&format!("{}\n", t!(format!("news.{name}"))), 0.0, format(14.5, strong));
        job.append(&t!(format!("news.{name}_why")), 0.0, format(12.5, soft));
        lay(job)
    };
    Text {
        title: single(t!("news.title").into_owned(), 22.0, strong),
        version: single(t!("news.version", version = VERSION).into_owned(), 13.5, widgets::accent(theme)),
        panes: PANES.map(|(_, rows)| rows.iter().map(|(_, name)| row(name)).collect()),
    }
}

impl Text {
    fn pane(&self) -> f32 {
        let rows = |rows: &Vec<Arc<Galley>>| rows.iter().map(|r| ROW_GAP + r.size().y).sum::<f32>();
        let [left, right] = self.panes.each_ref().map(rows);
        2.0 * PANE_PAD + SECTION + left.max(right)
    }

    fn height(&self) -> f32 {
        PAD + LOGO + GAP + self.pane() + GAP + BUTTON_HEIGHT + PAD
    }
}

/// Height of the card, for `App::apply_dynamic_height`.
pub fn card_height(ctx: &egui::Context) -> f32 {
    text(ctx, Theme::Dark).height()
}

pub fn draw(ctx: &egui::Context, app: &mut App) {
    let Some(shown) = motion::window_card(ctx, "news", app.news_open()) else { return };
    let theme = app.theme();
    if !shown.leaving && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.close_news();
    }

    let text = text(ctx, theme);
    let logo = app.about_icon().map(egui::TextureHandle::id);
    let screen_rect = ctx.content_rect();
    let card = Rect::from_center_size(screen_rect.center(), vec2(CARD_WIDTH, text.height()));
    let mut close = false;
    egui::Area::new(egui::Id::unique("news"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen_rect.left_top())
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.multiply_opacity(shown.t);
            // Swallows every click around the card: only the button closes it.
            // It covers the title bar, so it takes over moving the window.
            let id = egui::Id::unique("news_backdrop");
            if ui.interact(screen_rect, id, Sense::click_and_drag()).drag_started() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            ui.painter().rect_filled(screen_rect, 0.0, widgets::backdrop(theme));
            motion::grow(ui, shown.t, card, |ui| {
                ui.painter().add(widgets::card(theme, card));
                // The title beside the logo, the two centred as one.
                let painter = ui.painter();
                let words = text.title.size().x.max(text.version.size().x);
                let logo_gap = 12.0;
                let left = card.center().x - (LOGO + logo_gap + words) / 2.0;
                let top = card.top() + PAD;
                if let Some(logo) = logo {
                    let spot = Rect::from_min_size(pos2(left, top), Vec2::splat(LOGO));
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    painter.image(logo, spot, uv, Color32::WHITE);
                }
                let x = left + LOGO + logo_gap;
                let y = top + (LOGO - text.title.size().y - text.version.size().y) / 2.0;
                painter.galley(pos2(x, y), text.title.clone(), Color32::WHITE);
                let y = y + text.title.size().y;
                painter.galley(pos2(x, y), text.version.clone(), Color32::WHITE);

                for (index, ((section, names), rows)) in PANES.iter().zip(&text.panes).enumerate() {
                    let at = pos2(
                        card.left() + PAD + index as f32 * (PANE + PANE_GAP),
                        top + LOGO + GAP,
                    );
                    let pane = Rect::from_min_size(at, vec2(PANE, text.pane()));
                    ui.painter().add(egui::Shape::Vec(widgets::glass(theme, pane, 14.0, None, false)));
                    let inside = pane.shrink(PANE_PAD);
                    let lavender = widgets::lavender(theme);
                    ui.scope_builder(egui::UiBuilder::new().max_rect(inside), |ui| {
                        widgets::section(ui, lavender, &t!(*section));
                    });
                    let mut y = inside.top() + SECTION;
                    for ((picture, _), row) in names.iter().zip(rows) {
                        y += ROW_GAP;
                        let first = row.rows.first().map_or(0.0, |r| r.height());
                        let spot = pos2(inside.left() + PICTURE / 2.0, y + first / 2.0);
                        if *picture == STAR {
                            widgets::paint_star(ui.painter(), spot, PICTURE * 0.45);
                        } else {
                            let spot = Rect::from_center_size(spot, Vec2::splat(PICTURE));
                            widgets::paint_glyph(ui, picture, spot, 1.0);
                        }
                        ui.painter().galley(pos2(inside.left() + INDENT, y), row.clone(), Color32::WHITE);
                        y += row.size().y;
                    }
                }
                let button = Rect::from_center_size(
                    pos2(card.center().x, card.bottom() - PAD - BUTTON_HEIGHT / 2.0),
                    vec2(BUTTON_WIDTH, BUTTON_HEIGHT),
                );
                let id = egui::Id::unique("news_ok");
                close = widgets::card_button(ui, theme, button, id, &t!("news.ok"), true).clicked();
            });
            if shown.leaving {
                motion::shield(ui, "news", screen_rect);
            }
        });

    if close && !shown.leaving {
        app.close_news();
    }
}
