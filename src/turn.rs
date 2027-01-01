//! The "your turn" banner shown over a Dofus Rétro client when a fight waits
//! for it: what it shows, where and for how long. The platform backend owns
//! its window, which only exists while the banner is on screen.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Drawn by `resources/turn/draw.py`, like the chime.
const FR_SVG: &[u8] = include_bytes!("../resources/turn/fr.svg");
const EN_SVG: &[u8] = include_bytes!("../resources/turn/en.svg");
const ES_SVG: &[u8] = include_bytes!("../resources/turn/es.svg");
const CHIME_WAV: &[u8] = include_bytes!("../resources/turn/chime.wav");

/// The player's own sound, a copy kept beside the settings. It never leaves
/// the computer.
pub const OWN_FILE: &str = "turn.wav";
/// A few seconds at most: it may come often.
const OWN_MAX: usize = 2_000_000;
static OWN: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_own_sound(file: Option<PathBuf>) {
    *OWN.lock().unwrap_or_else(PoisonError::into_inner) = file;
}

/// The sound to play, as a whole WAV file at `volume` percent: the player's
/// own, or the chime when they have none or when its file has gone.
pub fn sound(volume: u8) -> Option<Vec<u8>> {
    let own = OWN.lock().unwrap_or_else(PoisonError::into_inner).clone();
    own.and_then(|file| std::fs::read(file).ok())
        .and_then(|wav| at_volume(wav, volume))
        .or_else(|| at_volume(CHIME_WAV.to_vec(), volume))
}

/// Whether `bytes` are a WAV file short enough to be played.
pub fn is_sound(bytes: &[u8]) -> bool {
    at_volume(bytes.to_vec(), 100).is_some()
}

/// A WAV file with its samples brought to `volume` percent. Windows has no
/// volume for a single sound. None for what isn't a short, uncompressed WAV.
fn at_volume(mut wav: Vec<u8>, volume: u8) -> Option<Vec<u8>> {
    if wav.len() > OWN_MAX || !wav.starts_with(b"RIFF") || wav.get(8..12)? != b"WAVE" {
        return None;
    }
    let gain = f32::from(volume.min(100)) / 100.0;
    let u16_at = |wav: &[u8], at: usize| Some(u16::from_le_bytes([*wav.get(at)?, *wav.get(at + 1)?]));
    let mut format = None;
    let mut at = 12;
    loop {
        let size = u32::from_le_bytes(wav.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let body = at + 8;
        match &wav[at..at + 4] {
            b"fmt " => {
                // The extensible kind gives the real one further on.
                let kind = match u16_at(&wav, body)? {
                    0xFFFE => u16_at(&wav, body + 24)?,
                    kind => kind,
                };
                format = Some((kind, u16_at(&wav, body + 14)?));
            }
            b"data" => {
                let end = body.saturating_add(size).min(wav.len());
                scale_samples(&mut wav[body..end], format?, gain)?;
                return Some(wav);
            }
            _ => {}
        }
        // Chunks start on even bytes.
        at = body.checked_add(size)?.checked_add(size % 2)?;
    }
}

/// `format`: 1 for whole numbers or 3 for floats, and the bits of a sample.
fn scale_samples(data: &mut [u8], format: (u16, u16), gain: f32) -> Option<()> {
    match format {
        (1, 8) => {
            for s in data {
                *s = ((f32::from(*s) - 128.0) * gain + 128.0) as u8;
            }
        }
        (1, 16) => {
            for s in data.as_chunks_mut::<2>().0 {
                let value = f32::from(i16::from_le_bytes([s[0], s[1]])) * gain;
                s.copy_from_slice(&(value as i16).to_le_bytes());
            }
        }
        (1, 24) => {
            for s in data.as_chunks_mut::<3>().0 {
                let value = (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 * gain;
                s.copy_from_slice(&(value as i32).to_le_bytes()[..3]);
            }
        }
        (1, 32) => {
            for s in data.as_chunks_mut::<4>().0 {
                let value = f64::from(i32::from_le_bytes([s[0], s[1], s[2], s[3]])) * f64::from(gain);
                s.copy_from_slice(&(value as i32).to_le_bytes());
            }
        }
        (3, 32) => {
            for s in data.as_chunks_mut::<4>().0 {
                let value = f32::from_le_bytes([s[0], s[1], s[2], s[3]]) * gain;
                s.copy_from_slice(&value.to_le_bytes());
            }
        }
        _ => return None,
    }
    Some(())
}

/// Time on screen, both moves included.
pub const STAY: Duration = Duration::from_secs(2);
const ENTER: Duration = Duration::from_millis(220);
const LEAVE: Duration = Duration::from_millis(200);
/// How far above its place it comes from, in points of the picture.
const DROP: f32 = 22.0;

/// Turns closer than this follow on from each other: the player is already at
/// it, and only the first one chimes.
const CHAIN: Duration = Duration::from_secs(4);

/// Whether this turn is to chime. `last` is when the one before came, which
/// this one replaces: eight characters in a row chime once.
pub fn chimes(last: &mut Option<Instant>, now: Instant) -> bool {
    last.replace(now).is_none_or(|before| now.duration_since(before) >= CHAIN)
}

/// The height of a client the picture is drawn for, pixel for pixel.
const DRAWN_FOR: f32 = 1482.0;
/// From the top of the game to the picture, for that height.
const ABOVE: f32 = 25.0;

/// The banner in the interface's language, `width` x `height` pixels.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Premultiplied, blue first, as Windows wants it.
    pub bgra: Vec<u8>,
}

pub fn picture(scale: f32) -> Option<Picture> {
    let svg = match &*rust_i18n::locale() {
        "en" => EN_SVG,
        "es" => ES_SVG,
        _ => FR_SVG,
    };
    render(svg, scale)
}

fn render(svg: &[u8], scale: f32) -> Option<Picture> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).ok()?;
    let (width, height) = (tree.size().width() * scale, tree.size().height() * scale);
    let mut pixels = tiny_skia::Pixmap::new(width.ceil() as u32, height.ceil() as u32)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixels.as_mut());
    let (width, height) = (pixels.width(), pixels.height());
    let mut bgra = pixels.take();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(Picture { width, height, bgra })
}

/// Its size relative to the picture, for a client `height` pixels high.
pub fn scale(height: i32) -> f32 {
    (height as f32 / DRAWN_FOR).clamp(0.5, 2.0)
}

/// Top left corner of a picture `width` wide at `scale`, over a client at
/// `(left, top)`, `across` x `high` pixels. Rétro draws its map 4:3 against
/// the right edge, with the chat in what is left: the banner goes at the top
/// of the map, in its middle.
pub fn place((left, top, across, high): (i32, i32, i32, i32), width: u32, scale: f32) -> (i32, i32) {
    let map = across.min(high * 4 / 3);
    let x = left + across - map + (map - width as i32) / 2;
    (x, top + (ABOVE * scale) as i32)
}

/// Opacity, from 0 to 1, and height above its place, in picture points, this
/// long after it came and, once it leaves, after that. None: it has left.
pub fn pose(since: Duration, leaving: Option<Duration>, animated: bool) -> Option<(f32, f32)> {
    if !animated {
        return leaving.is_none().then_some((1.0, 0.0));
    }
    let part = |t: Duration, of: Duration| (t.as_secs_f32() / of.as_secs_f32()).min(1.0);
    let come = 1.0 - (1.0 - part(since, ENTER)).powi(3);
    let gone = leaving.map_or(0.0, |t| part(t, LEAVE));
    (gone < 1.0).then_some((come * (1.0 - gone), DROP * ((1.0 - come) + 0.5 * gone * gone)))
}

/// Whether it is moving: between its two moves, nothing is redrawn.
pub fn moving(since: Duration, leaving: bool) -> bool {
    leaving || since < ENTER
}

/// When to start leaving, for the whole to last `STAY`.
pub fn leaves_at(animated: bool) -> Duration {
    if animated { STAY - LEAVE } else { STAY }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_a_see_through_picture() {
        for svg in [FR_SVG, EN_SVG, ES_SVG] {
            let p = render(svg, 0.5).expect("renders");
            assert_eq!((p.width, p.height), (300, 70));
            let alpha = |x: u32, y: u32| p.bgra[((y * p.width + x) * 4 + 3) as usize];
            assert_eq!(alpha(0, 0), 0);
            // Between the rim and the words.
            assert!((150..230).contains(&alpha(30, 35)), "{}", alpha(30, 35));
        }
        assert!(is_sound(CHIME_WAV));
        assert!(!is_sound(b"ID3 not a wave file"));
        assert!(!is_sound(&[CHIME_WAV, &[0; OWN_MAX]].concat()));
    }

    /// A mono WAV of this format, with an odd chunk before the samples.
    fn wav(kind: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVELIST\x01\0\0\0x\0fmt \x10\0\0\0".to_vec();
        out.extend(kind.to_le_bytes());
        out.extend([1, 0, 0x44, 0xAC, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend(bits.to_le_bytes());
        out.extend(b"data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    #[test]
    fn the_volume_applies_to_every_usual_wav() {
        let half = |kind, bits, data: &[u8]| {
            let out = at_volume(wav(kind, bits, data), 50).unwrap();
            out[out.len() - data.len()..].to_vec()
        };
        assert_eq!(half(1, 8, &[128, 228, 28]), [128, 178, 78]);
        assert_eq!(half(1, 16, &(-2000i16).to_le_bytes()), (-1000i16).to_le_bytes());
        assert_eq!(half(1, 24, &(-200_000i32).to_le_bytes()[..3]), (-100_000i32).to_le_bytes()[..3]);
        assert_eq!(half(1, 32, &2_000_000i32.to_le_bytes()), 1_000_000i32.to_le_bytes());
        assert_eq!(half(3, 32, &0.5f32.to_le_bytes()), 0.25f32.to_le_bytes());
        // As it is at full volume, silent at none.
        assert_eq!(at_volume(CHIME_WAV.to_vec(), 100).unwrap(), CHIME_WAV);
        let silent = at_volume(CHIME_WAV.to_vec(), 0).unwrap();
        assert!(silent[44..].iter().all(|&s| s == 0));
        // Compressed, cut short, or without samples.
        assert!(at_volume(wav(2, 4, &[1, 2]), 50).is_none());
        assert!(at_volume(CHIME_WAV[..30].to_vec(), 50).is_none());
        assert!(at_volume(b"RIFF\0\0\0\0WAVE".to_vec(), 50).is_none());
        // Sizes that lie.
        let mut lying = wav(1, 16, &[1, 2, 3, 4]);
        let size = lying.len() - 8;
        lying[size..size + 4].fill(0xFF);
        assert!(at_volume(lying, 50).is_some());
    }

    #[test]
    fn it_sits_at_the_top_of_the_map() {
        // A 2560 x 1440 screen with the chat on the left: the map goes from
        // 781 to 2560.
        let (x, y) = place((0, 34, 2560, 1334), 600, scale(1334));
        assert_eq!((x + 300, y), (1671, 56));
        // No room for the chat: the map takes the whole width.
        assert_eq!(place((100, 0, 800, 700), 300, 0.5).0, 350);
    }

    #[test]
    fn turns_in_a_row_chime_once() {
        let start = Instant::now();
        let mut last = None;
        let mut at = |s| chimes(&mut last, start + Duration::from_secs(s));
        assert!(at(0));
        // Each one 3 s after the one before, well past 4 s from the first.
        assert!(!at(3) && !at(6) && !at(9));
        // Then the others played.
        assert!(at(13));
    }

    #[test]
    fn it_comes_stays_and_leaves() {
        let ms = Duration::from_millis;
        assert_eq!(pose(ms(0), None, true), Some((0.0, DROP)));
        assert_eq!(pose(ms(1000), None, true), Some((1.0, 0.0)));
        assert!(pose(ms(1900), Some(ms(100)), true).is_some_and(|(o, _)| o < 1.0));
        assert_eq!(pose(ms(2000), Some(LEAVE), true), None);
        // Without animations: there, then gone.
        assert_eq!(pose(ms(0), None, false), Some((1.0, 0.0)));
        assert_eq!(pose(ms(2000), Some(ms(0)), false), None);
    }
}
