//! A shadow under every piece of text, which egui doesn't offer: added to
//! the shapes of each frame just before they are painted.

use eframe::egui;
use egui::epaint::{Shape, TextShape};
use egui::{Color32, FullOutput, Stroke, Vec2};

/// Just under and to the right of the text.
const OFFSET: Vec2 = Vec2::new(0.8, 1.2);

pub struct TextShadow;

impl egui::Plugin for TextShadow {
    fn debug_name(&self) -> &'static str {
        "text shadow"
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut FullOutput) {
        // The light theme's text is dark: what sets it off there is light.
        let dark = ctx.global_style().visuals.dark_mode;
        let color = if dark {
            Color32::from_black_alpha(210)
        } else {
            Color32::from_white_alpha(70)
        };
        for clipped in &mut output.shapes {
            shade(&mut clipped.shape, color, dark);
        }
    }
}

/// Whether `text` is inked like the theme's own: light on dark, or dark on
/// light. The reverse sits on a button of its own, where a shadow only smears.
fn stands_on_theme(text: &TextShape, dark: bool) -> bool {
    let ink = text
        .override_text_color
        .or_else(|| text.galley.job.sections.first().map(|s| s.format.color))
        .filter(|&c| c != Color32::PLACEHOLDER)
        .unwrap_or(text.fallback_color)
        .to_opaque();
    let light = (u32::from(ink.r()) * 3 + u32::from(ink.g()) * 6 + u32::from(ink.b())) / 10;
    if dark { light > 90 } else { light < 170 }
}

/// How opaque `text` is painted, 0 to 1: a fade only reaches the glyphs, not
/// the colours asked for. Its shadow fades with it.
fn opacity(text: &TextShape) -> f32 {
    let glyph = text.galley.rows.iter().find_map(|row| {
        let visuals = &row.row.visuals;
        visuals.mesh.vertices.get(visuals.glyph_vertex_range.start).map(|v| v.color)
    });
    let ink = text
        .override_text_color
        .or(glyph.filter(|&c| c != Color32::PLACEHOLDER))
        .unwrap_or(text.fallback_color);
    f32::from(ink.a()) / 255.0 * text.opacity_factor
}

fn shade(shape: &mut Shape, color: Color32, dark: bool) {
    match shape {
        Shape::Vec(shapes) => shapes.iter_mut().for_each(|s| shade(s, color, dark)),
        Shape::Text(text) if stands_on_theme(text, dark) => {
            let mut under = text.clone();
            under.pos += OFFSET;
            under.override_text_color = Some(color.gamma_multiply(opacity(text)));
            under.opacity_factor = 1.0;
            under.underline = Stroke::NONE;
            let above = std::mem::replace(shape, Shape::Noop);
            *shape = Shape::Vec(vec![Shape::Text(under), above]);
        }
        _ => {}
    }
}
