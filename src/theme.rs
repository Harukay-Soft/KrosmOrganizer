use eframe::egui;
use egui::Color32;
use serde::{Deserialize, Serialize};

/// `Dark` is the Krosmoz theme, the default; `Black` is the dark theme proper,
/// on true black. The names are those written in `config.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    Light,
    Dark,
    Black,
}

impl Theme {
    /// In the order the menu lists them.
    pub const ALL: [Theme; 3] = [Theme::Dark, Theme::Light, Theme::Black];
}

// Dark palette.
pub const BG_WINDOW_DARK: Color32 = Color32::from_rgb(0x0A, 0x09, 0x17);
pub const BG_ROW_DARK: Color32 = Color32::from_rgb(0x14, 0x10, 0x24);
pub const BORDER_SUBTLE_DARK: Color32 = Color32::from_rgba_premultiplied(0x14, 0x18, 0x22, 0x20);
pub const BORDER_STRONG_DARK: Color32 = Color32::from_rgba_premultiplied(0x22, 0x2C, 0x3C, 0x3C);
pub const TEXT_PRIMARY_DARK: Color32 = Color32::from_rgb(0xEA, 0xF4, 0xFF);
pub const TEXT_SECONDARY_DARK: Color32 = Color32::from_rgb(0xB3, 0xC6, 0xE8);
pub const TEXT_TERTIARY_DARK: Color32 = Color32::from_rgb(0x80, 0x93, 0xBE);
pub const ACTIVE_DARK: Color32 = Color32::from_rgb(0x97, 0xC4, 0x59);

// Conflict palette (dark)
pub const CONFLICT_ROW_BG_DARK: Color32 = Color32::from_rgb(0x2A, 0x18, 0x18);
pub const CONFLICT_BORDER_DARK: Color32 = Color32::from_rgba_premultiplied(0xE2, 0x4B, 0x4A, 0x60);
pub const CONFLICT_PILL_BG_DARK: Color32 = Color32::from_rgb(0x50, 0x13, 0x13);
pub const CONFLICT_PILL_TEXT_DARK: Color32 = Color32::from_rgb(0xF0, 0x95, 0x95);

// Light palette. Warm grey window with off-white rows: pure white rows on a
// near-white window glared and left the rows without visible edges.
pub const BG_WINDOW_LIGHT: Color32 = Color32::from_rgb(0xE5, 0xEB, 0xF8);
pub const BG_ROW_LIGHT: Color32 = Color32::from_rgb(0xF5, 0xF8, 0xFF);
// Black at low alpha: a light border must darken what is under it.
pub const BORDER_SUBTLE_LIGHT: Color32 = Color32::from_rgba_premultiplied(0x00, 0x00, 0x00, 0x1C);
pub const BORDER_STRONG_LIGHT: Color32 = Color32::from_rgba_premultiplied(0x00, 0x00, 0x00, 0x2E);
pub const TEXT_PRIMARY_LIGHT: Color32 = Color32::from_rgb(0x14, 0x1D, 0x40);
pub const TEXT_SECONDARY_LIGHT: Color32 = Color32::from_rgb(0x34, 0x41, 0x6C);
pub const TEXT_TERTIARY_LIGHT: Color32 = Color32::from_rgb(0x56, 0x63, 0x8E);
pub const ACTIVE_LIGHT: Color32 = Color32::from_rgb(0x63, 0x99, 0x22);

// Conflict palette (light)
pub const CONFLICT_ROW_BG_LIGHT: Color32 = Color32::from_rgb(0xFC, 0xEB, 0xEB);
pub const CONFLICT_BORDER_LIGHT: Color32 = Color32::from_rgba_premultiplied(0xE2, 0x4B, 0x4A, 0x99);
pub const CONFLICT_PILL_BG_LIGHT: Color32 = Color32::from_rgba_premultiplied(0xF0, 0x95, 0x95, 0x66);
pub const CONFLICT_PILL_TEXT_LIGHT: Color32 = Color32::from_rgb(0x99, 0x3C, 0x1D);

// Primary buttons: the order note and the dialogs.
pub const BUTTON_PRIMARY_BG_DARK: Color32 = Color32::from_rgb(0x8A, 0xCD, 0xE0);
pub const BUTTON_PRIMARY_TEXT_DARK: Color32 = Color32::from_rgb(0x07, 0x10, 0x2C);
pub const BUTTON_PRIMARY_BG_LIGHT: Color32 = Color32::from_rgb(0x1D, 0x2C, 0x66);
pub const BUTTON_PRIMARY_TEXT_LIGHT: Color32 = Color32::from_rgb(0xF5, 0xF8, 0xFF);

/// Lilita One in front of egui's fonts, which stay behind it for the symbols it
/// lacks, and text widgets two points larger than egui's defaults.
pub fn install_fonts(ctx: &egui::Context) {
    use egui::{FontFamily, FontId, TextStyle};

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "ui".into(),
        std::sync::Arc::new(egui::FontData::from_static(crate::assets::UI_FONT_TTF)),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.entry(family).or_default().insert(0, "ui".into());
    }
    // Neither "ui" nor egui's proportional fonts draw arrows; its monospace
    // one does.
    fonts.families.entry(FontFamily::Proportional).or_default().push("Hack".into());
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|style| {
        // egui waits half a second from the mouse's last move, however small:
        // a hand that never quite rests would wait for seconds.
        style.interaction.tooltip_delay = 0.12;
        style.interaction.show_tooltips_only_when_still = false;
        // None while the mouse travels: from one button to the next, they would
        // come and go all the way.
        style.interaction.tooltip_grace_time = 0.0;
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(11.0)),
            (TextStyle::Body, FontId::proportional(15.0)),
            (TextStyle::Button, FontId::proportional(15.0)),
            (TextStyle::Heading, FontId::proportional(20.0)),
            (TextStyle::Monospace, FontId::monospace(14.0)),
        ]
        .into();
        // Scroll bars stay thin under the pointer: a widening one covered
        // the buttons next to it.
        style.spacing.scroll.floating_width = 3.0;
        style.spacing.scroll.bar_width = 4.0;
    });
    // The scale is a setting: egui's own zoom shortcuts would drift from it.
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

pub fn apply(ctx: &egui::Context, theme: Theme) {
    let mut visuals = match theme {
        Theme::Dark | Theme::Black => egui::Visuals::dark(),
        Theme::Light => egui::Visuals::light(),
    };
    match theme {
        Theme::Dark | Theme::Black => {
            visuals.window_fill = BG_WINDOW_DARK;
            visuals.panel_fill = BG_WINDOW_DARK;
            visuals.extreme_bg_color = BG_ROW_DARK;
            visuals.override_text_color = Some(TEXT_PRIMARY_DARK);
            visuals.widgets.noninteractive.bg_stroke =
                egui::Stroke::new(1.5, BORDER_SUBTLE_DARK);
            visuals.widgets.inactive.bg_stroke =
                egui::Stroke::new(1.5, BORDER_STRONG_DARK);
        }
        Theme::Light => {
            visuals.window_fill = BG_WINDOW_LIGHT;
            visuals.panel_fill = BG_WINDOW_LIGHT;
            visuals.extreme_bg_color = BG_ROW_LIGHT;
            visuals.override_text_color = Some(TEXT_PRIMARY_LIGHT);
            visuals.widgets.noninteractive.bg_stroke =
                egui::Stroke::new(1.5, BORDER_SUBTLE_LIGHT);
            visuals.widgets.inactive.bg_stroke =
                egui::Stroke::new(1.5, BORDER_STRONG_LIGHT);
        }
    }
    if theme == Theme::Black {
        visuals.window_fill = window_bg(theme);
        visuals.panel_fill = window_bg(theme);
        visuals.extreme_bg_color = Color32::from_rgb(0x08, 0x07, 0x0D);
    }
    // egui's own buttons and menus are grey: give them the window's blue.
    let (fill, lit) = match theme {
        Theme::Dark | Theme::Black => (
            Color32::from_rgb(0x24, 0x1A, 0x3A),
            Color32::from_rgb(0x38, 0x22, 0x50),
        ),
        Theme::Light => (
            Color32::from_rgb(0xD6, 0xE0, 0xF6),
            Color32::from_rgb(0xC6, 0xD3, 0xF0),
        ),
    };
    for (widget, color) in [
        (&mut visuals.widgets.inactive, fill),
        (&mut visuals.widgets.hovered, lit),
        (&mut visuals.widgets.active, lit),
        (&mut visuals.widgets.open, fill),
    ] {
        widget.bg_fill = color;
        widget.weak_bg_fill = color;
    }
    // One thickness in every state: egui counts the rim in a button's size, and
    // the ones around it would move as the pointer passes.
    let rim = visuals.widgets.inactive.bg_stroke.width;
    visuals.widgets.hovered.bg_stroke.width = rim;
    visuals.widgets.active.bg_stroke.width = rim;
    visuals.widgets.open.bg_stroke.width = rim;
    let round = egui::CornerRadius::same(9);
    visuals.widgets.noninteractive.corner_radius = round;
    visuals.widgets.inactive.corner_radius = round;
    visuals.widgets.hovered.corner_radius = round;
    visuals.widgets.active.corner_radius = round;
    visuals.widgets.open.corner_radius = round;
    // Tips, lists that open: the same glass and rim as the cards.
    visuals.window_fill = match theme {
        Theme::Dark => Color32::from_rgb(0x1C, 0x16, 0x33),
        Theme::Black => Color32::from_rgb(0x0B, 0x09, 0x14),
        Theme::Light => Color32::from_rgb(0xF3, 0xF6, 0xFD),
    };
    visuals.window_stroke = egui::Stroke::new(2.0, match theme {
        Theme::Dark | Theme::Black => Color32::from_rgb(0x5A, 0x4C, 0x8E),
        Theme::Light => Color32::from_rgb(0x9A, 0xA8, 0xD6),
    });
    visuals.window_corner_radius = egui::CornerRadius::same(12);
    visuals.menu_corner_radius = egui::CornerRadius::same(12);
    ctx.set_visuals(visuals);
}

pub fn window_bg(theme: Theme) -> Color32 {
    match theme {
        Theme::Black => Color32::BLACK,
        Theme::Dark => BG_WINDOW_DARK,
        Theme::Light => BG_WINDOW_LIGHT,
    }
}

pub fn text_primary(theme: Theme) -> Color32 {
    match theme {
        Theme::Dark | Theme::Black => TEXT_PRIMARY_DARK,
        Theme::Light => TEXT_PRIMARY_LIGHT,
    }
}

pub fn text_secondary(theme: Theme) -> Color32 {
    match theme {
        Theme::Dark | Theme::Black => TEXT_SECONDARY_DARK,
        Theme::Light => TEXT_SECONDARY_LIGHT,
    }
}

pub fn text_tertiary(theme: Theme) -> Color32 {
    match theme {
        Theme::Dark | Theme::Black => TEXT_TERTIARY_DARK,
        Theme::Light => TEXT_TERTIARY_LIGHT,
    }
}

pub fn hover_bg(theme: Theme) -> Color32 {
    match theme {
        Theme::Dark | Theme::Black => Color32::from_rgba_premultiplied(0x18, 0x18, 0x18, 0x18),
        Theme::Light => Color32::from_rgba_premultiplied(0x00, 0x00, 0x00, 0x12),
    }
}

/// `(bg, text)` for the primary full-width Activer button.
pub fn button_primary(theme: Theme) -> (Color32, Color32) {
    match theme {
        Theme::Dark | Theme::Black => (BUTTON_PRIMARY_BG_DARK, BUTTON_PRIMARY_TEXT_DARK),
        Theme::Light => (BUTTON_PRIMARY_BG_LIGHT, BUTTON_PRIMARY_TEXT_LIGHT),
    }
}

/// Returns `(row_bg, border, pill_bg, pill_text)` for the conflict palette.
pub fn conflict_palette(theme: Theme) -> (Color32, Color32, Color32, Color32) {
    match theme {
        Theme::Dark | Theme::Black => (
            CONFLICT_ROW_BG_DARK,
            CONFLICT_BORDER_DARK,
            CONFLICT_PILL_BG_DARK,
            CONFLICT_PILL_TEXT_DARK,
        ),
        Theme::Light => (
            CONFLICT_ROW_BG_LIGHT,
            CONFLICT_BORDER_LIGHT,
            CONFLICT_PILL_BG_LIGHT,
            CONFLICT_PILL_TEXT_LIGHT,
        ),
    }
}
