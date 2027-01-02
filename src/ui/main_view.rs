use crate::app::{class_label, Toast};
use crate::assets::RETRO_CLASS_PNGS;
use std::collections::HashSet;

use eframe::egui;
use egui::{Color32, CornerRadius, Frame, Margin, Sense, Stroke, StrokeKind, Vec2};
use rust_i18n::t;

use crate::app::App;
use crate::dofus::{DetectedWindow, Game};
use crate::movemode::{self, Mode};
use crate::notify::Kind;
use crate::ui::settings::autofocus::full_label;
use crate::ui::motion;
use crate::ui::widgets;
use crate::platform::{self, WindowId};
use crate::theme::{self, Theme};
use crate::triggers::{BindingTarget, SlotKey, Trigger};

pub fn draw(ui: &mut egui::Ui, app: &mut App) {
    let theme = app.theme();
    let ctx = ui.ctx().clone();
    let ctx = &ctx;
    let snapshot = app.windows_snapshot();
    // Project cycle_order × snapshot into the visible ordered list.
    // `cycle_order` is the source of truth for ordering — App keeps it in
    // sync with newly detected slots in `ensure_cycle_order_covers_snapshot`.
    let ordered: Vec<DetectedWindow> =
        crate::app::grouped(app.cycle_order(), &snapshot.load())
            .into_iter()
            .cloned()
            .collect();

    let conflicts = app.conflicting_triggers();

    // What a short list leaves free, above the shortcuts.
    let spare = (ui.available_height() - app.content_height()).max(0.0);

    // Out of the scrolling list, so that it is never pushed off the window.
    let bottom = egui::Panel::bottom("activation")
        .frame(Frame::new().inner_margin(Margin::symmetric(12, 10)))
        .show_separator_line(false)
        .resizable(false)
        .show(ui, |ui| {
            draw_active_buttons(ui, ctx, theme, app);
        })
        .response
        .rect
        .height();

    egui::CentralPanel::default()
        .frame(
            // The right margin is mostly inside the list, so that its scroll
            // bar runs along the window's edge, past the rows' close crosses.
            Frame::new().inner_margin(Margin { left: 12, right: 12 - BAR_ROOM, top: 12, bottom: 12 }),
        )
        .show(ui, |ui| {
            let scroll = egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .scroll_bar_visibility(if app.list_scrolls() {
                    egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                } else {
                    // About to grow with the list, the window needs none.
                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden
                })
                .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - f32::from(BAR_ROOM));
                super::update::draw_banner(ui, app);
                draw_summary(ui, theme, ordered.len(), || app.refresh_list());
                ui.add_space(10.0);

                if ordered.is_empty() {
                    ui.add_space(spare / 2.0);
                    draw_empty_state(ui, theme);
                    ui.add_space(spare / 2.0);
                } else {
                    draw_account_lists(ui, theme, app, &ordered, &conflicts);
                    draw_close_all(ui, theme, app);
                    ui.add_space(spare);
                }

                draw_conflict_banner(ui, theme, &conflicts);

                ui.add_space(8.0);
                let accounts: Vec<&DetectedWindow> = ordered.iter().collect();
                draw_shortcuts(ui, theme, app, &accounts, &conflicts);
            });
            app.set_content_height(ctx, scroll.content_size.y - spare + 24.0 + bottom);
        });
    draw_toast(ctx, theme, app);
}

/// Kept free at the right of the list for its scroll bar.
const BAR_ROOM: i8 = 9;

const CROSS_RED: Color32 = Color32::from_rgb(0xE2, 0x4B, 0x4A);

/// A red cross and its label: one click closes every client.
fn draw_close_all(ui: &mut egui::Ui, theme: Theme, app: &mut App) {
    ui.add_space(2.0);
    if close_all_button(ui, theme, &t!("main.close_all")).clicked() {
        app.close_all();
    }
}

fn close_all_button(ui: &mut egui::Ui, theme: Theme, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(14.0),
        theme::text_primary(theme),
    );
    // As wide as its text, in the middle of its line.
    let (line, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::hover());
    let width = galley.size().x + 9.0 + 8.0 + 36.0;
    let rect = egui::Rect::from_center_size(line.center(), Vec2::new(width, line.height()));
    let response = ui.interact(rect, ui.make_persistent_id("close_all"), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let pane = widgets::glass(theme, rect, 12.0, hovered.then_some(CROSS_RED), hovered);
    ui.painter().add(egui::Shape::Vec(pane));
    let cross = 9.0;
    let left = rect.center().x - (cross + 8.0 + galley.size().x) / 2.0;
    let c = egui::pos2(left + cross / 2.0, rect.center().y);
    let h = cross / 2.0;
    for (from, to) in [((-h, -h), (h, h)), ((-h, h), (h, -h))] {
        ui.painter().line_segment(
            [c + Vec2::from(from), c + Vec2::from(to)],
            Stroke::new(2.0, CROSS_RED),
        );
    }
    let pos = egui::pos2(left + cross + 8.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, theme::text_primary(theme));
    response
}

/// Short note at the top of the window: what was asked is done, or failed.
fn draw_toast(ctx: &egui::Context, theme: Theme, app: &App) {
    let Some((toast, until)) = app.toast() else { return };
    let text = match toast {
        Toast::OrderApplied => t!("main.order_applied"),
        Toast::InviteCopied => t!("main.invite_copied"),
        Toast::CopyFailed => t!("main.copy_failed"),
        Toast::Exported => t!("settings.exported"),
        Toast::FileFailed => t!("settings.file_failed"),
        Toast::SoundFailed => t!("overlay.turn_failed"),
        Toast::Imported => t!("settings.imported"),
        Toast::Reset => t!("settings.reset_done"),
        Toast::MountSent => t!("main.mount_sent", name = app.mount_name()),
        Toast::Refreshed => t!("main.refreshed"),
        Toast::UpToDate => t!("update.up_to_date"),
        Toast::UpdateFound(version) => t!("update.available", version = version),
        Toast::CheckFailed => t!("update.check_failed"),
    };
    let failed = matches!(
        toast,
        Toast::CopyFailed | Toast::FileFailed | Toast::SoundFailed | Toast::CheckFailed
    );
    let left = until.saturating_duration_since(std::time::Instant::now());
    if left.is_zero() {
        return;
    }
    let opacity = motion::leaving(ctx, left.as_secs_f32());
    egui::Area::new(egui::Id::unique("toast"))
        .order(egui::Order::Tooltip)
        .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 46.0))
        .interactable(false)
        .show(ctx, |ui| {
            ui.multiply_opacity(opacity);
            let behind = ui.painter().add(egui::Shape::Noop);
            let shown = Frame::new()
                .inner_margin(Margin::symmetric(14, 9))
                .show(ui, |ui| ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 9.0;
                    widgets::glyph(ui, if failed { "close" } else { "accept" }, 18.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(text).size(14.0).color(theme::text_primary(theme)),
                        )
                        .extend(),
                    );
                }));
            let note = widgets::card(theme, shown.response.rect);
            ui.painter().set(behind, note);
        });
}

/// Two buttons side by side: the state in force in its colour, the other grey.
fn draw_active_buttons(ui: &mut egui::Ui, ctx: &egui::Context, theme: Theme, app: &mut App) {
    const GAP: f32 = 10.0;
    let active = app.is_active();
    let width = (ui.available_width() - GAP) / 2.0;
    let mut asked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (wanted, label, fill) in [
            (true, t!("main.enabled"), widgets::ON_FILL),
            (false, t!("main.disabled"), widgets::OFF_FILL),
        ] {
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(width, 42.0), Sense::click());
            let selected = wanted == active;
            if response.hovered() && !selected {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let lit = motion::toggle(ui.ctx(), response.id, selected);
            if lit < 1.0 {
                let pane = widgets::glass(theme, rect, 14.0, None, response.hovered());
                ui.painter().add(egui::Shape::Vec(pane));
            }
            if lit > 0.0 {
                let mut over = ui.painter().clone();
                over.multiply_opacity(lit);
                over.add(egui::Shape::Vec(widgets::banded(rect, 14.0, fill)));
            }
            let text = mix(theme::text_tertiary(theme), Color32::WHITE, lit);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(15.0),
                text,
            );
            if response.clicked() && !selected {
                asked = Some(wanted);
            }
            response.on_hover_text(match wanted {
                true if app.activate_puts_away() => t!("main.enabled_tip_tray"),
                true => t!("main.enabled_tip"),
                false => t!("main.disabled_tip"),
            });
        }
    });
    match asked {
        Some(true) => app.request_activate(ctx),
        Some(false) => app.request_deactivate(),
        None => {}
    }

    if !active && app.activate_puts_away() {
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(t!("main.activate_hint"))
                    .size(13.0)
                    .color(theme::text_tertiary(theme)),
            );
        });
    }
}

fn draw_summary(ui: &mut egui::Ui, theme: Theme, count: usize, on_refresh: impl FnOnce()) {
    ui.horizontal(|ui| {
        let label = match count {
            0 => t!("main.accounts_zero").to_string(),
            1 => t!("main.accounts_one").to_string(),
            n => t!("main.accounts_many", count = n.to_string()).to_string(),
        };
        ui.label(
            egui::RichText::new(label)
                .size(15.0)
                .color(theme::text_secondary(theme)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if refresh_button(ui, theme).clicked() {
                on_refresh();
            }
        });
    });
}

fn refresh_button(ui: &mut egui::Ui, theme: Theme) -> egui::Response {
    let size = Vec2::new(26.0, 22.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 4.0, theme::hover_bg(theme));
    }
    let turn = motion::spin(ui.ctx(), response.id, response.clicked(), false);
    widgets::refresh_mark(ui.painter(), rect.center(), turn, theme::text_secondary(theme));
    response.on_hover_text(t!("header.tooltip_refresh").to_string())
}

fn draw_empty_state(ui: &mut egui::Ui, theme: Theme) {
    ui.add_space(20.0);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(t!("main.empty_title").to_string())
                .size(15.0)
                .color(theme::text_primary(theme)),
        );
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(t!("main.empty_hint").to_string())
                .size(13.0)
                .color(theme::text_primary(theme)),
        );
    });
}

/// One list per game, headed by its name when both run. A row only moves
/// within its game.
fn draw_account_lists(
    ui: &mut egui::Ui,
    theme: Theme,
    app: &mut App,
    ordered: &[DetectedWindow],
    conflicts: &HashSet<Trigger>,
) {
    let (mut unity, mut retro): (Vec<DetectedWindow>, Vec<DetectedWindow>) =
        ordered.iter().cloned().partition(|w| w.game == Game::Unity);
    let mixed = !unity.is_empty() && !retro.is_empty();
    let pre_order: Vec<SlotKey> = ordered.iter().map(|w| w.slot_key.clone()).collect();
    let retro_name = t!("main.game_retro");
    for (game, title, list) in [
        (Game::Unity, "DOFUS 3", &mut unity),
        (Game::Retro, &*retro_name, &mut retro),
    ] {
        let notices = game == Game::Retro && platform::HAS_NOTIFICATIONS && !list.is_empty();
        // Sets the second game apart from the first.
        if game == Game::Retro && mixed {
            ui.add_space(GAME_GAP);
        }
        if notices {
            draw_notice_header(ui, theme, app, title);
            // Sets the switches for every character apart from the rows.
            ui.add_space(EVERYONE_GAP);
        } else if !list.is_empty() && (mixed || platform::HAS_MOVE_MODE) {
            draw_game_title(ui, theme, app, title, game);
            // Keeps the mode's light clear of the first row.
            ui.add_space(TITLE_GAP);
        }
        draw_account_list(ui, theme, app, game, list, conflicts);
    }

    // egui_dnd reorders the lists in place during the drag — push to App
    // whenever they differ from what we projected at the start of the frame.
    let new_order: Vec<SlotKey> = unity.iter().chain(&retro).map(|w| w.slot_key.clone()).collect();
    if new_order != pre_order {
        app.apply_drag_drop(new_order);
    }
}

/// Width kept for a row's shortcut, so that the columns of switches line up.
const PILL_SLOT: f32 = 96.0;
const NOTICE_GAP: f32 = 5.0;
const GAME_GAP: f32 = 16.0;
const EVERYONE_GAP: f32 = 14.0;
const TITLE_GAP: f32 = 10.0;
/// Room between the capsule and what it holds.
const EVERYONE_PADDING: Vec2 = Vec2::new(14.0, 5.0);

/// The game's name, and above the rows' switches, those for every character.
fn draw_notice_header(ui: &mut egui::Ui, theme: Theme, app: &mut App, title: &str) {
    let mut prefs = app.autofocus().clone();
    // Room for the capsule's title, which rises above the row.
    ui.add_space(widgets::NOTCH);
    ui.horizontal(|ui| {
        draw_game_title(ui, theme, app, title, Game::Retro);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = NOTICE_GAP;
            // The rows' own margin and border, then their shortcut.
            ui.add_space(13.0);
            ui.allocate_exact_size(Vec2::new(PILL_SLOT, widgets::NOTICE.y), Sense::hover());
            // Painted once the switches and their label are placed.
            let frame = ui.painter().add(egui::Shape::Noop);
            let mut span = egui::Rect::NOTHING;
            for kind in Kind::ALL.into_iter().rev() {
                let on = prefs.is_on(kind);
                let (rect, response) = ui.allocate_exact_size(widgets::NOTICE, Sense::click());
                let hovered = response.hovered();
                let lit = motion::toggle(ui.ctx(), response.id, on);
                widgets::paint_notice(ui, theme, kind_picture(kind), rect, lit, false, hovered);
                if hovered {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if response.clicked() {
                    prefs.set(kind, !on);
                }
                span = span.union(rect);
                response.on_hover_text(notice_tooltip(kind, on, false));
            }
            ui.add_space(4.0);
            let label = ui.label(
                egui::RichText::new(t!("autofocus.everyone"))
                    .size(13.0)
                    .strong()
                    .color(widgets::game_color(theme, Game::Retro)),
            );
            span = span.union(label.rect);
            let pill = span.expand2(EVERYONE_PADDING);
            let gold = widgets::game_color(theme, Game::Retro);
            let title = ui.painter().layout_no_wrap(
                t!("autofocus.label").into_owned(),
                egui::FontId::proportional(11.5),
                gold,
            );
            // The title, then a "?" that says what it is.
            const MARK: f32 = 12.5;
            let named = title.size().x + 4.0 + MARK;
            let middle = pill.center().x;
            ui.painter().set(frame, widgets::everyone_frame(theme, pill, middle, named));
            let (left, y) = (middle - named / 2.0, pill.top() - 3.0);
            ui.painter().galley(egui::pos2(left, y - title.size().y / 2.0), title, gold);
            let mark = egui::pos2(left + named - MARK / 2.0, y);
            let mark = egui::Rect::from_center_size(mark, Vec2::splat(MARK));
            let help = ui.interact(mark, ui.scope_id().with("autofocus-help"), Sense::hover());
            let color = if help.hovered() { theme::text_primary(theme) } else { gold };
            widgets::paint_question(ui, mark, color);
            help.on_hover_text(t!("autofocus.about"));
        });
    });
    app.set_autofocus(prefs);
}

/// A game's name, with the light of the mode that turns its pages.
fn draw_game_title(ui: &mut egui::Ui, theme: Theme, app: &App, title: &str, game: Game) {
    const LIGHT: f32 = 24.0;
    let color = widgets::game_color(theme, game);
    if !platform::HAS_MOVE_MODE {
        widgets::section(ui, color, title);
        return;
    }
    let mode = match game {
        Game::Unity => Mode::Quest,
        Game::Retro => Mode::Move,
    };
    let rect = widgets::section_marked(ui, color, title, LIGHT);
    let on = movemode::is_active(mode);
    widgets::paint_mode_light(ui, rect, mode.picture(), on);
    let state = if on { t!("move.state_on") } else { t!("move.state_off") };
    let shortcut = match app.binding_for(&mode.target()) {
        Some(key) => t!("main.mode_key", key = key.display_label()),
        None => {
            let tab = match mode {
                Mode::Quest => "Dofus 3".into(),
                Mode::Move => t!("settings.tab_autofocus"),
            };
            t!("main.mode_no_key", tab = tab)
        }
    };
    let id = egui::Id::unique(("mode_light", game));
    ui.interact(rect, id, Sense::hover())
        .on_hover_text(format!("{} · {state}\n{}\n{shortcut}", mode.title(), mode.hint()));
}

fn kind_picture(kind: Kind) -> &'static str {
    match kind {
        Kind::Combat => "combat",
        Kind::PrivateMessage => "message",
        Kind::Group => "group",
        Kind::Trade => "trade",
        Kind::Craft => "craft",
        Kind::Challenge => "challenge",
        Kind::Perceptor => "perceptor",
    }
}

fn notice_tooltip(kind: Kind, on: bool, off_for_all: bool) -> String {
    let state = if off_for_all {
        t!("autofocus.all_off")
    } else if on {
        t!("autofocus.on_state")
    } else {
        t!("autofocus.off")
    };
    format!("{} : {state}", full_label(kind))
}

// `&mut Vec` is required by egui_dnd::show_vec; `&mut [_]` would not type-check.
#[allow(clippy::ptr_arg)]
fn draw_account_list(
    ui: &mut egui::Ui,
    theme: Theme,
    app: &mut App,
    game: Game,
    list: &mut Vec<DetectedWindow>,
    conflicts: &HashSet<Trigger>,
) {
    let mut row_action: Option<RowAction> = None;

    // The whole row drags: a slightly shaky click must stay a click.
    let drag = egui_dnd::DragDropConfig {
        click_tolerance: 6.0,
        click_tolerance_timeout: std::time::Duration::from_millis(400),
        ..egui_dnd::DragDropConfig::mouse()
    };
    egui_dnd::dnd(ui, egui::Id::unique(("accounts_dnd", game))).with_mouse_config(drag).show_vec(
        list,
        |ui, w, handle, _state| {
            let in_conflict = app
                .binding_for_account(&w.slot_key)
                .map(|t| conflicts.contains(&t))
                .unwrap_or(false);
            let action = draw_account_row(ui, theme, app, w, handle, in_conflict);
            if action.is_some() {
                row_action = action;
            }
        },
    );

    if let Some(action) = row_action {
        match action {
            RowAction::PillClicked(slot) => app.bind_target(BindingTarget::Account(slot)),
            RowAction::HeadPicked { slot, head } => app.set_retro_icon(slot, head),
            RowAction::NoticeClicked { slot, kind } => {
                let mut prefs = app.autofocus().clone();
                let on = prefs.is_on_for(kind, &slot);
                prefs.set_for(kind, &slot, !on);
                app.set_autofocus(prefs);
            }
            // A second click within a few seconds forces a frozen client.
            RowAction::CloseClicked { hwnd } => crate::close::request(hwnd),
            RowAction::InviteClicked { slot } => app.copy_invite(&slot),
            // One click, one Shift+D, to this client alone.
            RowAction::MountClicked { slot, hwnd } => app.send_mount(hwnd, &slot),
            RowAction::RowClicked { slot, hwnd } => {
                platform::focus_window(hwnd);
                app.set_cycle_current(slot);
            }
        }
    }
}

#[derive(Debug)]
enum RowAction {
    PillClicked(SlotKey),
    HeadPicked { slot: SlotKey, head: Option<&'static str> },
    RowClicked { slot: SlotKey, hwnd: WindowId },
    NoticeClicked { slot: SlotKey, kind: Kind },
    MountClicked { slot: SlotKey, hwnd: WindowId },
    CloseClicked { hwnd: WindowId },
    InviteClicked { slot: SlotKey },
}

fn draw_account_row(
    ui: &mut egui::Ui,
    theme: Theme,
    app: &App,
    w: &DetectedWindow,
    handle: egui_dnd::Handle<'_>,
    in_conflict: bool,
) -> Option<RowAction> {
    let id = ui.make_persistent_id(("row", &w.slot_key));
    let is_main = app.main_character() == Some(w.slot_key.as_str());
    // Not the main character: the others are invited from there.
    let can_invite = w.game == Game::Unity
        && platform::HAS_CLIPBOARD
        && !is_main;
    let prior_hovered = ui
        .ctx()
        .read_response(id)
        .map(|r| r.hovered())
        .unwrap_or(false);

    let avail_width = ui.available_width();
    let mut pill_rect: Option<egui::Rect> = None;
    let mut head_resp: Option<egui::Response> = None;
    let mut notices: Vec<(Kind, egui::Rect)> = Vec::new();
    let mut mount_rect: Option<egui::Rect> = None;
    let mut invite_rect: Option<egui::Rect> = None;
    let mut star_rect: Option<egui::Rect> = None;
    // Where a name too long to show whole sits.
    let mut cut_name: Option<egui::Rect> = None;

    let behind = ui.painter().add(egui::Shape::Noop);
    let mut frame_resp = None;
    handle.show_drag_cursor_on_hover(false).ui(ui, |ui| {
        let shown = Frame::new()
        .inner_margin(Margin::symmetric(13, 6))
        .show(ui, |ui| {
            // 24 inner_margin + 2 stroke = egui::Frame outer overhead.
            ui.set_min_width(avail_width - 26.0);
            ui.horizontal(|ui| {
                draw_drag_handle(ui, theme);
                ui.add_space(4.0);
                // The 32 px are reserved with or without a head: this frame
                // uses a 4 px vertical margin sized for it.
                let tex = app.head_name(w).and_then(|name| app.class_icon(name));
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                if let Some(tex) = tex {
                    egui::Image::new(tex).paint_at(ui, rect);
                } else if w.game == Game::Retro {
                    draw_empty_head(ui, theme, rect);
                }
                if w.game == Game::Retro {
                    head_resp = Some(resp);
                }
                ui.add_space(8.0);
                // What the logo, the key or button and the right side take.
                let action = match w.game {
                    Game::Unity if can_invite => {
                        widgets::invite_width(ui, &t!("main.invite")) + 16.0
                    }
                    Game::Retro if platform::HAS_MOUNT => widgets::MOUNT.x + 16.0,
                    _ => 0.0,
                };
                let switches = if w.game == Game::Retro && platform::HAS_NOTIFICATIONS {
                    Kind::ALL.len() as f32 * (widgets::NOTICE.x + NOTICE_GAP)
                } else {
                    0.0
                };
                let star = if is_main { STAR_SLOT } else { 0.0 };
                let room =
                    ui.available_width() - LOGO_SLOT - star - action - switches - PILL_SLOT - 16.0;
                let ink = theme::text_primary(theme);
                let (rect, cut) = draw_name(ui, &w.slot_key, 15.0, ink, room);
                cut_name = cut.then_some(rect);
                draw_game_logo(ui, theme, app, w.game);
                if is_main {
                    star_rect = Some(draw_star(ui));
                }
                if can_invite {
                    ui.add_space(8.0);
                    let width = widgets::invite_width(ui, &t!("main.invite"));
                    let size = Vec2::new(width, widgets::NOTICE.y);
                    invite_rect = Some(ui.allocate_exact_size(size, Sense::hover()).0);
                }
                if w.game == Game::Retro && platform::HAS_MOUNT {
                    ui.add_space(8.0);
                    mount_rect = Some(ui.allocate_exact_size(widgets::MOUNT, Sense::hover()).0);
                }
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = NOTICE_GAP;
                        ui.allocate_ui_with_layout(
                            Vec2::new(PILL_SLOT, widgets::NOTICE.y),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(PILL_SLOT);
                                let r = binding_pill(
                                    ui,
                                    theme,
                                    app.binding_for_account(&w.slot_key),
                                    in_conflict,
                                );
                                pill_rect = Some(r.rect);
                            },
                        );
                        if w.game == Game::Retro && platform::HAS_NOTIFICATIONS {
                            for kind in Kind::ALL.into_iter().rev() {
                                let (rect, _) =
                                    ui.allocate_exact_size(widgets::NOTICE, Sense::hover());
                                notices.push((kind, rect));
                            }
                        }
                    },
                );
            });
        });

        frame_resp = Some(shown);
    });
    let frame_resp = frame_resp?;

    let tint = in_conflict.then_some(widgets::OFF);
    let pane = widgets::glass(theme, frame_resp.response.rect, 14.0, tint, prior_hovered);
    ui.painter().set(behind, egui::Shape::Vec(pane));

    let row_resp = ui.interact(frame_resp.response.rect, id, Sense::click());
    if row_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // The close cross sits on the row's top right corner.
    let corner = frame_resp.response.rect.right_top() + Vec2::new(-4.0, 5.0);
    let cross = egui::Rect::from_center_size(corner, Vec2::splat(15.0));
    let on_cross = row_resp.hovered() && ui.rect_contains_pointer(cross);
    widgets::paint_close(ui, cross, on_cross);

    // Painted once the row knows what the pointer is over; like the head,
    // their clicks are told apart by position.
    let prefs = app.autofocus();
    let mut hovered_notice = None;
    for (kind, rect) in notices {
        let for_all = prefs.is_on(kind);
        let on = prefs.is_on_for(kind, &w.slot_key);
        let hovered = row_resp.hovered() && ui.rect_contains_pointer(rect);
        let lit = motion::toggle(ui.ctx(), id.with(kind as u8), on);
        widgets::paint_notice(ui, theme, kind_picture(kind), rect, lit, !for_all, hovered);
        if hovered {
            hovered_notice = Some((rect, kind, on, !for_all));
        }
    }
    // Painted before any early return, so that it never vanishes while the
    // pointer is over a neighbour.
    let mount_hovered = mount_rect.is_some_and(|rect| {
        let reach = rect.expand(widgets::MOUNT_REACH);
        let hovered = row_resp.hovered() && ui.rect_contains_pointer(reach);
        widgets::paint_key(ui, theme, "mount", rect, hovered);
        hovered
    });
    let invite_hovered = invite_rect.is_some_and(|rect| {
        let hovered = row_resp.hovered() && ui.rect_contains_pointer(rect);
        widgets::paint_invite(ui, theme, &t!("main.invite"), rect, hovered);
        hovered
    });
    let under_pointer =
        |rect: &egui::Rect| row_resp.hovered() && ui.rect_contains_pointer(*rect);
    if let Some(name) = cut_name.filter(under_pointer) {
        widgets::tip(&row_resp, name, &w.slot_key);
    }
    if let Some(star) = star_rect.filter(under_pointer) {
        widgets::tip(&row_resp, star, &t!("main_character.section"));
    }
    if on_cross {
        widgets::tip(&row_resp, cross, &t!("main.close_one", name = w.slot_key.as_str()));
        return row_resp.clicked().then_some(RowAction::CloseClicked { hwnd: w.hwnd });
    }
    if let Some(invite) = invite_rect.filter(|_| invite_hovered) {
        let name = w.slot_key.as_str();
        let hint = match app.main_character().filter(|_| app.inviter().is_some()) {
            Some(main) => t!("main.invite_hint_main", name = name, main = main),
            None => t!("main.invite_hint", name = name),
        };
        widgets::tip(&row_resp, invite, &hint);
        return row_resp
            .clicked()
            .then(|| RowAction::InviteClicked { slot: w.slot_key.clone() });
    }
    if let Some((rect, kind, on, off_for_all)) = hovered_notice {
        widgets::tip(&row_resp, rect, &notice_tooltip(kind, on, off_for_all));
        if row_resp.clicked() {
            return Some(RowAction::NoticeClicked { slot: w.slot_key.clone(), kind });
        }
        return None;
    }

    if let Some(mount) = mount_rect.filter(|_| mount_hovered) {
        widgets::tip(&row_resp, mount, &t!("main.mount"));
        return row_resp
            .clicked()
            .then(|| RowAction::MountClicked { slot: w.slot_key.clone(), hwnd: w.hwnd });
    }

    // The row lies over the head and takes its clicks: told apart by position.
    let clicked_at = row_resp.clicked().then(|| row_resp.interact_pointer_pos()).flatten();
    if let Some(head) = head_resp {
        let on_head = clicked_at.is_some_and(|p| head.rect.contains(p));
        if row_resp.hovered() && ui.rect_contains_pointer(head.rect) {
            widgets::tip(&row_resp, head.rect, &t!("main.pick_class"));
        }
        if let Some(picked) = head_picker(&head, app, on_head) {
            return Some(RowAction::HeadPicked { slot: w.slot_key.clone(), head: picked });
        }
        if on_head {
            return None;
        }
    }

    if !row_resp.clicked() {
        return None;
    }
    let on_pill = row_resp
        .interact_pointer_pos()
        .zip(pill_rect)
        .map(|(p, r)| r.contains(p))
        .unwrap_or(false);
    if on_pill {
        Some(RowAction::PillClicked(w.slot_key.clone()))
    } else {
        Some(RowAction::RowClicked {
            slot: w.slot_key.clone(),
            hwnd: w.hwnd,
        })
    }
}

/// Where a Retro character has no head yet: an invitation to pick one.
fn draw_empty_head(ui: &egui::Ui, theme: Theme, rect: egui::Rect) {
    let color = theme::text_tertiary(theme);
    ui.painter().circle_stroke(rect.center(), 13.0, Stroke::new(1.0, color));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "+",
        egui::FontId::proportional(17.0),
        color,
    );
}

/// Grid of the Retro heads under the row's head, opened by a click on it.
/// `Some` once something is chosen, `Some(None)` to go back to no head.
fn head_picker(anchor: &egui::Response, app: &App, toggle: bool) -> Option<Option<&'static str>> {
    let mut picked = None;
    egui::Popup::from_response(anchor)
        .open_memory(toggle.then_some(egui::SetOpenCommand::Toggle))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(2.0);
            // Three classes a line, each male beside its female: the heads
            // alternate that way in `RETRO_CLASS_PNGS`.
            for line in RETRO_CLASS_PNGS.chunks(6) {
                ui.horizontal(|ui| {
                    for (i, (name, _)) in line.iter().enumerate() {
                        // Sets one class apart from the next.
                        if i > 0 && i % 2 == 0 {
                            ui.add_space(10.0);
                        }
                        let Some(tex) = app.class_icon(name) else { continue };
                        let image = egui::Image::new(tex).fit_to_exact_size(Vec2::splat(34.0));
                        if ui
                            .add(egui::Button::image(image).frame_when_inactive(false))
                            .on_hover_text(head_label(name))
                            .clicked()
                        {
                            picked = Some(Some(*name));
                        }
                    }
                });
            }
            ui.add_space(4.0);
            if ui.button(t!("main.no_class")).clicked() {
                picked = Some(None);
            }
        });
    picked
}

/// What a head shows when hovered: its class, then M or F.
fn head_label(head: &str) -> String {
    let sex = head.rsplit_once('_').map_or("", |(_, sex)| sex);
    format!("{} {}", class_label(head), sex.to_uppercase())
}

/// The game's own logo next to the name, or its short name when the
/// executable yields none.
/// A character's name within `room`: at `size` on one line while it fits, then
/// smaller, then on two lines, and cut only past that. Returns where it sits
/// and whether it was cut.
fn draw_name(
    ui: &mut egui::Ui,
    name: &str,
    size: f32,
    ink: egui::Color32,
    room: f32,
) -> (egui::Rect, bool) {
    let room = room.max(60.0);
    let fit = |(size, rows): (f32, usize)| {
        let font = egui::FontId::proportional(size);
        let mut job = egui::text::LayoutJob::simple(name.to_owned(), font, ink, room);
        job.wrap.max_rows = rows;
        ui.painter().layout_job(job)
    };
    let galley = [(size, 1), (size - 1.0, 1), (size - 2.0, 1), (12.0, 2)]
        .into_iter()
        .map(fit)
        .find(|galley| !galley.elided)
        .unwrap_or_else(|| fit((11.0, 2)));
    let cut = galley.elided;
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    ui.painter().galley(rect.min, galley, ink);
    (rect, cut)
}

/// What `draw_star` takes.
const STAR_SLOT: f32 = 32.0;

/// Marks the main character, after its game's logo.
fn draw_star(ui: &mut egui::Ui) -> egui::Rect {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
    widgets::paint_star(ui.painter(), rect.center() + Vec2::new(0.0, 0.5), 7.5);
    rect
}

/// What `draw_game_logo` takes.
const LOGO_SLOT: f32 = 40.0;

fn draw_game_logo(ui: &mut egui::Ui, theme: Theme, app: &App, game: Game) {
    ui.add_space(6.0);
    let name = match game {
        Game::Unity => "Dofus 3".into(),
        Game::Retro => t!("main.game_retro"),
    };
    match app.game_icon(game) {
        Some(tex) => {
            ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::splat(18.0)))
                .on_hover_text(name);
        }
        None => {
            ui.label(
                egui::RichText::new(match game {
                    Game::Unity => "D3",
                    Game::Retro => "R",
                })
                .size(12.0)
                .color(theme::text_tertiary(theme)),
            )
            .on_hover_text(name);
        }
    }
}

/// The main character on the left, the cycle's two shortcuts on the right.
fn draw_shortcuts(
    ui: &mut egui::Ui,
    theme: Theme,
    app: &mut App,
    ordered: &[&DetectedWindow],
    conflicts: &HashSet<Trigger>,
) {
    const CYCLE_WIDTH: f32 = 236.0;
    const GAP: f32 = 10.0;
    ui.add_space(4.0);
    let width = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        let top_down = egui::Layout::top_down(egui::Align::Min);
        let left = (width - CYCLE_WIDTH - GAP).max(0.0);
        ui.allocate_ui_with_layout(Vec2::new(left, 0.0), top_down, |ui| {
            ui.set_width(left);
            // In the colour of the game the character plays.
            let main = ordered.iter().find(|w| Some(w.slot_key.as_str()) == app.main_character());
            let color = main.map_or(widgets::lavender(theme), |w| widgets::game_color(theme, w.game));
            widgets::section(ui, color, &t!("main_character.section"));
            ui.add_space(6.0);
            draw_main_character(ui, theme, app, ordered, conflicts);
        });
        ui.allocate_ui_with_layout(Vec2::new(CYCLE_WIDTH, 0.0), top_down, |ui| {
            ui.set_width(CYCLE_WIDTH);
            widgets::section(ui, widgets::lavender(theme), &t!("cycle.section"));
            ui.add_space(6.0);
            for (target, label) in [
                (BindingTarget::CycleNext, t!("cycle.next")),
                (BindingTarget::CyclePrev, t!("cycle.prev")),
            ] {
                let towards = if target == BindingTarget::CycleNext { 1.0 } else { -1.0 };
                let binding = app.binding_for(&target);
                let conflict = binding.is_some_and(|t| conflicts.contains(&t));
                if draw_cycle_row(ui, theme, &label, towards, binding, conflict) {
                    app.bind_target(target);
                }
                ui.add_space(4.0);
            }
        });
    });
}

/// Who the main character is, and the shortcut that brings it forward. Left
/// empty while the character saved is not connected.
fn draw_main_character(
    ui: &mut egui::Ui,
    theme: Theme,
    app: &mut App,
    ordered: &[&DetectedWindow],
    conflicts: &HashSet<Trigger>,
) {
    let chosen = ordered.iter().find(|w| Some(w.slot_key.as_str()) == app.main_character()).copied();
    let binding = app.binding_for(&BindingTarget::Main);
    let in_conflict = binding.is_some_and(|t| conflicts.contains(&t));
    let id = ui.make_persistent_id("main_character");
    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let avail_width = ui.available_width();
    let mut pill_rect = None;

    let behind = ui.painter().add(egui::Shape::Noop);
    let frame = Frame::new()
        .inner_margin(Margin::symmetric(13, 0))
        .show(ui, |ui| {
            ui.set_min_width(avail_width - 26.0);
            // As high as the two cycle rows beside it.
            ui.allocate_ui_with_layout(
                Vec2::new(avail_width - 26.0, 68.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_height(68.0);
                    let (spot, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                    match chosen.and_then(|w| app.head_name(w)).and_then(|n| app.class_icon(n)) {
                        Some(tex) => egui::Image::new(tex).paint_at(ui, spot),
                        None => draw_empty_head(ui, theme, spot),
                    }
                    ui.add_space(8.0);
                    match chosen {
                        Some(w) => {
                            // Room for the logo and the shortcut after it.
                            let room = ui.available_width() - LOGO_SLOT - STAR_SLOT - PILL_SLOT - 8.0;
                            let ink = theme::text_primary(theme);
                            draw_name(ui, &w.slot_key, 16.0, ink, room);
                        }
                        None => {
                            let none = egui::RichText::new(t!("main_character.none"));
                            let none = none.color(theme::text_tertiary(theme));
                            ui.label(none.size(16.0).strong());
                        }
                    }
                    if let Some(w) = chosen {
                        draw_game_logo(ui, theme, app, w.game);
                        draw_star(ui);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        pill_rect = Some(binding_pill(ui, theme, binding, in_conflict).rect);
                    });
                },
            );
        });
    let rect = frame.response.rect;
    let tint = in_conflict.then_some(widgets::OFF);
    let pane = widgets::glass(theme, rect, 14.0, tint, hovered);
    ui.painter().set(behind, egui::Shape::Vec(pane));

    let resp = ui.interact(rect, id, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let over_pill = pill_rect.is_some_and(|r| resp.hovered() && ui.rect_contains_pointer(r));
    let on_pill = resp.clicked()
        && resp.interact_pointer_pos().zip(pill_rect).is_some_and(|(p, r)| r.contains(p));
    if !over_pill {
        widgets::tip(&resp, rect, &t!("main_character.pick"));
    }
    if on_pill {
        app.bind_target(BindingTarget::Main);
    }

    let mut picked = None;
    egui::Popup::from_response(&resp)
        .open_memory((resp.clicked() && !on_pill).then_some(egui::SetOpenCommand::Toggle))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.set_min_width(220.0);
            for w in ordered {
                let tex = app.head_name(w).and_then(|n| app.class_icon(n));
                let selected = chosen.is_some_and(|c| c.slot_key == w.slot_key);
                let row = ui.horizontal(|ui| {
                    let (spot, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                    if let Some(tex) = tex {
                        egui::Image::new(tex).paint_at(ui, spot);
                    }
                    ui.add_space(4.0);
                    let ink = if selected { theme::text_primary(theme) } else { theme::text_secondary(theme) };
                    ui.label(egui::RichText::new(w.slot_key.as_str()).size(14.5).color(ink));
                });
                let id = ui.make_persistent_id(("main_row", w.slot_key.as_str()));
                let clicked = widgets::menu_row(ui, theme, row.response.rect, id).clicked();
                if clicked {
                    picked = Some(Some(w.slot_key.clone()));
                }
            }
            ui.separator();
            let row = ui.horizontal(|ui| {
                ui.add_space(4.0);
                let ink = theme::text_secondary(theme);
                ui.label(egui::RichText::new(t!("main_character.clear")).size(14.5).color(ink));
            });
            let id = ui.make_persistent_id("main_row_none");
            if widgets::menu_row(ui, theme, row.response.rect, id).clicked() {
                picked = Some(None);
            }
        });
    if let Some(picked) = picked {
        app.set_main_character(picked);
    }
}

/// Returns true if the user clicked the pill — caller opens the capture modal.
fn draw_cycle_row(
    ui: &mut egui::Ui,
    theme: Theme,
    label: &str,
    towards: f32,
    binding: Option<Trigger>,
    in_conflict: bool,
) -> bool {
    let id = ui.make_persistent_id(("cycle_row", label));
    let prior_hovered = ui
        .ctx()
        .read_response(id)
        .map(|r| r.hovered())
        .unwrap_or(false);
    let avail_width = ui.available_width();
    let mut clicked = false;

    let behind = ui.painter().add(egui::Shape::Noop);
    let frame_resp = Frame::new()
        .inner_margin(Margin::symmetric(13, 5))
        .show(ui, |ui| {
            ui.set_min_width(avail_width - 26.0);
            // A set height centres the label on the pill.
            let line = Vec2::new(avail_width - 26.0, 24.0);
            let centred = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(line, centred, |ui| {
                ui.set_min_height(24.0);
                ui.label(
                    egui::RichText::new(label)
                        .size(14.0)
                        .strong()
                        .color(theme::text_primary(theme)),
                );
                widgets::arrow(ui, Vec2::new(towards, 0.0), theme::text_primary(theme));
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let r = binding_pill(ui, theme, binding, in_conflict);
                        clicked = r.clicked();
                    },
                );
            });
        });

    let tint = in_conflict.then_some(widgets::OFF);
    let pane = widgets::glass(theme, frame_resp.response.rect, 14.0, tint, prior_hovered);
    ui.painter().set(behind, egui::Shape::Vec(pane));

    // Only the shortcut takes clicks: sensing them here would cover it, and
    // take its cursor and its light.
    ui.interact(frame_resp.response.rect, id, Sense::hover());
    clicked
}

fn draw_drag_handle(ui: &mut egui::Ui, theme: Theme) {
    // Allocate the full row height (matches the 32 px class icon) so the
    // dots stay vertically centered. Without this, horizontal layout uses
    // the first-allocated element's height as baseline and the handle
    // ends up flush with the top of the row.
    let size = Vec2::new(10.0, 32.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let color = theme::text_tertiary(theme);
    let cx0 = rect.left() + 2.5;
    let cx1 = rect.left() + 7.5;
    let cy_mid = rect.center().y;
    let cys = [cy_mid - 5.0, cy_mid, cy_mid + 5.0];
    let r = 1.4;
    let painter = ui.painter();
    for cy in cys {
        painter.circle_filled(egui::pos2(cx0, cy), r, color);
        painter.circle_filled(egui::pos2(cx1, cy), r, color);
    }
}

pub(super) fn binding_pill(
    ui: &mut egui::Ui,
    theme: Theme,
    binding: Option<Trigger>,
    in_conflict: bool,
) -> egui::Response {
    let label = match binding {
        Some(t) => t.display_label(),
        None => t!("binding.set").to_string(),
    };
    let has_binding = binding.is_some();

    let font = egui::FontId::monospace(12.6);
    let inner = ui.ctx().fonts_mut(|f| {
        f.layout_no_wrap(label.clone(), font.clone(), Color32::WHITE)
            .size()
    });
    let pad = Vec2::new(8.0, 4.5);
    let pill_size = Vec2::new(inner.x + pad.x * 2.0, inner.y + pad.y * 2.0)
        .max(Vec2::new(47.0, 22.0));

    let (rect, response) = ui.allocate_exact_size(pill_size, Sense::click());

    let (bg, border, txt) = if in_conflict {
        let (_row_bg, b, pill_bg, pill_text) = theme::conflict_palette(theme);
        let bg = if response.hovered() {
            mix(pill_bg, Color32::WHITE, 0.08)
        } else {
            pill_bg
        };
        (bg, b, pill_text)
    } else {
        pill_colors(theme, has_binding, response.hovered())
    };
    ui.painter()
        .add(widgets::gradient(rect, 7.0, mix(bg, Color32::WHITE, 0.10), bg));
    ui.painter()
        .rect_stroke(rect, 7.0, Stroke::new(2.5, border), StrokeKind::Inside);
    ui.painter()
        .text(rect.center(), egui::Align2::CENTER_CENTER, &label, font, txt);

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn draw_conflict_banner(ui: &mut egui::Ui, theme: Theme, conflicts: &HashSet<Trigger>) {
    if conflicts.is_empty() {
        return;
    }
    let (_row_bg, border, pill_bg, pill_text) = theme::conflict_palette(theme);
    ui.add_space(6.0);
    Frame::new()
        .fill(pill_bg)
        .corner_radius(CornerRadius::same(6))
        .stroke(Stroke::new(widgets::RIM, border))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            // -22 = -(2 * inner_margin) - (2 * stroke), see draw_account_row.
            ui.set_min_width(ui.available_width() - 22.0);
            // Stable order across frames for readability.
            let mut sorted: Vec<&Trigger> = conflicts.iter().collect();
            sorted.sort_by_key(|t| t.display_label());
            for trig in sorted {
                ui.label(
                    egui::RichText::new(t!(
                        "binding.conflict",
                        trigger = trig.display_label()
                    ))
                    .size(13.0)
                    .color(pill_text),
                );
            }
        });
}

/// Panel width 360 minus the panel margins (24) and the banner's margins
/// and stroke (22).
fn pill_colors(theme: Theme, has_binding: bool, hovered: bool) -> (Color32, Color32, Color32) {
    // A full rim in the theme's accent, so that the keys and what may be
    // clicked to set one stand out from their rows.
    let accent = widgets::accent(theme);
    let (bg_set, bg_unset, txt_set, txt_unset) = match theme {
        Theme::Dark | Theme::Black => (
            Color32::from_rgb(0x2B, 0x22, 0x4C),
            Color32::from_rgb(0x15, 0x10, 0x26),
            Color32::WHITE,
            theme::TEXT_SECONDARY_DARK,
        ),
        Theme::Light => (
            Color32::WHITE,
            Color32::from_rgb(0xE9, 0xEE, 0xFB),
            Color32::from_rgb(0x14, 0x1C, 0x40),
            theme::TEXT_SECONDARY_LIGHT,
        ),
    };
    let (bg, border, txt) = if has_binding {
        (bg_set, accent, txt_set)
    } else {
        (bg_unset, accent.gamma_multiply(0.65), txt_unset)
    };
    if hovered {
        let bg_h = mix(bg, Color32::WHITE, 0.06);
        (bg_h, border, txt)
    } else {
        (bg, border, txt)
    }
}

/// Linearly blend two sRGB colors **in linear-light space**, so a 50% mix
/// of black and white actually looks half-bright instead of washed-out.
/// Alpha is mixed linearly (the texture path is already premultiplied
/// in egui, alpha here is just the pixel's coverage).
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;

    let lr = srgb_to_linear(a.r()) * inv + srgb_to_linear(b.r()) * t;
    let lg = srgb_to_linear(a.g()) * inv + srgb_to_linear(b.g()) * t;
    let lb = srgb_to_linear(a.b()) * inv + srgb_to_linear(b.b()) * t;

    Color32::from_rgba_unmultiplied(
        linear_to_srgb(lr),
        linear_to_srgb(lg),
        linear_to_srgb(lb),
        (a.a() as f32 * inv + b.a() as f32 * t).round() as u8,
    )
}

fn srgb_to_linear(byte: u8) -> f32 {
    let c = byte as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_t_zero_returns_a() {
        let a = Color32::from_rgb(10, 20, 30);
        let b = Color32::from_rgb(200, 100, 50);
        let m = mix(a, b, 0.0);
        assert_eq!(m.r(), 10);
        assert_eq!(m.g(), 20);
        assert_eq!(m.b(), 30);
    }

    #[test]
    fn mix_t_one_returns_b() {
        let a = Color32::from_rgb(10, 20, 30);
        let b = Color32::from_rgb(200, 100, 50);
        let m = mix(a, b, 1.0);
        assert_eq!(m.r(), 200);
        assert_eq!(m.g(), 100);
        assert_eq!(m.b(), 50);
    }

    #[test]
    fn mix_clamps_negative_t_to_zero() {
        let a = Color32::from_rgb(10, 20, 30);
        let b = Color32::from_rgb(200, 100, 50);
        let m = mix(a, b, -0.5);
        assert_eq!(m.r(), 10);
        assert_eq!(m.g(), 20);
        assert_eq!(m.b(), 30);
    }

    #[test]
    fn mix_clamps_t_above_one() {
        let a = Color32::from_rgb(10, 20, 30);
        let b = Color32::from_rgb(200, 100, 50);
        let m = mix(a, b, 2.0);
        assert_eq!(m.r(), 200);
        assert_eq!(m.g(), 100);
        assert_eq!(m.b(), 50);
    }

    /// Gamma-correct midpoint between black and a saturated color. The
    /// result is brighter than a naïve sRGB linear mix (e.g. r=200 mid =
    /// ~146, not 100) because we blend in linear-light space and re-encode.
    /// Tolerance ±2 bytes for f32 rounding noise across rustc versions.
    #[test]
    fn mix_t_half_gamma_correct_midpoint() {
        let a = Color32::from_rgb(0, 0, 0);
        let b = Color32::from_rgb(200, 100, 50);
        let m = mix(a, b, 0.5);
        approx_eq(m.r(), 146);
        approx_eq(m.g(), 71);
        approx_eq(m.b(), 32);
    }

    #[test]
    fn mix_t_half_black_to_white_is_perceptual_grey() {
        // Naïve linear midpoint = 128; gamma-correct ≈ 188 (perceptual
        // half-brightness in sRGB).
        let m = mix(Color32::BLACK, Color32::WHITE, 0.5);
        approx_eq(m.r(), 188);
        approx_eq(m.g(), 188);
        approx_eq(m.b(), 188);
    }

    fn approx_eq(actual: u8, expected: u8) {
        let diff = (actual as i32 - expected as i32).abs();
        assert!(
            diff <= 2,
            "expected ~{expected}, got {actual} (diff {diff})"
        );
    }

    #[test]
    fn mix_preserves_alpha_channel() {
        let a = Color32::from_rgba_unmultiplied(0, 0, 0, 100);
        let b = Color32::from_rgba_unmultiplied(255, 255, 255, 200);
        let m = mix(a, b, 0.5);
        assert_eq!(m.a(), 150);
    }
}
