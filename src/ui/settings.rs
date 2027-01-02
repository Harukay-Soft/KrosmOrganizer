//! Settings modal, opened by the gear button in the header: an Options tab
//! and an About tab in one card.
//!
//! Layout follows the same backdrop + centred card pattern as
//! `capture::draw`. The card is theme-aware (dark/light palettes from
//! `crate::theme`) and stays inside the main viewport — no second OS
//! window, no second tray icon, nothing to clean up on close.

pub(crate) mod autofocus;

use eframe::egui;
use egui::{Color32, Frame, Margin, Sense, Stroke, StrokeKind, Vec2};
use rust_i18n::t;

use crate::app::{App, UpdateStatus};
use crate::movemode::Mode;
use crate::config;
use crate::dofus::Game;
use crate::overlay::{Display, Layout, Visibility};
use crate::platform;
use crate::theme::{self, Theme};
use crate::triggers::BindingTarget;
use crate::ui::main_view::binding_pill;
use crate::ui::{motion, widgets};

const GITHUB_URL: &str = "https://github.com/Harukay-Soft/KrosmOrganizer";
const ISSUES_URL: &str = "https://github.com/Harukay-Soft/KrosmOrganizer/issues";
fn link_color(theme: Theme) -> Color32 {
    match theme {
        Theme::Dark | Theme::Black => Color32::from_rgb(0x6F, 0xD8, 0xFF),
        Theme::Light => Color32::from_rgb(0x0B, 0x63, 0xA8),
    }
}

const LICENSE_LABEL: &str = "MIT OR Apache-2.0";

/// Name, repository, translation key of what came from them.
type Credit = (&'static str, &'static str, &'static str);

/// Whose code or material this application is built from, under the game
/// version (translation key of the heading) it serves.
const CREDITS: [(&str, &[Credit]); 3] = [
    (
        "about.both_games",
        &[("ROrganizer · Loulouw", "https://github.com/Loulouw/ROrganizer", "about.rorganizer")],
    ),
    (
        "about.retro_only",
        &[
            ("Dracoon · Slyss42", "https://github.com/Slyss42/Dracoon", "about.dracoon"),
            (
                "dofuspixiclient · HetwanDofus",
                "https://github.com/HetwanDofus/dofuspixiclient",
                "about.dofuspixiclient",
            ),
        ],
    ),
    (
        "about.interface",
        &[(
            "Lilita One · Juan Montoreano",
            "https://github.com/google/fonts/tree/main/ofl/lilitaone",
            "about.font",
        )],
    ),
];

/// Height of the card: what the Options tab, the tallest, takes in French and
/// Spanish. The window is kept tall enough for it (`App::apply_dynamic_height`),
/// and the tabs scroll on a screen too short.
pub const CARD_HEIGHT: f32 = 562.0;
const CARD_WIDTH: f32 = 684.0;
/// The tabs and the space under them.
const TAB_BAR: f32 = 58.0;
const CARD_PADDING: Vec2 = Vec2::new(24.0, 18.0);
/// What the card adds around a tab's content.
const CHROME: f32 = CARD_PADDING.y * 2.0 + TAB_BAR;

fn tab_id(tab: Tab) -> egui::Id {
    egui::Id::unique(("settings_height", tab as u8))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Options,
    Overlay,
    Autofocus,
    /// "Dofus 3": quest mode.
    Quest,
    About,
}

/// Actions with side effects outside egui, applied once the card is drawn.
#[derive(Default)]
struct Clicks {
    close: bool,
    github: bool,
    bug: bool,
    config_dir: bool,
    /// A credit's repository was clicked.
    link: Option<&'static str>,
    /// The update check's box was ticked or unticked.
    update_check: Option<bool>,
    /// The update button under it was clicked.
    update_action: bool,
}

const CARD: &str = "settings";

pub fn draw(ctx: &egui::Context, app: &mut App) {
    // Shown and gone at once, its texts always whole.
    if !app.is_settings_open() {
        return;
    }
    // On its first frame the card takes its size and its tab without a move.
    let pass = ctx.cumulative_pass_nr();
    let id = egui::Id::unique(CARD);
    let last = ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or(id, 0), pass));
    let still = last + 1 < pass;
    let theme = app.theme();

    // Escape in the shortcut capture only closes that.
    if app.capture_state().is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.close_settings();
    }

    // Below the title bar, which stays free: the window can still be moved,
    // minimized and closed with the settings open.
    let mut screen_rect = ctx.content_rect();
    screen_rect.min.y += crate::ui::header::HEIGHT;

    let card_size = egui::vec2(
        CARD_WIDTH.min(screen_rect.width() - 16.0),
        CARD_HEIGHT.min(screen_rect.height() - 16.0),
    );
    // As tall as what the tab holds; its top and its tabs stay in place.
    let content = ctx.data(|d| d.get_temp::<f32>(tab_id(app.settings_tab())));
    // At once: a card that grows cuts the end of its new content on the way.
    let height = content.map_or(card_size.y, |h| (h + CHROME).min(card_size.y));
    let card_rect = egui::Rect::from_min_size(
        egui::Rect::from_center_size(screen_rect.center(), card_size).min,
        egui::vec2(card_size.x, height),
    );
    let full_height = card_size.y;
    let card_size = card_rect.size();
    let mut clicks = Clicks::default();

    egui::Area::new(egui::Id::unique("settings_overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen_rect.left_top())
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            // Keeps the clicks around the card from what is under it.
            ui.interact(screen_rect, egui::Id::unique("settings_backdrop"), Sense::click());
            ui.painter().rect_filled(screen_rect, 0.0, widgets::backdrop(theme));

            ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                ui.painter().add(widgets::card(theme, card_rect));
                Frame::new()
                    .inner_margin(Margin::symmetric(CARD_PADDING.x as i8, CARD_PADDING.y as i8))
                    .show(ui, |ui| {
                        ui.set_min_size(card_size - CARD_PADDING * 2.0);
                        let (tab, close) = tab_bar(ui, theme, app, still);
                        clicks.close |= close;
                        if let Some(tab) = tab {
                            app.set_settings_tab(tab);
                            // This pass has the card and the tabs of the one before:
                            // it only measures, and the next one is painted.
                            ctx.request_discard("another tab");
                        }
                        ui.add_space(18.0);
                        let tab = app.settings_tab();
                        motion::tab(ui, egui::Id::unique("settings_tab"), tab as usize, still, |ui| egui::ScrollArea::vertical()
                            .id_salt(tab as u8)
                            .max_height(ui.available_height())
                            .auto_shrink([false, false])
                            .scroll_bar_visibility(if height < full_height {
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden
                            } else {
                                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                            })
                            .show(ui, |ui| {
                                // Keeps the right edge clear of the scroll bar.
                                ui.set_max_width(ui.available_width() - 8.0);
                                match tab {
                                    Tab::Options => draw_options(ui, ctx, theme, app),
                                    Tab::Overlay => draw_overlay_options(ui, theme, app),
                                    Tab::Autofocus => autofocus::draw(ui, theme, app),
                                    Tab::Quest => autofocus::draw_quest(ui, theme, app),
                                    Tab::About => draw_about(ui, theme, app, &mut clicks),
                                }
                                let height = ui.min_rect().height().ceil();
                                // Its very first frame is not laid out for good.
                                if !still && ctx.data(|d| d.get_temp::<f32>(tab_id(tab))) != Some(height) {
                                    ctx.data_mut(|d| d.insert_temp(tab_id(tab), height));
                                    ctx.request_repaint();
                                }
                            }));
                    });
            });
        });

    if clicks.github {
        let _ = webbrowser::open(GITHUB_URL);
    }
    if let Some(url) = clicks.link {
        let _ = webbrowser::open(url);
    }
    if clicks.bug {
        let _ = webbrowser::open(ISSUES_URL);
    }
    if clicks.config_dir
        && let Some(dir) = app.config_dir()
    {
        platform::open_folder(dir);
    }
    if let Some(on) = clicks.update_check {
        app.set_update_check(ctx, on);
    }
    if clicks.update_action {
        match app.update_status() {
            UpdateStatus::Available => app.install_update(ctx),
            UpdateStatus::InstallFailed => {
                if let Some(release) = app.update_found() {
                    let _ = webbrowser::open(&release.version.release_page());
                }
            }
            _ => app.check_for_update(ctx),
        }
    }
    if clicks.close {
        app.close_settings();
    }
}

/// Returns the tab clicked, if it isn't the current one, and whether the
/// cross was clicked.
fn tab_bar(ui: &mut egui::Ui, theme: Theme, app: &App, still: bool) -> (Option<Tab>, bool) {
    let current = app.settings_tab();
    let mut picked = None;
    let mut close = false;
    // Behind the labels: the lit pane glides from one tab to the next.
    let behind = ui.painter().add(egui::Shape::Noop);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let tabs = [
            Some((Tab::Options, t!("settings.tab_options"), TabPicture::Glyph("options"))),
            platform::HAS_OVERLAY
                .then(|| (Tab::Overlay, t!("settings.tab_overlay"), TabPicture::Glyph("overlay"))),
            platform::HAS_MOVE_MODE.then(|| {
                let picture = game_picture(app, Game::Unity, Mode::Quest.picture());
                (Tab::Quest, "Dofus 3".into(), picture)
            }),
            platform::HAS_NOTIFICATIONS.then(|| {
                let picture = game_picture(app, Game::Retro, "autofocus");
                (Tab::Autofocus, t!("settings.tab_autofocus"), picture)
            }),
            Some((Tab::About, t!("settings.tab_about"), TabPicture::Glyph("about"))),
        ];
        for (tab, label, picture) in tabs.into_iter().flatten() {
            let button = tab_button(ui, theme, &label, picture, tab == current);
            if button.clicked() && tab != current {
                picked = Some(tab);
            }
            if tab == current {
                let glide = |key: &str, to: f32| {
                    motion::glide(ui.ctx(), egui::Id::unique(("tab_pane", key)), to, still)
                };
                let (left, right) = (glide("left", button.rect.left()), glide("right", button.rect.right()));
                let pane = egui::Rect::from_x_y_ranges(left..=right, button.rect.y_range());
                let glass = widgets::glass(theme, pane, 11.0, Some(widgets::ON_FILL), false);
                ui.painter().set(behind, egui::Shape::Vec(glass));
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = close_cross(ui, theme)
                .on_hover_text(t!("settings.close").to_string())
                .clicked();
        });
    });
    let border = match theme {
        Theme::Dark | Theme::Black => theme::BORDER_STRONG_DARK,
        Theme::Light => theme::BORDER_STRONG_LIGHT,
    };
    let y = ui.cursor().top();
    ui.painter()
        .hline(ui.max_rect().x_range(), y, Stroke::new(1.0, border));
    (picked, close)
}

enum TabPicture<'a> {
    Glyph(&'static str),
    Game(&'a egui::TextureHandle),
}

/// The game's own logo once its client has been seen, a drawing before.
fn game_picture<'a>(app: &'a App, game: Game, before: &'static str) -> TabPicture<'a> {
    match app.game_icon(game) {
        Some(logo) => TabPicture::Game(logo),
        None => TabPicture::Glyph(before),
    }
}

fn tab_button(
    ui: &mut egui::Ui,
    theme: Theme,
    label: &str,
    picture: TabPicture<'_>,
    selected: bool,
) -> egui::Response {
    const SIDE: f32 = 18.0;
    let color = if selected {
        theme::text_primary(theme)
    } else {
        theme::text_secondary(theme)
    };
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(15.0),
        color,
    );
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + SIDE + 30.0, 36.0),
        Sense::click(),
    );
    if response.hovered() && !selected {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.hovered() && !selected {
        let pane = widgets::glass(theme, rect, 11.0, None, false);
        ui.painter().add(egui::Shape::Vec(pane));
    }
    let square = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 10.0, rect.center().y - SIDE / 2.0),
        Vec2::splat(SIDE),
    );
    match picture {
        TabPicture::Glyph(name) => widgets::paint_glyph(ui, name, square, 1.0),
        TabPicture::Game(logo) => egui::Image::new(logo).paint_at(ui, square),
    }
    let pos = egui::pos2(square.right() + 7.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, color);
    response
}

/// The cross in the card's top right corner.
fn close_cross(ui: &mut egui::Ui, theme: Theme) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let color = if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, widgets::OFF_FILL);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        Color32::WHITE
    } else {
        theme::text_secondary(theme)
    };
    let c = rect.center();
    for (dx, dy) in [(6.0, 6.0), (6.0, -6.0)] {
        let half = Vec2::new(dx, dy);
        ui.painter()
            .line_segment([c - half, c + half], Stroke::new(2.0, color));
    }
    response
}

/// The switches in pairs of one height, from what is set first to what is
/// seldom touched, then the size and the settings file.
fn draw_options(ui: &mut egui::Ui, ctx: &egui::Context, theme: Theme, app: &mut App) {
    let app_cell = std::cell::RefCell::new(app);
    let row = |ui: &mut egui::Ui, extra: f32, picture, value: &mut bool, key: &str| {
        let (label, hint) = (t!(format!("settings.{key}")), t!(format!("settings.{key}_hint")));
        widgets::pane(ui, theme, OPTION_MARGIN, |ui| {
            let changed = option_content(ui, theme, picture, value, &label, &hint);
            ui.add_space(extra);
            changed
        })
    };
    widgets::even_columns(
        ui,
        "start",
        |ui, extra| {
            let app = &mut *app_cell.borrow_mut();
            let mut on = app.activate_on_launch();
            if row(ui, extra, "launch", &mut on, "activate_on_launch") {
                app.set_activate_on_launch(on);
            }
        },
        |ui, extra| {
            let app = &mut *app_cell.borrow_mut();
            let mut on = app.autostart();
            if platform::HAS_AUTOSTART && row(ui, extra, "autostart", &mut on, "autostart") {
                app.set_autostart(on);
            }
        },
    );
    ui.add_space(ROW_GAP);
    widgets::even_columns(
        ui,
        "use",
        |ui, extra| {
            let app = &mut *app_cell.borrow_mut();
            let mut on = app.shortcuts_only_in_dofus();
            if row(ui, extra, "shortcuts", &mut on, "dofus_only") {
                app.set_shortcuts_only_in_dofus(on);
            }
        },
        |ui, extra| {
            let app = &mut *app_cell.borrow_mut();
            // The notification area instead of the taskbar, off by default.
            let mut on = !app.minimize_to_taskbar();
            if row(ui, extra, "taskbar", &mut on, "hide_to_tray") {
                app.set_minimize_to_taskbar(!on);
            }
        },
    );
    ui.add_space(ROW_GAP);
    widgets::even_columns(
        ui,
        "look",
        |ui, extra| {
            let app = &mut *app_cell.borrow_mut();
            let mut on = app.shorten_titles();
            if platform::HAS_SHORT_TITLES && row(ui, extra, "short_names", &mut on, "shorten_titles")
            {
                app.set_shorten_titles(on);
            }
        },
        |ui, extra| {
            let app = &mut *app_cell.borrow_mut();
            let mut off = !app.animations();
            if row(ui, extra, "motion", &mut off, "no_animations") {
                app.set_animations(!off);
            }
        },
    );
    ui.add_space(ROW_GAP);
    let app = app_cell.into_inner();
    draw_scale(ui, ctx, theme, app);
    ui.add_space(ROW_GAP);
    // In the middle, as wide as one of the columns above.
    let aside = ui.available_width() / 4.0;
    ui.horizontal(|ui| {
        ui.add_space(aside);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - aside);
            draw_settings_file(ui, ctx, theme, app);
        });
    });
}

/// Between two rows of panes.
const ROW_GAP: f32 = 12.0;

/// How long "Reset" waits for its second click.
const RESET_ARMED: f64 = 4.0;

/// Save, import, reset.
fn draw_settings_file(ui: &mut egui::Ui, ctx: &egui::Context, theme: Theme, app: &mut App) {
    let id = egui::Id::unique("reset_armed");
    let now = ctx.input(|i| i.time);
    let armed = ctx
        .data(|d| d.get_temp::<f64>(id))
        .is_some_and(|since| now - since < RESET_ARMED);
    widgets::pane(ui, theme, Margin::symmetric(12, 9), |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        let width = ui.available_width();
        let button = |text: std::borrow::Cow<'_, str>| {
            egui::Button::new(egui::RichText::new(text).size(13.5))
        };
        // Sized, so that the labels sit in the middle.
        if platform::HAS_FILE_DIALOG
            && ui.add_sized([width, 28.0], button(t!("settings.export"))).clicked()
        {
            app.export_settings();
        }
        ui.horizontal(|ui| {
            let mut reset_width = width;
            if platform::HAS_FILE_DIALOG {
                reset_width = (width - 8.0) / 2.0;
                if ui.add_sized([reset_width, 28.0], button(t!("settings.import"))).clicked() {
                    app.import_settings(ctx);
                }
            }
            let label = if armed { t!("settings.reset_confirm") } else { t!("settings.reset") };
            let mut reset = button(label);
            if armed {
                reset = reset.fill(widgets::OFF_FILL);
            }
            if ui.add_sized([reset_width, 28.0], reset).clicked() {
                if armed {
                    app.reset_settings(ctx);
                } else {
                    ctx.data_mut(|d| d.insert_temp(id, now));
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(RESET_ARMED));
                }
            }
        });
    });
}

/// "−  100 %  +", in steps within the allowed range.
fn draw_scale(ui: &mut egui::Ui, ctx: &egui::Context, theme: Theme, app: &mut App) {
    let scale = app.ui_scale();
    widgets::pane(ui, theme, Margin::symmetric(12, 9), |ui| ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        widgets::glyph(ui, "scale", PICTURE);
        ui.label(
            egui::RichText::new(t!("settings.scale"))
                .size(14.5)
                .color(theme::text_primary(theme)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let larger = ui.add_enabled(scale < config::UI_SCALE_MAX, step_button("+"));
            ui.label(
                egui::RichText::new(format!("{} %", config::shown_scale(scale)))
                    .size(14.0)
                    .color(theme::text_primary(theme)),
            );
            let smaller = ui.add_enabled(scale > config::UI_SCALE_MIN, step_button("\u{2212}"));
            if larger.clicked() {
                app.set_ui_scale(ctx, scale + config::UI_SCALE_STEP);
            }
            if smaller.clicked() {
                app.set_ui_scale(ctx, scale - config::UI_SCALE_STEP);
            }
        });
    }));
}

pub(super) fn step_button(label: &str) -> egui::Button<'_> {
    egui::Button::new(label).min_size(egui::vec2(28.0, 24.0))
}

fn draw_overlay_options(ui: &mut egui::Ui, theme: Theme, app: &mut App) {
    let mut on = app.overlay_enabled();
    widgets::pane(ui, theme, OPTION_MARGIN, |ui| {
        let (label, hint) = (t!("settings.overlay"), t!("settings.overlay_hint"));
        if option_content(ui, theme, "overlay", &mut on, &label, &hint) {
            app.set_overlay_enabled(on);
        }
        ui.add_space(6.0);
        ui.spacing_mut().interact_size.y = 26.0;
        ui.horizontal(|ui| {
            ui.add_space(PICTURE + 12.0);
            ui.label(
                egui::RichText::new(t!("overlay.shortcut"))
                    .size(13.5)
                    .color(theme::text_primary(theme)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let binding = app.binding_for(&BindingTarget::ToggleOverlay);
                if binding_pill(ui, theme, binding, false).clicked() {
                    app.bind_target(BindingTarget::ToggleOverlay);
                }
            });
        });
    });
    ui.add_space(ROW_GAP);
    widgets::pane(ui, theme, Margin::symmetric(12, 14), |ui| ui.add_enabled_ui(on, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 14.0;
        let visibility = choice_row(
            ui,
            theme,
            &t!("overlay.visibility"),
            app.overlay_visibility(),
            [
                (Visibility::WithDofus, t!("overlay.with_dofus")),
                (Visibility::Always, t!("overlay.always")),
            ],
        );
        app.set_overlay_visibility(visibility);
        let layout = choice_row(
            ui,
            theme,
            &t!("overlay.layout"),
            app.overlay_layout(),
            [
                (Layout::Horizontal, format!("{} →", t!("overlay.horizontal")).into()),
                (Layout::Vertical, format!("{} ↓", t!("overlay.vertical")).into()),
            ],
        );
        app.set_overlay_layout(layout);
        let display = choice_row(
            ui,
            theme,
            &t!("overlay.display"),
            app.overlay_display(),
            [
                (Display::ClassHead, t!("overlay.class_head")),
                (Display::Initials, t!("overlay.initials")),
            ],
        );
        app.set_overlay_display(display);
    }));
    if platform::HAS_NOTIFICATIONS {
        ui.add_space(ROW_GAP);
        draw_turn(ui, theme, app);
    }
}

/// The "your turn" banner and its chime, each with its switch.
fn draw_turn(ui: &mut egui::Ui, theme: Theme, app: &mut App) {
    let mut prefs = app.autofocus().clone();
    let mut pick = false;
    let mut play = false;
    widgets::pane(ui, theme, OPTION_MARGIN, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 3.0);
        // As high as the buttons, for the rest of each line to be level.
        ui.spacing_mut().interact_size.y = 26.0;
        ui.horizontal_top(|ui| {
            widgets::glyph(ui, "combat", PICTURE);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(t!("overlay.turn"))
                        .size(15.0)
                        .color(theme::text_primary(theme)),
                );
                ui.label(
                    egui::RichText::new(t!("overlay.turn_hint"))
                        .size(12.0)
                        .color(theme::text_tertiary(theme)),
                );
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(PICTURE + 12.0);
            for (on, name, about) in [
                (&mut prefs.turn_banner, t!("overlay.turn_banner"), None),
                (&mut prefs.turn_sound, t!("overlay.turn_sound"), Some(t!("overlay.turn_sound_more"))),
            ] {
                widgets::switch(ui, on);
                ui.label(egui::RichText::new(name).size(13.5).color(theme::text_primary(theme)));
                if let Some(about) = about {
                    more(ui, theme, &about);
                }
                ui.add_space(20.0);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = egui::Button::new(egui::RichText::new(t!("overlay.turn_try")).size(13.5))
                    .min_size(egui::vec2(0.0, 26.0));
                if ui.add_enabled(prefs.turn_banner || prefs.turn_sound, button).clicked() {
                    app.try_turn(&prefs);
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(PICTURE + 12.0);
            ui.add_enabled_ui(prefs.turn_sound, |ui| {
                ui.label(
                    egui::RichText::new(t!("overlay.turn_volume"))
                        .size(13.5)
                        .color(theme::text_primary(theme)),
                );
                ui.add_space(4.0);
                // Heard once the knob is let go.
                play = widgets::volume(ui, &mut prefs.turn_volume);
                ui.label(
                    egui::RichText::new(format!("{}\u{a0}%", prefs.turn_volume))
                        .size(13.5)
                        .color(theme::text_primary(theme)),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let own = prefs.turn_own_sound;
                let name = if own { t!("overlay.turn_default") } else { t!("overlay.turn_pick") };
                let button = egui::Button::new(egui::RichText::new(name).size(13.5))
                    .min_size(egui::vec2(0.0, 26.0));
                if ui.add_enabled(prefs.turn_sound, button).on_hover_text(t!("overlay.turn_pick_hint")).clicked() {
                    prefs.turn_own_sound = false;
                    pick = !own;
                }
            });
        });
    });
    app.set_autofocus(prefs);
    if play {
        app.play_turn_sound();
    }
    if pick {
        app.pick_turn_sound();
    }
}

/// Label then one button per choice, the picked one in green. Returns the
/// value picked, `current` if none was clicked.
fn choice_row<'a, T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    theme: Theme,
    label: &str,
    current: T,
    choices: impl IntoIterator<Item = (T, std::borrow::Cow<'a, str>)>,
) -> T {
    let mut value = current;
    // Wrapped: in some languages the choices don't fit on one line.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(PICTURE + 12.0);
        ui.allocate_ui_with_layout(
            egui::vec2(110.0, 26.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(110.0);
                ui.label(
                    egui::RichText::new(label)
                        .size(13.5)
                        .color(theme::text_secondary(theme)),
                );
            },
        );
        for (choice, text) in choices {
            let picked = value == choice;
            let lit = motion::toggle(ui.ctx(), ui.scope_id().with((label, &text)), picked);
            let ink = widgets::mix(theme::text_primary(theme), Color32::WHITE, lit);
            let mut button = egui::Button::new(egui::RichText::new(text).size(13.5).color(ink))
                .min_size(egui::vec2(0.0, 26.0));
            if lit > 0.0 {
                let fill = ui.visuals().widgets.inactive.weak_bg_fill;
                button = button.fill(widgets::mix(fill, widgets::ON_FILL, lit));
            }
            if ui.add(button).clicked() {
                value = choice;
            }
        }
    });
    value
}

/// Side of the picture in front of an option.
const PICTURE: f32 = 26.0;

/// A picture, the option and its explanation, then its switch. Returns true
/// when it was flipped this frame.
pub(super) fn option_row(
    ui: &mut egui::Ui,
    theme: Theme,
    picture: &'static str,
    value: &mut bool,
    label: &str,
    hint: &str,
) -> bool {
    widgets::pane(ui, theme, OPTION_MARGIN, |ui| {
        option_content(ui, theme, picture, value, label, hint)
    })
}

pub(super) const OPTION_MARGIN: Margin = Margin::symmetric(12, 11);

/// A "?" that explains more when pointed at. For the few settings a sentence
/// can't tell.
pub(super) fn more(ui: &mut egui::Ui, theme: Theme, text: &str) {
    help_mark(ui, theme).on_hover_text(text);
}

/// The "?" alone, for a tooltip with more than text.
pub(super) fn help_mark(ui: &mut egui::Ui, theme: Theme) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
    let color = if response.hovered() {
        theme::text_primary(theme)
    } else {
        widgets::accent(theme)
    };
    widgets::paint_question(ui, rect, color);
    response
}

/// What `option_row` holds, without its pane.
pub(super) fn option_content(
    ui: &mut egui::Ui,
    theme: Theme,
    picture: &'static str,
    value: &mut bool,
    label: &str,
    hint: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        widgets::glyph(ui, picture, PICTURE);
        let width = ui.available_width() - widgets::SWITCH.x - 12.0;
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 5.0;
            let title = egui::RichText::new(label)
                .size(14.5)
                .color(theme::text_primary(theme));
            if ui
                .add(egui::Label::new(title).wrap().selectable(false).sense(Sense::click()))
                .clicked()
            {
                *value = !*value;
                changed = true;
            }
            ui.add(
                egui::Label::new(
                    egui::RichText::new(hint)
                        .size(12.5)
                        .color(theme::text_tertiary(theme)),
                )
                .wrap(),
            );
        });
        changed |= widgets::switch(ui, value);
    });
    changed
}

fn draw_about(ui: &mut egui::Ui, theme: Theme, app: &App, clicks: &mut Clicks) {
    let clicks = std::cell::RefCell::new(clicks);
    widgets::two_columns(
        ui,
        |ui| {
            ui.vertical_centered(|ui| {
                // App icon — pre-decoded into a TextureHandle in App::new because
                // egui_extras isn't built with the "image" feature, so PNGs from
                // `bytes://` would render as the red error placeholder.
                if let Some(handle) = app.about_icon() {
                    ui.add(egui::Image::new(handle).fit_to_exact_size(egui::vec2(56.0, 56.0)));
                }
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("KrosmOrganizer")
                        .size(18.0)
                        .strong()
                        .color(theme::text_primary(theme)),
                );
                ui.label(
                    egui::RichText::new(format!("v{} · {LICENSE_LABEL}", env!("CARGO_PKG_VERSION")))
                        .size(13.0)
                        .color(theme::text_tertiary(theme)),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(t!("about.independent"))
                        .size(12.0)
                        .color(theme::text_secondary(theme)),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(t!("about.ankama_credit"))
                        .size(12.0)
                        .color(theme::text_tertiary(theme)),
                );
            });
            ui.add_space(10.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(t!("about.contact"))
                        .size(13.0)
                        .strong()
                        .color(widgets::accent(theme)),
                );
            });
            let clicks = &mut **clicks.borrow_mut();
            ui.add_space(10.0);
            clicks.github = github_link(ui, theme).clicked();
            ui.add_space(8.0);
            clicks.bug = action_row(ui, theme, &t!("about.report_bug"), BUG_GLYPH, false).clicked();
            ui.add_space(8.0);
            clicks.config_dir =
                action_row(ui, theme, &t!("about.open_config_dir"), FOLDER_GLYPH, false).clicked();
        },
        |ui| {
            let clicks = &mut **clicks.borrow_mut();
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(t!("about.credits"))
                        .size(14.0)
                        .strong()
                        .color(widgets::accent(theme)),
                );
                for (heading, credits) in CREDITS {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(t!(heading))
                            .size(13.0)
                            .strong()
                            .color(theme::text_primary(theme)),
                    );
                    for &(name, url, what) in credits {
                        let text = egui::RichText::new(name)
                            .size(13.0)
                            .underline()
                            .color(link_color(theme));
                        if ui.link(text).clicked() {
                            clicks.link = Some(url);
                        }
                        ui.label(
                            egui::RichText::new(t!(what))
                                .size(12.0)
                                .color(theme::text_secondary(theme)),
                        );
                    }
                }
            });
            ui.add_space(12.0);
            let mut update_check = app.update_check();
            if option_row(
                ui,
                theme,
                "about",
                &mut update_check,
                &t!("settings.update_check"),
                &t!("settings.update_check_hint"),
            ) {
                clicks.update_check = Some(update_check);
            }
            ui.add_space(8.0);
            clicks.update_action = update_button(ui, theme, app);
        },
    );
}

// WARNING SIGN and FILE FOLDER: only the bundled emoji fonts carry them
// (egui feature `monochrome_emoji_fonts`).
const BUG_GLYPH: &str = "\u{26A0}";
const FOLDER_GLYPH: &str = "\u{1F4C1}";

fn github_link(ui: &mut egui::Ui, theme: Theme) -> egui::Response {
    let height = 36.0;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::click());

    let (bg, border) = row_palette(theme, response.hovered());
    ui.painter().rect_filled(rect, 8.0, bg);
    ui.painter()
        .rect_stroke(rect, 8.0, Stroke::new(widgets::RIM, border), StrokeKind::Inside);

    // Layout: [12 px pad] [logo 18×18] [8 px gap] [label] [auto] [→ 12 px pad]
    let logo_size = egui::vec2(18.0, 18.0);
    let logo_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 12.0, rect.center().y - logo_size.y / 2.0),
        logo_size,
    );
    let tint = if response.hovered() {
        theme::text_primary(theme)
    } else {
        theme::text_secondary(theme)
    };
    egui::Image::from_bytes("bytes://github.svg", crate::assets::GITHUB_SVG)
        .fit_to_exact_size(logo_size)
        .tint(tint)
        .paint_at(ui, logo_rect);

    let label_pos = egui::pos2(logo_rect.right() + 8.0, rect.center().y);
    ui.painter().text(
        label_pos,
        egui::Align2::LEFT_CENTER,
        "Harukay-Soft/KrosmOrganizer",
        egui::FontId::proportional(15.0),
        theme::text_primary(theme),
    );

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Check for updates, then install the one found. True when clicked while
/// there is something to do.
fn update_button(ui: &mut egui::Ui, theme: Theme, app: &App) -> bool {
    let status = app.update_status();
    let version = app
        .update_found()
        .map(|r| r.version.to_string())
        .unwrap_or_default();
    let (label, note) = match status {
        UpdateStatus::Unknown => (t!("update.check_now"), None),
        UpdateStatus::Checking => (t!("update.checking"), None),
        UpdateStatus::UpToDate => (t!("update.check_now"), Some(t!("update.up_to_date"))),
        UpdateStatus::CheckFailed => (t!("update.check_now"), Some(t!("update.check_failed"))),
        UpdateStatus::Available => (t!("update.install_version", version = version), None),
        UpdateStatus::Installing => (
            t!("update.installing", percent = app.install_percent()),
            None,
        ),
        UpdateStatus::InstallFailed => (t!("update.open_page"), Some(t!("update.failed"))),
    };
    let row = action_row(ui, theme, &label, "", false);
    let clicked = row.clicked();
    let turn = motion::spin(ui.ctx(), row.id, clicked, status == UpdateStatus::Checking);
    let at = egui::pos2(row.rect.left() + 23.0, row.rect.center().y);
    widgets::refresh_mark(ui.painter(), at, turn, theme::text_secondary(theme));
    if status == UpdateStatus::Installing {
        ui.add_space(6.0);
        widgets::progress_bar(ui, theme, app.install_percent());
    }
    if let Some(note) = note {
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(note)
                    .size(12.5)
                    .color(theme::text_secondary(theme)),
            );
        });
    }
    clicked && !matches!(status, UpdateStatus::Checking | UpdateStatus::Installing)
}

/// Generic "icon + label, full width, click anywhere" row used for the
/// bug / config-dir actions. Keeps the visual rhythm of the github row.
/// A button as wide as its column. `marked`: rimmed in a softened accent.
fn action_row(
    ui: &mut egui::Ui,
    theme: Theme,
    label: &str,
    glyph: &str,
    marked: bool,
) -> egui::Response {
    let height = 32.0;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::click());

    let (bg, border) = row_palette(theme, response.hovered());
    let border = if marked { widgets::accent(theme).gamma_multiply(0.55) } else { border };
    ui.painter().rect_filled(rect, 8.0, bg);
    ui.painter()
        .rect_stroke(rect, 8.0, Stroke::new(widgets::RIM, border), StrokeKind::Inside);

    ui.painter().text(
        egui::pos2(rect.left() + 16.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        glyph,
        egui::FontId::proportional(15.0),
        theme::text_secondary(theme),
    );
    ui.painter().text(
        egui::pos2(rect.left() + 38.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        theme::text_primary(theme),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn row_palette(theme: Theme, hovered: bool) -> (Color32, Color32) {
    match theme {
        Theme::Dark | Theme::Black => {
            let base = Color32::from_rgb(0x19, 0x13, 0x2C);
            let bg = if hovered {
                Color32::from_rgb(0x2C, 0x1B, 0x44)
            } else {
                base
            };
            (bg, theme::BORDER_SUBTLE_DARK)
        }
        Theme::Light => {
            let base = Color32::from_rgb(0xDD, 0xE5, 0xF7);
            let bg = if hovered {
                Color32::from_rgb(0xCF, 0xDA, 0xF2)
            } else {
                base
            };
            (bg, theme::BORDER_SUBTLE_LIGHT)
        }
    }
}
