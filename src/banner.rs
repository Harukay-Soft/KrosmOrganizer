//! What the banner of the move and quest modes looks like (`crate::movemode`):
//! a sheet of dark glass per line, rimmed in green while its mode is on and in
//! red once it is off, whatever the theme. The platform backend owns its
//! window and hands over the words, drawn in the interface's lettering.

use resvg::{tiny_skia, usvg};

use crate::movemode::Line;
use crate::turn::Picture;

/// Size of one line at its normal size, room for its shadow included.
pub const WIDTH: i32 = 345;
pub const LINE_HEIGHT: i32 = 48;

/// The size a line is drawn for, which everything below is in.
const DRAWN: (i32, i32) = (460, 64);

/// Of the letters, of the mode's picture, and between the two.
const LETTERS: f32 = 22.0;
const ICON: f32 = 30.0;
const GAP: f32 = 11.0;
/// Most the words may take before they are made smaller.
const WORDS: f32 = 360.0;
/// The words are drawn this many times larger, then brought down: smooth at
/// every size.
pub const FINER: usize = 4;

/// A shape as opacities, line after line.
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub alpha: Vec<u8>,
}

/// The green of a mode that is on, the red of one that is off.
const fn accent(on: bool) -> u32 {
    if on { 0x3DDC74 } else { 0xFF5A52 }
}

/// The lines one under the other, `width` by `line_height` pixels each.
/// `marks`: with those of the corner that resizes.
/// `words` draws a text in letters this many pixels high, top to bottom.
pub fn picture(
    lines: &[Line],
    width: u32,
    line_height: u32,
    marks: bool,
    words: impl Fn(&str, i32) -> Option<Mask>,
) -> Option<Picture> {
    let height = line_height * lines.len() as u32;
    let mut sheet = tiny_skia::Pixmap::new(width, height)?;
    let scale = width as f32 / DRAWN.0 as f32;
    for (index, line) in lines.iter().enumerate() {
        let top = index as f32 * line_height as f32;
        let svg = glass(accent(line.on), line.on, marks && index + 1 == lines.len());
        let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default()).ok()?;
        let place = tiny_skia::Transform::from_row(
            scale, 0.0, 0.0, line_height as f32 / DRAWN.1 as f32, 0.0, top,
        );
        resvg::render(&tree, place, &mut sheet.as_mut());

        let icon = shape(line.mode.picture(), (ICON * scale).round().max(1.0) as u32)?;
        let text = words(&line.text, (LETTERS * scale) as i32 * FINER as i32).and_then(|large| {
            let most = WORDS * scale * FINER as f32;
            // Too long a text is drawn again, just small enough.
            if large.width as f32 > most {
                let size = LETTERS * scale * FINER as f32 * most / large.width as f32;
                return words(&line.text, size as i32);
            }
            Some(large)
        });
        let text = text.map(|large| smaller(&large));
        let gap = (GAP * scale).round() as i32;
        let text_width = text.as_ref().map_or(0, |t| t.width as i32 + gap);
        let left = (width as i32 - icon.width as i32 - text_width) / 2;
        let middle = top as i32 + (MIDDLE * line_height as f32 / DRAWN.1 as f32).round() as i32;
        let drop = (1.5 * scale).round().max(1.0) as i32;
        let at = |mask: &Mask| middle - mask.height as i32 / 2;
        fill(&mut sheet, &icon, left, at(&icon), accent(line.on), 1.0);
        if let Some(text) = text {
            let x = left + icon.width as i32 + gap;
            fill(&mut sheet, &text, x, at(&text) + drop, 0, 0.6);
            fill(&mut sheet, &text, x, at(&text), accent(line.on), 1.0);
        }
    }
    Some(finished(sheet))
}

/// Middle of the glass, from the top of its line.
const MIDDLE: f32 = 30.0;

/// An empty line, in the manner of the "your turn" banner. `last`: with the
/// marks of the corner that resizes.
fn glass(accent: u32, on: bool, last: bool) -> String {
    let (width, height) = DRAWN;
    let (top, bottom) = if on { ("1c4a3a", "0c1f1c") } else { ("52203a", "260d1a") };
    // The overlay's own, dark around so that they stand out.
    let marks = if last {
        r##"<g fill="none" stroke-linecap="round"><path d="M432 50L445 37M438.500 50L445 43.500" stroke="#08060f" stroke-opacity=".8" stroke-width="4.2"/><path d="M432 50L445 37M438.500 50L445 43.500" stroke="#f6f7ff" stroke-width="2.1"/></g>"##
    } else {
        ""
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><defs>
<linearGradient id="f" x1="0" y1="4" x2="0" y2="56" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#{top}"/><stop offset="1" stop-color="#{bottom}"/></linearGradient>
<linearGradient id="s" x1="9" y1="0" x2="451" y2="0" gradientUnits="userSpaceOnUse"><stop offset=".15" stop-color="#fff" stop-opacity="0"/><stop offset=".5" stop-color="#fff" stop-opacity=".45"/><stop offset=".85" stop-color="#fff" stop-opacity="0"/></linearGradient>
<filter id="b" x="-5%" y="-30%" width="110%" height="170%"><feGaussianBlur stdDeviation="2"/></filter></defs>
<rect x="9" y="6" width="442" height="52" rx="17" fill="#000" fill-opacity=".35" filter="url(#b)"/>
<rect x="9" y="4" width="442" height="52" rx="17" fill="url(#f)" fill-opacity=".72"/>
<rect x="10.25" y="5.25" width="439.5" height="49.5" rx="15.75" fill="none" stroke="#{accent:06x}" stroke-width="2.5"/>
<rect x="9" y="7" width="442" height="1" fill="url(#s)"/>
<path d="M10.25 24.500l5.5 5.5l-5.5 5.5l-5.5-5.5ZM449.75 24.500l5.5 5.5l-5.5 5.5l-5.5-5.5Z" fill="#{accent:06x}"/>
{marks}</svg>"##
    )
}

/// The pixels of `sheet` as Windows wants them.
pub fn finished(sheet: tiny_skia::Pixmap) -> Picture {
    let (width, height) = (sheet.width(), sheet.height());
    let mut bgra = sheet.take();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Picture { width, height, bgra }
}

/// One of the interface's pictures, as a shape to be filled.
fn shape(name: &str, side: u32) -> Option<Mask> {
    let (_, _, svg) = crate::assets::GLYPHS.iter().find(|(glyph, ..)| *glyph == name)?;
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).ok()?;
    let mut drawn = tiny_skia::Pixmap::new(side, side)?;
    let scale = side as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut drawn.as_mut());
    let alpha = drawn.data().as_chunks::<4>().0.iter().map(|p| p[3]).collect();
    Some(Mask { width: side as usize, height: side as usize, alpha })
}

/// A mask brought down `FINER` times.
pub fn smaller(large: &Mask) -> Mask {
    let (width, height) = (large.width.div_ceil(FINER), large.height.div_ceil(FINER));
    let mut sums = vec![0u32; width * height];
    for (y, row) in large.alpha.chunks_exact(large.width).enumerate() {
        for (x, &alpha) in row.iter().enumerate() {
            sums[y / FINER * width + x / FINER] += u32::from(alpha);
        }
    }
    let alpha = sums.into_iter().map(|sum| (sum / (FINER * FINER) as u32) as u8).collect();
    Mask { width, height, alpha }
}

/// Paints `color` through a mask, its top left corner at `(left, top)`.
pub fn fill(sheet: &mut tiny_skia::Pixmap, mask: &Mask, left: i32, top: i32, color: u32, opacity: f32) {
    let (width, height) = (sheet.width() as i32, sheet.height() as i32);
    let pixels = sheet.data_mut().as_chunks_mut::<4>().0;
    let color = [(color >> 16) as u8, (color >> 8) as u8, color as u8, 255].map(f32::from);
    for (y, row) in (top..).zip(mask.alpha.chunks_exact(mask.width)) {
        for (x, &alpha) in (left..).zip(row) {
            if alpha == 0 || !(0..width).contains(&x) || !(0..height).contains(&y) {
                continue;
            }
            let part = f32::from(alpha) / 255.0 * opacity;
            for (under, over) in pixels[(y * width + x) as usize].iter_mut().zip(color) {
                *under = (f32::from(*under) * (1.0 - part) + over * part).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movemode::Mode;

    fn line(mode: Mode, on: bool) -> Line {
        Line { mode, on, text: "Mode".into() }
    }

    fn block(width: usize) -> impl Fn(&str, i32) -> Option<Mask> {
        move |_, size| {
            let height = size as usize;
            let width = width * height / 88;
            Some(Mask { width, height, alpha: vec![255; width * height] })
        }
    }

    #[test]
    fn each_line_is_round_see_through_and_in_its_colour() {
        let lines = [line(Mode::Move, true), line(Mode::Quest, false)];
        let p = picture(&lines, 460, 64, true, block(400)).unwrap();
        assert_eq!((p.width, p.height), (460, 128));
        let at = |x: usize, y: usize| <[u8; 4]>::try_from(&p.bgra[(y * 460 + x) * 4..][..4]).unwrap();
        for top in [0, 64] {
            assert_eq!(at(0, top), [0; 4]);
            assert!(at(11, top + 6)[3] < 100, "rounded");
            assert!((150..215).contains(&at(40, top + 30)[3]), "see-through");
        }
        // Its rim, blue first.
        assert_eq!(at(230, 5), [0x74, 0xDC, 0x3D, 255]);
        assert_eq!(at(230, 69), [0x52, 0x5A, 0xFF, 255]);
    }

    #[test]
    fn a_long_text_stays_within_the_glass() {
        let p = picture(&[line(Mode::Move, true)], 230, 32, true, block(4000)).unwrap();
        let at = |x: usize| <[u8; 4]>::try_from(&p.bgra[(15 * 230 + x) * 4..][..4]).unwrap();
        // See-through again before the rim, on both sides.
        assert!(at(12)[3] < 230 && at(216)[3] < 230, "{:?} {:?}", at(12), at(216));
    }
}
