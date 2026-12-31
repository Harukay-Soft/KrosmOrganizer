//! Small controls shared by the main screen and the settings: coloured
//! pictures, on/off switches, state colours.

use eframe::egui;
use egui::emath::GuiRounding as _;
use egui::epaint::{Mesh, PathShape, PathStroke, Shadow};
use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2};

use crate::theme::Theme;

/// Smooth at any size: mipmaps keep a shrunk picture from turning jagged.
pub const SMOOTH: egui::TextureOptions = egui::TextureOptions {
    mipmap_mode: Some(egui::TextureFilter::Linear),
    ..egui::TextureOptions::LINEAR
};

/// Corners of the window itself.
pub const WINDOW_RADIUS: f32 = 14.0;
/// Width of the rims.
pub const RIM: f32 = 3.0;

/// A key of glass with a picture, for an action: rimmed in the accent colour.
pub fn paint_key(ui: &egui::Ui, theme: Theme, name: &str, rect: Rect, hovered: bool) {
    let key = rect.shrink(1.0);
    let color = accent(theme);
    if hovered {
        ui.painter()
            .rect_filled(key, CornerRadius::same(9), color.gamma_multiply(0.18));
    }
    ui.painter().rect_stroke(
        key,
        CornerRadius::same(9),
        Stroke::new(RIM, color.gamma_multiply(if hovered { 1.0 } else { 0.6 })),
        StrokeKind::Inside,
    );
    paint_glyph(ui, name, rect.shrink(6.0), 1.0);
}

/// A small red cross in a disc: closes what it sits on.
pub fn paint_close(ui: &egui::Ui, rect: Rect, hovered: bool) {
    let centre = rect.center();
    let radius = rect.width() / 2.0;
    let painter = ui.painter();
    painter.circle(
        centre,
        radius,
        if hovered { OFF } else { OFF_FILL },
        Stroke::new(1.0, OFF),
    );
    let arm = radius * 0.42;
    for turn in [1.0, -1.0] {
        let half = Vec2::new(arm, arm * turn);
        painter.line_segment([centre - half, centre + half], Stroke::new(1.8, Color32::WHITE));
    }
}

/// The red square of the overlay's close-all button, smaller than the room
/// that answers its clicks, so it weighs no more than the picture above the
/// dots. Returns where it went, for its cross.
pub fn paint_close_square(painter: &egui::Painter, rect: Rect, hovered: bool) -> Rect {
    let side = (rect.width() * 0.72).round().max(7.0);
    // On whole points: a picture half a pixel off blurs.
    let inset = ((rect.width() - side) / 2.0).round();
    let square = Rect::from_min_size(rect.min + Vec2::splat(inset), Vec2::splat(side));
    painter.rect(
        square,
        CornerRadius::same((side * 0.15).round() as u8),
        if hovered { OFF } else { OFF_FILL },
        Stroke::new(1.0, OFF),
        StrokeKind::Inside,
    );
    square
}

const INVITE_FONT: f32 = 13.5;

fn invite_galley(ui: &egui::Ui, label: &str, color: Color32) -> std::sync::Arc<egui::Galley> {
    ui.painter()
        .layout_no_wrap(label.to_owned(), egui::FontId::proportional(INVITE_FONT), color)
}

/// Width of the invitation key: its picture, then its word.
pub fn invite_width(ui: &egui::Ui, label: &str) -> f32 {
    invite_galley(ui, label, Color32::WHITE).size().x + 44.0
}

/// The group's picture and "Invite" on a key like the mount's.
pub fn paint_invite(ui: &egui::Ui, theme: Theme, label: &str, rect: Rect, hovered: bool) {
    let key = rect.shrink(1.0);
    let color = accent(theme);
    if hovered {
        ui.painter()
            .rect_filled(key, CornerRadius::same(9), color.gamma_multiply(0.18));
    }
    ui.painter().rect_stroke(
        key,
        CornerRadius::same(9),
        Stroke::new(RIM, color.gamma_multiply(if hovered { 1.0 } else { 0.6 })),
        StrokeKind::Inside,
    );
    let picture = Rect::from_center_size(
        egui::pos2(key.left() + 18.0, key.center().y),
        Vec2::splat(22.0),
    );
    paint_glyph(ui, "group", picture, 1.0);
    let ink = crate::theme::text_primary(theme);
    let galley = invite_galley(ui, label, ink);
    let at = egui::pos2(picture.right() + 4.0, key.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, ink);
}

/// Green for on, red for off: the same everywhere.
pub const ON: Color32 = Color32::from_rgb(0x6F, 0xB8, 0x3C);
pub const OFF: Color32 = Color32::from_rgb(0xD9, 0x48, 0x47);
/// Their darker shades, under white text.
pub const ON_FILL: Color32 = Color32::from_rgb(0x46, 0x76, 0x30);
pub const OFF_FILL: Color32 = Color32::from_rgb(0x99, 0x3D, 0x34);

pub fn state_color(on: bool) -> Color32 {
    if on {
        ON
    } else {
        OFF
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

/// The two ends of the rims' shading: muted cyan, muted magenta.
fn rim_ends(theme: Theme) -> (Color32, Color32) {
    match theme {
        Theme::Dark | Theme::Black => (
            Color32::from_rgb(0x3E, 0x7F, 0x9E),
            Color32::from_rgb(0x84, 0x3C, 0x84),
        ),
        // Deeper: pale panes would swallow a pale rim.
        Theme::Light => (
            Color32::from_rgb(0x2E, 0x86, 0xAE),
            Color32::from_rgb(0x96, 0x3E, 0x92),
        ),
    }
}

/// The rim's colour at `p`: cyan at the left of `rect`, magenta at the right,
/// tipped a little downwards.
fn rim_at(theme: Theme, rect: Rect, p: Pos2) -> Color32 {
    let (cyan, magenta) = rim_ends(theme);
    let across = (p.x - rect.left()) / rect.width().max(1.0);
    let down = (p.y - rect.top()) / rect.height().max(1.0);
    mix(cyan, magenta, across * 0.85 + down * 0.15)
}

/// The points round a rounded rectangle, with enough on the straight sides
/// for a shading to follow them.
fn outline(rect: Rect, radius: f32) -> Vec<Pos2> {
    const STEPS: usize = 8;
    const SPANS: usize = 16;
    let radius = radius.min(rect.height() / 2.0).min(rect.width() / 2.0);
    let inner = rect.shrink(radius);
    let corners = [
        (inner.right_bottom(), 0.0_f32),
        (inner.left_bottom(), 90.0),
        (inner.left_top(), 180.0),
        (inner.right_top(), 270.0),
    ];
    let arc = |centre: Pos2, degrees: f32| {
        let angle = degrees.to_radians();
        centre + radius * Vec2::new(angle.cos(), angle.sin())
    };
    let mut points = Vec::new();
    for (i, (centre, from)) in corners.into_iter().enumerate() {
        for step in 0..=STEPS {
            points.push(arc(centre, from + 90.0 * step as f32 / STEPS as f32));
        }
        // The straight side to the next corner.
        let (next, next_from) = corners[(i + 1) % 4];
        let (a, b) = (arc(centre, from + 90.0), arc(next, next_from));
        for span in 1..SPANS {
            points.push(a.lerp(b, span as f32 / SPANS as f32));
        }
    }
    points
}

/// A rim of `width` just inside `rect`, shaded from cyan to magenta.
pub fn gradient_rim(theme: Theme, rect: Rect, radius: f32, width: f32, opacity: f32) -> Shape {
    let half = width / 2.0;
    let line = rect.shrink(half);
    let stroke = PathStroke::new_uv(width, move |_, p| {
        rim_at(theme, line, p).gamma_multiply(opacity)
    });
    Shape::Path(PathShape {
        points: outline(line, radius - half),
        closed: true,
        fill: Color32::TRANSPARENT,
        stroke,
    })
}

/// A rounded rectangle shaded from `top` to `bottom`.
pub fn gradient(rect: Rect, radius: f32, top: Color32, bottom: Color32) -> Shape {
    const STEPS: usize = 8;
    let radius = radius.min(rect.height() / 2.0).min(rect.width() / 2.0);
    let inner = rect.shrink(radius);
    let corners = [
        (inner.right_bottom(), 0.0_f32),
        (inner.left_bottom(), 90.0),
        (inner.left_top(), 180.0),
        (inner.right_top(), 270.0),
    ];
    let shade = |p: Pos2| mix(top, bottom, (p.y - rect.top()) / rect.height().max(1.0));
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), shade(rect.center()));
    for (centre, from) in corners {
        for step in 0..=STEPS {
            let angle = (from + 90.0 * step as f32 / STEPS as f32).to_radians();
            let p = centre + radius * Vec2::new(angle.cos(), angle.sin());
            mesh.colored_vertex(p, shade(p));
        }
    }
    let rim = mesh.vertices.len() as u32 - 1;
    for i in 0..rim {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % rim);
    }
    Shape::mesh(mesh)
}

/// The thin line of light a raised edge catches.
fn top_light(rect: Rect, radius: f32, color: Color32) -> Shape {
    let y = rect.top() + RIM + 0.5;
    Shape::line_segment(
        [egui::pos2(rect.left() + radius, y), egui::pos2(rect.right() - radius, y)],
        Stroke::new(1.0, color),
    )
}

/// An opaque raised pane: barely shaded, lit along its top edge, on a soft
/// shadow. `tint` colours it lightly, and its rim.
pub fn glass(
    theme: Theme,
    rect: Rect,
    radius: f32,
    tint: Option<Color32>,
    hovered: bool,
) -> Vec<Shape> {
    let (mut top, mut bottom, light, rim, shadow) = match theme {
        Theme::Dark | Theme::Black => (
            Color32::from_rgb(0x2A, 0x22, 0x48),
            Color32::from_rgb(0x11, 0x0E, 0x22),
            Color32::from_white_alpha(30),
            Color32::TRANSPARENT,
            Color32::from_black_alpha(110),
        ),
        Theme::Light => (
            Color32::from_rgb(0xFB, 0xFC, 0xFF),
            Color32::from_rgb(0xF1, 0xF5, 0xFF),
            Color32::from_white_alpha(200),
            Color32::from_black_alpha(22),
            Color32::from_black_alpha(24),
        ),
    };
    if theme == Theme::Black {
        top = Color32::from_rgb(0x0B, 0x09, 0x12);
        bottom = Color32::from_rgb(0x05, 0x04, 0x09);
    }
    if hovered {
        top = mix(top, Color32::WHITE, 0.05);
        bottom = mix(bottom, Color32::WHITE, 0.05);
    }
    // A tinted pane says something with its rim: one colour, not the shading.
    let mut border = rim;
    if let Some(tint) = tint {
        top = mix(top, tint, 0.10);
        bottom = mix(bottom, tint, 0.16);
        border = mix(bottom, tint, 0.75);
    }
    let radius_px = CornerRadius::same(radius as u8);
    let shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: shadow };
    let mut shapes = vec![
        shadow.as_shape(rect, radius_px).into(),
        gradient(rect, radius, top, bottom),
    ];
    shapes.extend(satin(theme, rect, radius));
    shapes.push(top_light(rect, radius, light));
    shapes.push(if tint.is_some() {
        egui::epaint::RectShape::stroke(
            rect,
            radius_px,
            Stroke::new(RIM, border),
            StrokeKind::Inside,
        )
        .into()
    } else {
        gradient_rim(theme, rect, radius, RIM, 0.8)
    });
    shapes
}

/// A pane filled with one colour, dark at both sides and bright in the middle,
/// with the tiles' sheen over it.
pub fn banded(rect: Rect, radius: f32, color: Color32) -> Vec<Shape> {
    const COLUMNS: usize = 48;
    let radius = radius.min(rect.height() / 2.0).min(rect.width() / 2.0);
    let edge = mix(color, Color32::BLACK, 0.45);
    let middle = mix(color, Color32::WHITE, 0.04);
    let mut mesh = Mesh::default();
    for i in 0..=COLUMNS {
        // Closer together near the sides, where the corners curve.
        let t = i as f32 / COLUMNS as f32;
        let t = t * t * (3.0 - 2.0 * t);
        let x = rect.left() + rect.width() * t;
        let from_side = (x - rect.left()).min(rect.right() - x).clamp(0.0, radius);
        let inset = radius - (radius * radius - (radius - from_side).powi(2)).max(0.0).sqrt();
        let across = (2.0 * t - 1.0).abs();
        let shade = mix(middle, edge, across * across * (3.0 - 2.0 * across));
        mesh.colored_vertex(egui::pos2(x, rect.top() + inset), mix(shade, Color32::WHITE, 0.05));
        mesh.colored_vertex(egui::pos2(x, rect.bottom() - inset), mix(shade, Color32::BLACK, 0.10));
    }
    for i in 0..COLUMNS as u32 {
        let v = i * 2;
        mesh.add_triangle(v, v + 1, v + 2);
        mesh.add_triangle(v + 1, v + 3, v + 2);
    }
    let radius_px = CornerRadius::same(radius as u8);
    let shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: color.gamma_multiply(0.22) };
    let mut shapes = vec![shadow.as_shape(rect, radius_px).into(), Shape::mesh(mesh)];
    // The tiles' sheen, in white: their two colours would muddy this one.
    let within = rect.shrink(1.0);
    let sheen = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 10);
    let spot = within.lerp_inside(Vec2::new(0.5, 0.0));
    shapes.push(glow(within, (radius - 1.0).max(0.0), spot, rect.width() * 0.45, sheen));
    shapes.push(top_light(rect, radius, Color32::from_white_alpha(44)));
    shapes.push(
        egui::epaint::RectShape::stroke(
            rect,
            radius_px,
            Stroke::new(RIM, mix(color, Color32::WHITE, 0.10)),
            StrokeKind::Inside,
        )
        .into(),
    );
    shapes
}

/// Lays `add` out on a glass pane as wide as the space it is given.
pub fn pane<R>(
    ui: &mut egui::Ui,
    theme: Theme,
    margin: egui::Margin,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let behind = ui.painter().add(Shape::Noop);
    let shown = egui::Frame::new().inner_margin(margin).show(ui, add);
    let shapes = glass(theme, shown.response.rect, 14.0, None, false);
    ui.painter().set(behind, Shape::Vec(shapes));
    shown.inner
}

/// Fine grain, tiled over the window.
fn grain(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::unique("grain");
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    const SIDE: usize = 128;
    // A fixed pseudo-random sequence: the same grain at every launch.
    let mut seed = 0x2545_F491_u32;
    let pixels = (0..SIDE * SIDE)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let level = (seed % 6) as u8;
            if seed & 0x100 == 0 {
                Color32::from_white_alpha(level)
            } else {
                Color32::from_black_alpha(level)
            }
        })
        .collect();
    let picture = egui::ColorImage::new([SIDE, SIDE], pixels);
    let options = egui::TextureOptions {
        wrap_mode: egui::TextureWrapMode::Repeat,
        ..egui::TextureOptions::NEAREST
    };
    let texture = ctx.load_texture("grain", picture, options);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// Two soft reflections across a pane, one cool from the top left, one warm
/// from the bottom right: texture without grain, and no plastic shine.
fn satin(theme: Theme, rect: Rect, radius: f32) -> [Shape; 2] {
    let (cool, warm) = match theme {
        Theme::Dark => (
            Color32::from_rgba_unmultiplied(0x6F, 0xC8, 0xF0, 20),
            Color32::from_rgba_unmultiplied(0xC0, 0x3F, 0xA6, 24),
        ),
        Theme::Black => (
            Color32::from_rgba_unmultiplied(0x6F, 0xC8, 0xF0, 9),
            Color32::from_rgba_unmultiplied(0xC0, 0x3F, 0xA6, 11),
        ),
        Theme::Light => (
            Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 150),
            Color32::from_rgba_unmultiplied(0x8E, 0x1C, 0x76, 9),
        ),
    };
    let within = rect.shrink(1.0);
    let radius = (radius - 1.0).max(0.0);
    let reach = (rect.width() * 0.55).max(rect.height());
    let spot = |x: f32, y: f32| within.lerp_inside(Vec2::new(x, y));
    [
        glow(within, radius, spot(0.18, 0.12), reach, cool),
        glow(within, radius, spot(0.85, 0.9), reach, warm),
    ]
}

/// The point of the rounded `rect` nearest to `p`.
fn inside(rect: Rect, radius: f32, p: Pos2) -> Pos2 {
    // Never `clamp`: it panics on a viewport narrower than two corners, as the
    // window is while minimized or the overlay's can be.
    let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let anchor = egui::pos2(
        p.x.max(rect.left() + radius).min(rect.right() - radius),
        p.y.max(rect.top() + radius).min(rect.bottom() - radius),
    );
    let out = p - anchor;
    if out.length() > radius {
        anchor + out.normalized() * radius
    } else {
        p
    }
}

/// A soft round glow fading to nothing at `radius`, cut to the window.
fn glow(window: Rect, corner: f32, centre: Pos2, radius: f32, color: Color32) -> Shape {
    const SIDES: u32 = 96;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(centre, color);
    for i in 0..SIDES {
        let angle = std::f32::consts::TAU * i as f32 / SIDES as f32;
        let far = centre + radius * Vec2::new(angle.cos(), angle.sin());
        let p = inside(window, corner, far);
        // What is left of the light where the window stops it.
        let left = (1.0 - (p - centre).length() / radius).clamp(0.0, 1.0);
        mesh.colored_vertex(p, color.gamma_multiply(left));
    }
    for i in 0..SIDES {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % SIDES);
    }
    Shape::mesh(mesh)
}

/// The window's background: shading, two glows and the grain.
pub fn background(ctx: &egui::Context, theme: Theme) {
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::background());
    let (top, bottom, magenta, cyan) = match theme {
        Theme::Dark => (
            Color32::from_rgb(0x0F, 0x0B, 0x20),
            Color32::from_rgb(0x04, 0x04, 0x0B),
            Color32::from_rgba_unmultiplied(0x9C, 0x16, 0x86, 78),
            Color32::from_rgba_unmultiplied(0x14, 0x6E, 0xA8, 30),
        ),
        Theme::Black => (
            Color32::BLACK,
            Color32::BLACK,
            Color32::from_rgba_unmultiplied(0x9C, 0x16, 0x86, 22),
            Color32::from_rgba_unmultiplied(0x14, 0x6E, 0xA8, 12),
        ),
        Theme::Light => (
            Color32::from_rgb(0xEE, 0xF2, 0xFD),
            Color32::from_rgb(0xD7, 0xDF, 0xF5),
            Color32::from_rgba_unmultiplied(0xA8, 0x50, 0xBE, 24),
            Color32::from_rgba_unmultiplied(0x30, 0x9C, 0xC8, 30),
        ),
    };
    painter.add(gradient(rect, WINDOW_RADIUS, top, bottom));
    painter.add(glow(rect, WINDOW_RADIUS, rect.right_top() + Vec2::new(-110.0, 20.0), 340.0, magenta));
    painter.add(glow(rect, WINDOW_RADIUS, rect.left_bottom() + Vec2::new(60.0, -30.0), 420.0, cyan));
    if theme != Theme::Light {
        stars(&painter, rect);
    }
    // No grain on the black theme: it would lift the black.
    if theme != Theme::Black {
        let grain = grain(ctx);
        let tiles = Rect::from_min_max(Pos2::ZERO, Pos2::ZERO + rect.size() / 128.0);
        painter.add(
            egui::epaint::RectShape::filled(rect, WINDOW_RADIUS, Color32::WHITE)
                .with_texture(grain.id(), tiles),
        );
    }
}

/// A night sky's few stars, at the same places on every frame.
fn stars(painter: &egui::Painter, rect: Rect) {
    // A small scrambler: the sky needs no randomness, only no visible pattern.
    let scatter = |n: u32| (n.wrapping_mul(0x9E37_79B1) >> 8) as f32 / (1 << 24) as f32;
    for i in 0..45u32 {
        let at = rect.min + Vec2::new(scatter(i * 3 + 1), scatter(i * 7 + 2)) * rect.size();
        let size = if i % 11 == 0 { 1.4 } else { 0.7 };
        let light = 20 + (scatter(i * 13 + 5) * 50.0) as u8;
        if inside(rect.shrink(2.0), WINDOW_RADIUS, at) == at {
            let star = Color32::from_rgba_unmultiplied(0xBF, 0xEB, 0xFF, light);
            painter.circle_filled(at, size, star);
        }
    }
}

/// The deep magenta set against it: section names, rules and the rim.
pub fn magenta(theme: Theme) -> Color32 {
    match theme {
        Theme::Dark | Theme::Black => Color32::from_rgb(0xC0, 0x3F, 0xA6),
        Theme::Light => Color32::from_rgb(0x8E, 0x1C, 0x76),
    }
}

/// The cyan of the Krosmoz touches: titles, rules and the window's rim.
pub fn accent(theme: Theme) -> Color32 {
    match theme {
        Theme::Dark | Theme::Black => Color32::from_rgb(0x8F, 0xCB, 0xDE),
        Theme::Light => Color32::from_rgb(0x0A, 0x6F, 0x96),
    }
}

/// A small diamond.
fn diamond(painter: &egui::Painter, centre: Pos2, half: f32, color: Color32) {
    painter.add(Shape::convex_polygon(
        vec![
            centre + Vec2::new(0.0, -half),
            centre + Vec2::new(half, 0.0),
            centre + Vec2::new(0.0, half),
            centre + Vec2::new(-half, 0.0),
        ],
        color,
        Stroke::NONE,
    ));
}

/// A section's name in magenta, between a diamond and a rule that fades out.
pub fn section(ui: &mut egui::Ui, theme: Theme, title: &str) {
    section_marked(ui, theme, title, 0.0);
}

/// `section`, with a `mark` points wide square kept free at the start of the
/// rule, without taking more room. Returns that square, for the caller.
pub fn section_marked(ui: &mut egui::Ui, theme: Theme, title: &str, mark: f32) -> Rect {
    const RULE: f32 = 90.0;
    let color = magenta(theme);
    let galley = ui.painter().layout_job(egui::text::LayoutJob::single_section(
        title.to_uppercase(),
        egui::TextFormat {
            font_id: egui::FontId::proportional(12.5),
            extra_letter_spacing: 1.6,
            color,
            ..Default::default()
        },
    ));
    let size = Vec2::new(galley.size().x + 16.0 + 10.0 + RULE, galley.size().y.max(18.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let y = rect.center().y;
    diamond(ui.painter(), egui::pos2(rect.left() + 5.0, y), 4.5, color);
    let text = egui::pos2(rect.left() + 16.0, y - galley.size().y / 2.0);
    let end = text.x + galley.size().x + 10.0;
    ui.painter().galley(text, galley, color);
    let slot = Rect::from_min_size(egui::pos2(end - 2.0, y - mark / 2.0), Vec2::splat(mark));
    let from = if mark > 0.0 { slot.right() + 6.0 } else { end };
    let mut rule = Mesh::default();
    for (x, shade) in [(from, color.gamma_multiply(0.7)), (end + RULE, Color32::TRANSPARENT)] {
        rule.colored_vertex(egui::pos2(x, y - 0.6), shade);
        rule.colored_vertex(egui::pos2(x, y + 0.6), shade);
    }
    rule.add_triangle(0, 1, 2);
    rule.add_triangle(1, 3, 2);
    ui.painter().add(Shape::mesh(rule));
    slot
}

/// A mode's light, not to be clicked: a disc with its picture, green while the
/// mode is on and red while it is off.
pub fn paint_mode_light(ui: &egui::Ui, rect: Rect, picture: &str, on: bool) {
    let color = state_color(on);
    ui.painter().circle(
        rect.center(),
        rect.width() / 2.0,
        color.gamma_multiply(if on { 0.35 } else { 0.18 }),
        Stroke::new(1.8, color),
    );
    paint_glyph(ui, picture, rect.shrink(3.0), if on { 1.0 } else { 0.7 });
}

/// A hair of light in the rims' two colours, fading out at both ends.
pub fn separator(painter: &egui::Painter, theme: Theme, across: egui::Rangef, y: f32) {
    let (cyan, magenta) = rim_ends(theme);
    let left = across.min + 10.0;
    let right = across.max - 10.0;
    let third = (right - left) / 6.0;
    let stops = [
        (left, Color32::TRANSPARENT),
        (left + third, cyan),
        (right - third, magenta),
        (right, Color32::TRANSPARENT),
    ];
    let mut line = Mesh::default();
    for (x, shade) in stops {
        line.colored_vertex(egui::pos2(x, y - 0.6), shade);
        line.colored_vertex(egui::pos2(x, y + 0.6), shade);
    }
    for i in [0, 2, 4] {
        line.add_triangle(i, i + 1, i + 2);
        line.add_triangle(i + 1, i + 3, i + 2);
    }
    painter.add(Shape::mesh(line));
}

/// The window's rim and its corners.
pub fn frame(ctx: &egui::Context, theme: Theme) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("window_rim"),
    ));
    let rect = ctx.content_rect();
    painter.add(gradient_rim(theme, rect, WINDOW_RADIUS, 3.8, 0.9));
    for (corner, dx, dy) in [
        (rect.left_top(), 1.0_f32, 1.0_f32),
        (rect.right_top(), -1.0, 1.0),
        (rect.left_bottom(), 1.0, -1.0),
        (rect.right_bottom(), -1.0, -1.0),
    ] {
        let centre = corner + Vec2::new(11.0 * dx, 11.0 * dy);
        diamond(&painter, centre, 3.0, rim_at(theme, rect, centre));
    }
}

/// Two columns of ordinary layout: egui's own `columns` justify their text.
pub fn two_columns(
    ui: &mut egui::Ui,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    ui.spacing_mut().item_spacing.x = 28.0;
    ui.columns(2, |columns| {
        let plain = egui::Layout::top_down(egui::Align::Min);
        let mut left = Some(left);
        let mut right = Some(right);
        for (index, column) in columns.iter_mut().enumerate() {
            column.spacing_mut().item_spacing.x = 8.0;
            column.with_layout(plain, |ui| match index {
                0 => left.take().into_iter().for_each(|add| add(ui)),
                _ => right.take().into_iter().for_each(|add| add(ui)),
            });
        }
    });
}

/// Paints the picture `name` into `rect`, faded by `opacity`. It is a vector
/// drawing, rasterised at the exact size it shows on this screen.
pub fn paint_glyph(ui: &egui::Ui, name: &str, rect: egui::Rect, opacity: f32) {
    let Some((_, uri, bytes)) = crate::assets::GLYPHS.iter().find(|(n, ..)| *n == name) else {
        return;
    };
    // Darker on the light theme, where the pale end would fade out.
    let tint = if ui.visuals().dark_mode { Color32::WHITE } else { Color32::from_gray(170) };
    egui::Image::from_bytes(*uri, *bytes)
        .tint(tint.gamma_multiply(opacity))
        // Between two pixels, the edges would smear.
        .paint_at(ui, rect.round_to_pixels(ui.pixels_per_point()));
}

/// A picture `side` points wide, laid out like a widget.
pub fn glyph(ui: &mut egui::Ui, name: &'static str, side: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    paint_glyph(ui, name, rect, 1.0);
}

const PROGRESS_HEIGHT: f32 = 10.0;

/// A download's bar, as wide as what is left: a groove rimmed like the
/// keys, filled from cyan to magenta like the rims.
pub fn progress_bar(ui: &mut egui::Ui, theme: Theme, percent: u8) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), PROGRESS_HEIGHT),
        Sense::hover(),
    );
    let painter = ui.painter();
    let radius = PROGRESS_HEIGHT / 2.0;
    painter.rect(
        rect,
        radius,
        crate::theme::hover_bg(theme),
        Stroke::new(1.0, accent(theme).gamma_multiply(0.6)),
        StrokeKind::Inside,
    );
    if percent == 0 {
        return;
    }
    let inner = rect.shrink(2.0);
    let round = inner.height() / 2.0;
    let width = (inner.width() * f32::from(percent.min(100)) / 100.0).max(inner.height());
    let (cyan, magenta) = rim_ends(theme);
    // The colour of a place in the groove: the fill uncovers it.
    let at = |x: f32| mix(cyan, magenta, ((x - inner.left()) / inner.width()).clamp(0.0, 1.0));
    let (left, right) = (inner.left() + round, inner.left() + width - round);
    let y = inner.center().y;
    painter.circle_filled(egui::pos2(left, y), round, at(left));
    painter.circle_filled(egui::pos2(right, y), round, at(right));
    let mut mesh = egui::Mesh::default();
    for x in [left, right] {
        mesh.colored_vertex(egui::pos2(x, inner.top()), at(x));
        mesh.colored_vertex(egui::pos2(x, inner.bottom()), at(x));
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(mesh);
}

pub const SWITCH: Vec2 = Vec2::new(36.0, 20.0);

/// An on/off switch, green or red. Returns true when clicked.
pub fn switch(ui: &mut egui::Ui, on: &mut bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(SWITCH, Sense::click());
    if response.clicked() {
        *on = !*on;
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let opacity = if ui.is_enabled() { 1.0 } else { 0.45 };
    let fill = if *on { ON_FILL } else { OFF_FILL };
    ui.painter().add(gradient(
        rect,
        10.0,
        mix(fill, Color32::BLACK, 0.10).gamma_multiply(opacity),
        fill.gamma_multiply(opacity),
    ));
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(RIM, state_color(*on).gamma_multiply(opacity)),
        StrokeKind::Inside,
    );
    let x = if *on { rect.right() - 10.0 } else { rect.left() + 10.0 };
    let knob = egui::pos2(x, rect.center().y);
    ui.painter()
        .circle_filled(knob + Vec2::new(0.0, 1.5), 7.5, Color32::from_black_alpha(70));
    ui.painter()
        .circle_filled(knob, 7.5, Color32::from_gray(244).gamma_multiply(opacity));
    response.clicked()
}

/// Size of a notification's button, on an account row and above the rows.
pub const NOTICE: Vec2 = Vec2::new(35.0, 35.0);

/// A notification's picture in a key of textured glass, rimmed green when on
/// and red when off. `dimmed` when it can't change.
pub fn paint_notice(
    ui: &egui::Ui,
    theme: Theme,
    name: &'static str,
    rect: Rect,
    on: bool,
    dimmed: bool,
    hovered: bool,
) {
    let color = state_color(on);
    let strength = if dimmed { 0.35 } else { 1.0 };
    let key = rect.shrink(1.0);
    let radius = CornerRadius::same(9);
    let painter = ui.painter();
    // See-through: only a breath of tint, so the row stays one surface.
    let veil = match theme {
        Theme::Dark | Theme::Black => Color32::from_white_alpha(if hovered { 14 } else { 0 }),
        Theme::Light => Color32::from_white_alpha(if hovered { 170 } else { 60 }),
    };
    painter.rect_filled(key, radius, veil);
    painter.rect_filled(key, radius, color.gamma_multiply(0.025 * strength));
    let grain = grain(ui.ctx());
    let uv = Rect::from_min_size(Pos2::ZERO, key.size() / 128.0);
    painter.add(egui::epaint::RectShape::filled(key, radius, Color32::WHITE).with_texture(grain.id(), uv));
    painter.rect_stroke(
        key,
        radius,
        Stroke::new(RIM, color.gamma_multiply(if hovered { 0.9 } else { 0.55 } * strength)),
        StrokeKind::Inside,
    );
    let opacity = match (dimmed, on) {
        (true, _) => 0.25,
        (false, true) => 1.0,
        (false, false) => 0.45,
    };
    let picture = Rect::from_center_size(rect.center(), Vec2::splat(if hovered { 28.0 } else { 26.0 }));
    paint_glyph(ui, name, picture, opacity);
}

/// An arrow pointing `towards` (a unit vector), drawn thick and round like
/// the lettering: the font has none.
pub fn paint_arrow(painter: &egui::Painter, centre: Pos2, towards: Vec2, color: Color32) {
    const WIDTH: f32 = 3.2;
    let side = Vec2::new(-towards.y, towards.x);
    let (tail, tip) = (centre - towards * 6.0, centre + towards * 6.0);
    let wing = |turn: f32| tip - towards * 4.8 + side * turn * 4.8;
    let stroke = Stroke::new(WIDTH, color);
    painter.line_segment([tail, tip], stroke);
    painter.add(Shape::line(vec![wing(1.0), tip, wing(-1.0)], stroke));
    for end in [tail, tip, wing(1.0), wing(-1.0)] {
        painter.circle_filled(end, WIDTH / 2.0, color);
    }
}

/// `paint_arrow` with a place of its own in the layout.
pub fn arrow(ui: &mut egui::Ui, towards: Vec2, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
    paint_arrow(ui.painter(), rect.center(), towards, color);
}

/// How far the capsule of `everyone_frame` rises around its title.
pub const NOTCH: f32 = 12.0;

/// What holds the switches for every character: a magenta capsule with a
/// diamond at each end, unlike the glass of the rows below. Its top rises
/// around a title `title` wide, centred on `middle`.
pub fn everyone_frame(theme: Theme, rect: Rect, middle: f32, title: f32) -> Shape {
    const SLOPE: f32 = 16.0;
    const STEPS: u8 = 10;
    let fill = magenta(theme).gamma_multiply(0.035);
    let line = rect.shrink(RIM / 2.0);
    let r = line.height() / 2.0;
    let (top, lifted) = (line.top(), line.top() - NOTCH);
    let flat = title / 2.0 + 5.0;
    let (from, to) = (middle - flat - SLOPE, middle + flat + SLOPE);
    // A smooth step from the capsule's edge up to the title's.
    let rise = |start: f32, step: u8, up: bool| {
        let t = f32::from(step) / f32::from(STEPS);
        let eased = t * t * (3.0 - 2.0 * t);
        let height = if up { eased } else { 1.0 - eased };
        egui::pos2(start + SLOPE * t, top - NOTCH * height)
    };
    let half_turn = |centre: Pos2, start: f32| {
        (0..=STEPS * 2).map(move |step| {
            let angle = start + std::f32::consts::PI * f32::from(step) / f32::from(STEPS * 2);
            centre + r * Vec2::new(angle.cos(), angle.sin())
        })
    };
    let mut outline: Vec<Pos2> = (0..=STEPS).map(|s| rise(from, s, true)).collect();
    outline.extend((0..=STEPS).map(|s| rise(middle + flat, s, false)));
    outline.extend(half_turn(egui::pos2(line.right() - r, line.center().y), -std::f32::consts::FRAC_PI_2));
    outline.extend(half_turn(egui::pos2(line.left() + r, line.center().y), std::f32::consts::FRAC_PI_2));
    let stroke = PathStroke::new_uv(RIM, move |_, p| rim_at(theme, line, p).gamma_multiply(0.75));
    let mut shapes = vec![
        Shape::rect_filled(rect, CornerRadius::same((rect.height() / 2.0) as u8), fill),
        Shape::convex_polygon(
            vec![
                egui::pos2(from, top),
                egui::pos2(middle - flat, lifted),
                egui::pos2(middle + flat, lifted),
                egui::pos2(to, top),
            ],
            fill,
            Stroke::NONE,
        ),
        Shape::Path(egui::epaint::PathShape::closed_line(outline, stroke)),
    ];
    for x in [rect.left(), rect.right()] {
        let centre = egui::pos2(x, rect.center().y);
        shapes.push(Shape::convex_polygon(
            vec![
                centre + Vec2::new(0.0, -3.5),
                centre + Vec2::new(3.5, 0.0),
                centre + Vec2::new(0.0, 3.5),
                centre + Vec2::new(-3.5, 0.0),
            ],
            rim_at(theme, rect, centre),
            Stroke::NONE,
        ));
    }
    Shape::Vec(shapes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimized window and the overlay's are narrower than two of the
    /// window's corners: rounding them must not panic.
    #[test]
    fn a_tiny_viewport_keeps_points_inside() {
        let tiny = Rect::from_min_size(Pos2::ZERO, Vec2::new(10.8, 4.0));
        for p in [Pos2::ZERO, egui::pos2(500.0, 500.0), tiny.center()] {
            assert!(tiny.expand(0.01).contains(inside(tiny, WINDOW_RADIUS, p)));
        }
    }
}
