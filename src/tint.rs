//! The discreet colour behind each head of the overlay: the player's choice,
//! or one of the head's own that no other character of the bar has.

use std::f32::consts::TAU;

/// Hues are in degrees. How far apart two characters' are.
const APART: f32 = 30.0;
const BINS: usize = 36;

/// The hues of a picture (RGBA), the most present first. Greys have none.
pub fn hues(rgba: &[u8]) -> Vec<f32> {
    let mut weights = [0.0f32; BINS];
    for &[r, g, b, a] in rgba.as_chunks::<4>().0 {
        let (hue, chroma) = hue_of([r, g, b]);
        if a > 128 && chroma > 0.10 {
            weights[(hue / 360.0 * BINS as f32) as usize % BINS] += chroma;
        }
    }
    let total: f32 = weights.iter().sum();
    let mut found = Vec::new();
    while found.len() < 8 {
        // The heaviest arc of three bins, and the hue in its middle.
        let arc = |i: usize| [(i + BINS - 1) % BINS, i, (i + 1) % BINS];
        let weight = |i: usize| arc(i).iter().map(|&b| weights[b]).sum::<f32>();
        let Some(top) = (0..BINS).max_by(|&a, &b| weight(a).total_cmp(&weight(b))) else { break };
        // A few pixels of a colour are not one of the picture's colours.
        if weight(top) <= total * 0.015 {
            break;
        }
        let (mut x, mut y) = (0.0, 0.0);
        for bin in arc(top) {
            let angle = (bin as f32 + 0.5) / BINS as f32 * TAU;
            x += weights[bin] * angle.cos();
            y += weights[bin] * angle.sin();
            weights[bin] = 0.0;
        }
        found.push(y.atan2(x).to_degrees().rem_euclid(360.0));
    }
    found
}

/// Hue, and how far from grey, from 0 to 1.
fn hue_of(rgb: [u8; 3]) -> (f32, f32) {
    let [r, g, b] = rgb.map(|c| f32::from(c) / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let chroma = most - least;
    if chroma <= 0.0 {
        return (0.0, 0.0);
    }
    let sixth = if most == r {
        (g - b) / chroma
    } else if most == g {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    ((sixth * 60.0).rem_euclid(360.0), chroma)
}

/// How different two hues look: the greens, from 70 to 160 degrees, count for
/// half, as the eye tells them apart less.
fn between(a: f32, b: f32) -> f32 {
    let seen = |hue: f32| hue - (hue - 70.0).clamp(0.0, 90.0) / 2.0;
    let d = (seen(a) - seen(b)).abs();
    d.min(315.0 - d)
}

/// One hue for each head. Each first gets its main one, if no other has one
/// close to it; then, in turn, the next of its own that is free. None when it
/// has none left. `taken`: the hues the player chose for others.
pub fn distinct(heads: &[&[f32]], taken: &[f32]) -> Vec<Option<f32>> {
    let mut given: Vec<Option<f32>> = vec![None; heads.len()];
    for main_only in [true, false] {
        for (i, hues) in heads.iter().enumerate() {
            let free = |hue: &f32| {
                given.iter().flatten().chain(taken).all(|&other| between(*hue, other) >= APART)
            };
            let own = if main_only { &hues[..hues.len().min(1)] } else { hues };
            if given[i].is_none() {
                given[i] = own.iter().copied().find(free);
            }
        }
    }
    given
}

/// The colours the player can give to a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chosen(usize);

/// Name in the settings and the translations, and colour.
const CHOICE: [(&str, [u8; 3]); 16] = [
    ("red", [0xE5, 0x39, 0x3F]),
    ("crimson", [0x96, 0x1E, 0x3E]),
    ("orange", [0xF5, 0x86, 0x2E]),
    ("brown", [0x96, 0x62, 0x3C]),
    ("yellow", [0xF2, 0xC9, 0x3A]),
    ("lime", [0x9F, 0xD3, 0x3C]),
    ("green", [0x2F, 0xB3, 0x5D]),
    ("turquoise", [0x25, 0xBF, 0xB0]),
    ("sky", [0x6C, 0xC6, 0xF5]),
    ("blue", [0x3A, 0x86, 0xF0]),
    ("navy", [0x27, 0x3C, 0xA0]),
    ("purple", [0x8E, 0x5B, 0xEA]),
    ("pink", [0xEC, 0x5F, 0xAE]),
    ("white", [0xE8, 0xEA, 0xF2]),
    ("grey", [0x8C, 0x90, 0x9C]),
    ("black", [0x05, 0x05, 0x08]),
];

impl Chosen {
    pub fn all() -> impl Iterator<Item = Self> {
        (0..CHOICE.len()).map(Self)
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::all().find(|c| c.name() == name)
    }

    pub fn name(self) -> &'static str {
        CHOICE[self.0].0
    }

    pub fn rgb(self) -> [u8; 3] {
        CHOICE[self.0].1
    }

    /// None for a grey.
    pub fn hue(self) -> Option<f32> {
        let (hue, chroma) = hue_of(self.rgb());
        (chroma > 0.1).then_some(hue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(colors: &[([u8; 3], usize)]) -> Vec<u8> {
        colors.iter().flat_map(|&([r, g, b], n)| [r, g, b, 255].repeat(n)).collect()
    }

    #[test]
    fn the_most_present_colour_comes_first_and_greys_are_left_out() {
        let found = hues(&picture(&[([200, 200, 200], 500), ([220, 30, 30], 60), ([30, 60, 220], 90)]));
        assert_eq!(found.len(), 2);
        assert!(between(found[0], 230.0) < 10.0 && between(found[1], 0.0) < 10.0, "{found:?}");
        assert!(hues(&picture(&[([90, 90, 90], 50)])).is_empty());
    }

    #[test]
    fn a_colour_too_close_gives_way_to_the_next_one() {
        let given = distinct(&[&[30.0, 200.0], &[40.0, 120.0], &[]], &[]);
        assert_eq!(given, [Some(30.0), Some(120.0), None]);
        // Whoever comes first, a main colour is not taken by another's second.
        let given = distinct(&[&[30.0], &[30.0, 120.0], &[120.0]], &[]);
        assert_eq!(given, [Some(30.0), None, Some(120.0)]);
        // What the player chose counts too.
        assert_eq!(distinct(&[&[30.0, 200.0]], &[25.0]), [Some(200.0)]);
    }

    #[test]
    fn a_chosen_colour_is_found_again_and_translated() {
        for chosen in Chosen::all() {
            assert_eq!(Chosen::named(chosen.name()), Some(chosen));
            for lang in ["fr", "en", "es"] {
                let key = format!("colors.{}", chosen.name());
                assert_ne!(rust_i18n::t!(&key, locale = lang), key, "{lang}");
            }
        }
        assert_eq!(Chosen::named("plaid"), None);
    }

    #[test]
    fn every_class_has_colours_of_its_own() {
        for (name, png) in crate::assets::CLASS_PNGS {
            let found = hues(image::load_from_memory(png).unwrap().to_rgba8().as_raw());
            assert!(!found.is_empty(), "{name}");
        }
    }
}
