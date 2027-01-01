//! What confirms that KrosmOrganizer was turned on or off: the title bar's logo
//! and name on one of the interface's panes, and the button that was clicked.
//! The platform backend owns its window and hands over the words.

use resvg::{tiny_skia, usvg};

use crate::assets;
use crate::banner::{FINER, Mask, fill, finished, smaller};
use crate::turn::Picture;

/// In points. Room is left around the pane for its shadow.
const HEIGHT: f32 = 66.0;
const SHADOW: f32 = 8.0;
const PAD: f32 = 14.0;
const LOGO: f32 = 32.0;
/// Height of the capitals of the name.
const NAME: f32 = 16.0;
const GAP: f32 = 10.0;
const LETTERS: f32 = 15.0;
const BUTTON_HEIGHT: f32 = 30.0;
/// Between the button's sides and its words.
const BUTTON_PAD: f32 = 16.0;

/// `words` draws a text in letters this many pixels high, top to bottom.
pub fn picture(
    on: bool,
    label: &str,
    scale: f32,
    words: impl Fn(&str, i32) -> Option<Mask>,
) -> Option<Picture> {
    let px = |points: f32| (points * scale).round();
    let name = name(NAME * scale)?;
    let label = smaller(&trimmed(words(label, (LETTERS * scale) as i32 * FINER as i32)?)?);

    let button = label.width as f32 + 2.0 * px(BUTTON_PAD);
    let pane = px(PAD) + px(LOGO) + px(GAP) + name.width() as f32 + px(GAP + 4.0) + button + px(PAD);
    let (width, height) = (pane + 2.0 * px(SHADOW), px(HEIGHT));
    let middle = (height / 2.0).round();

    let mut sheet = tiny_skia::Pixmap::new(width as u32, height as u32)?;
    let button_left = width - px(SHADOW) - px(PAD) - button;
    let svg = frame(on, scale, (width, height), (button_left, button));
    let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default()).ok()?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut sheet.as_mut());

    let paint = tiny_skia::PixmapPaint::default();
    let mut stamp = |picture: &tiny_skia::Pixmap, left: f32| {
        let top = middle as i32 - picture.height() as i32 / 2;
        let still = tiny_skia::Transform::identity();
        sheet.draw_pixmap(left as i32, top, picture.as_ref(), &paint, still, None);
    };
    let left = px(SHADOW) + px(PAD);
    stamp(&logo(px(LOGO) as u32)?, left);
    stamp(&name, left + px(LOGO) + px(GAP));

    let x = (button_left + (button - label.width as f32) / 2.0).round() as i32;
    let y = middle as i32 - (label.height as i32 + 1) / 2;
    fill(&mut sheet, &label, x, y + px(1.0) as i32, 0, 0.55);
    fill(&mut sheet, &label, x, y, 0xFFFFFF, 1.0);
    Some(finished(sheet))
}

/// The pane and the button: the shades of `ui::widgets::glass`, its rim and
/// `banded`, for the dark theme. It goes over the desktop, whatever the theme.
fn frame(on: bool, scale: f32, (width, height): (f32, f32), (left, across): (f32, f32)) -> String {
    let (edge, middle, rim) =
        if on { ("26411a", "4d7c38", "598445") } else { ("54221d", "9d453c", "a35048") };
    let pane = (width / scale - 2.0 * SHADOW, height / scale - 2.0 * SHADOW);
    let (left, across) = (left / scale, across / scale);
    let top = (HEIGHT - BUTTON_HEIGHT) / 2.0;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {vw} {vh}"><defs>
<linearGradient id="f" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2a2248"/><stop offset="1" stop-color="#110e22"/></linearGradient>
<linearGradient id="r" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#3e7f9e"/><stop offset="1" stop-color="#843c84"/></linearGradient>
<linearGradient id="b" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#{edge}"/><stop offset=".5" stop-color="#{middle}"/><stop offset="1" stop-color="#{edge}"/></linearGradient>
<filter id="s" x="-10%" y="-40%" width="120%" height="180%"><feGaussianBlur stdDeviation="3"/></filter></defs>
<rect x="{SHADOW}" y="{shade}" width="{pw}" height="{ph}" rx="14" fill="#000" fill-opacity=".45" filter="url(#s)"/>
<rect x="{SHADOW}" y="{SHADOW}" width="{pw}" height="{ph}" rx="14" fill="url(#f)"/>
<rect x="{rx}" y="{rx}" width="{rw}" height="{rh}" rx="13" fill="none" stroke="url(#r)" stroke-width="2"/>
<rect x="{left}" y="{top}" width="{across}" height="{BUTTON_HEIGHT}" rx="10" fill="url(#b)"/>
<rect x="{bx}" y="{by}" width="{bw}" height="{bh}" rx="9" fill="none" stroke="#{rim}" stroke-width="2"/></svg>"##,
        vw = width / scale,
        vh = height / scale,
        shade = SHADOW + 2.0,
        pw = pane.0,
        ph = pane.1,
        rx = SHADOW + 1.0,
        rw = pane.0 - 2.0,
        rh = pane.1 - 2.0,
        bx = left + 1.0,
        by = top + 1.0,
        bw = across - 2.0,
        bh = BUTTON_HEIGHT - 2.0,
    )
}

fn logo(side: u32) -> Option<tiny_skia::Pixmap> {
    let logo = image::load_from_memory(assets::ICON_PNG).ok()?;
    let logo = logo.resize_exact(side, side, image::imageops::FilterType::Lanczos3).to_rgba8();
    let mut drawn = tiny_skia::Pixmap::new(side, side)?;
    for (to, from) in drawn.pixels_mut().iter_mut().zip(logo.pixels()) {
        let [r, g, b, a] = from.0;
        *to = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    Some(drawn)
}

/// The title bar's "KrosmOrganizer", cut to its capitals: the leg of the "g"
/// hangs below them as much above as below, for the middle to be theirs.
fn name(capitals: f32) -> Option<tiny_skia::Pixmap> {
    /// Of the drawing, which the capitals take from its top, and the whole.
    const CAPITALS: f32 = 719.0;
    let tree = usvg::Tree::from_data(assets::WORDMARK_SVG, &usvg::Options::default()).ok()?;
    let (width, height) = (tree.size().width(), tree.size().height());
    let scale = capitals / (height * CAPITALS / 972.0);
    let below = (height * scale - capitals).ceil();
    let mut drawn =
        tiny_skia::Pixmap::new((width * scale).ceil() as u32, (capitals + 2.0 * below) as u32)?;
    let place = tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, 0.0, below);
    resvg::render(&tree, place, &mut drawn.as_mut());
    Some(drawn)
}

/// A mask without the empty rows above and below its letters, nor the empty
/// columns beside them: what is centred is what is seen.
fn trimmed(mask: Mask) -> Option<Mask> {
    let inked = |x: usize, y: usize| mask.alpha[y * mask.width + x] > 40;
    let mut rows = (0..mask.height).filter(|&y| (0..mask.width).any(|x| inked(x, y)));
    let mut columns = (0..mask.width).filter(|&x| (0..mask.height).any(|y| inked(x, y)));
    let (top, left) = (rows.next()?, columns.next()?);
    let (bottom, right) = (rows.next_back().unwrap_or(top), columns.next_back().unwrap_or(left));
    let alpha = (top..=bottom)
        .flat_map(|y| mask.alpha[y * mask.width + left..=y * mask.width + right].iter().copied())
        .collect();
    Some(Mask { width: right - left + 1, height: bottom - top + 1, alpha })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_cut_to_their_ink() {
        let mut alpha = vec![0; 30];
        alpha[7] = 255;
        alpha[14] = 255;
        let cut = trimmed(Mask { width: 6, height: 5, alpha }).unwrap();
        assert_eq!((cut.width, cut.height, cut.alpha), (2, 2, vec![255, 0, 0, 255]));
    }

    #[test]
    fn on_and_off_differ_by_their_button_alone() {
        let block = |_: &str, size: i32| {
            let side = size as usize;
            Some(Mask { width: 3 * side, height: side, alpha: vec![255; 3 * side * side] })
        };
        let [on, off] = [true, false].map(|on| picture(on, "On", 1.0, block).unwrap());
        assert_eq!((on.width, on.height), (off.width, off.height));
        assert_eq!(on.height, 66);
        let left = |p: &Picture| p.bgra.chunks_exact(4 * p.width as usize).flat_map(|r| r[..800].to_vec()).collect::<Vec<_>>();
        assert_eq!(left(&on), left(&off));
        assert_ne!(on.bgra, off.bgra);
    }
}
