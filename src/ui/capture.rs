use eframe::egui;
use egui::{Frame, Margin};
use rust_i18n::t;

use crate::app::App;
use crate::movemode::Mode;
use crate::theme;
use crate::ui::{motion, widgets};
use crate::triggers::{BindingTarget, MouseBtn, Trigger, WheelDir};

pub fn draw(ctx: &egui::Context, app: &mut App) {
    // Closes at once: the key just picked must be seen.
    let t = motion::card(ctx, "capture", app.capture_state().is_some());
    let Some(target) = app.capture_state().cloned() else {
        return;
    };
    let theme = app.theme();

    // 1) Esc clears any existing binding for this target, then closes the modal.
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.clear_binding(&target);
        app.cancel_capture();
        return;
    }

    // 2) Try to capture the first valid trigger from this frame's events.
    let captured = ctx.input(|i| extract_first_trigger(&i.events));
    if let Some(trigger) = captured {
        app.commit_binding(target.clone(), trigger);
        return;
    }

    // Render the modal overlay (semi-transparent backdrop + centered card).
    let screen_rect = ctx.content_rect();

    let target_label = match &target {
        BindingTarget::Account(slot) => {
            t!("binding.for_account", name = slot.as_str()).to_string()
        }
        BindingTarget::CycleNext => t!("cycle.next").to_string(),
        BindingTarget::CyclePrev => t!("cycle.prev").to_string(),
        BindingTarget::MoveMode => Mode::Move.title().to_string(),
        BindingTarget::QuestMode => Mode::Quest.title().to_string(),
        BindingTarget::Main => t!("main_character.section").to_string(),
        BindingTarget::ToggleOverlay => t!("overlay.shortcut").to_string(),
    };

    egui::Area::new(egui::Id::unique("capture_overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen_rect.left_top())
        .fade_in(false)
        .show(ctx, |ui| {
            ui.multiply_opacity(t);
            ui.painter()
                .rect_filled(screen_rect, 0.0, widgets::backdrop(theme));

            let card_size = egui::vec2(330.0, 190.0);
            let card_rect = egui::Rect::from_center_size(screen_rect.center(), card_size);
            motion::grow(ui, t, card_rect, |ui| ui.scope_builder(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                let card = ui.painter().add(egui::Shape::Noop);
                let shown = Frame::new()
                    .inner_margin(Margin::symmetric(18, 16))
                    .show(ui, |ui| {
                        ui.set_min_size(card_size - egui::vec2(36.0, 32.0));
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(t!("binding.modal_title").to_uppercase())
                                    .size(13.0)
                                    .color(widgets::lavender(theme)),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(target_label)
                                    .size(16.0)
                                    .strong()
                                    .color(theme::text_primary(theme)),
                            );
                            ui.add_space(14.0);
                            widgets::glyph(ui, "shortcuts", 34.0);
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new(t!("binding.prompt"))
                                    .size(13.0)
                                    .color(theme::text_secondary(theme)),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(t!("binding.cancel_hint"))
                                    .size(12.0)
                                    .color(theme::text_tertiary(theme)),
                            );
                        });
                    });
                ui.painter().set(card, widgets::card(theme, shown.response.rect));
            }));
        });
}

fn extract_first_trigger(events: &[egui::Event]) -> Option<Trigger> {
    for ev in events {
        match ev {
            egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat: false,
                ..
            } => {
                if matches!(key, egui::Key::Escape) {
                    continue;
                }
                if let Some(trigger) = Trigger::from_key_event(*key, *physical_key) {
                    return Some(trigger);
                }
            }
            egui::Event::PointerButton {
                button,
                pressed: true,
                ..
            } => match button {
                egui::PointerButton::Middle => return Some(Trigger::Mouse(MouseBtn::Middle)),
                egui::PointerButton::Extra1 => return Some(Trigger::Mouse(MouseBtn::X1)),
                egui::PointerButton::Extra2 => return Some(Trigger::Mouse(MouseBtn::X2)),
                _ => {}
            },
            // Line deltas only: Windows reports every wheel in lines.
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta,
                ..
            } => {
                if delta.y > 0.5 {
                    return Some(Trigger::Wheel(WheelDir::Up));
                }
                if delta.y < -0.5 {
                    return Some(Trigger::Wheel(WheelDir::Down));
                }
            }
            _ => {}
        }
    }
    None
}
