//! Static asset bytes embedded into the binary at compile time.
//! Single source of truth so the same PNG / SVG isn't `include_bytes!`-ed
//! from multiple modules.

pub const ICON_PNG: &[u8] = include_bytes!("../resources/icons/icon.png");
/// The head alone, still readable in the system tray.
pub const SMALL_ICON_PNG: &[u8] = include_bytes!("../resources/icons/icon-small.png");
pub const GITHUB_SVG: &[u8] = include_bytes!("../resources/icons/github.svg");
pub const FLAG_FR_SVG: &[u8] = include_bytes!("../resources/flags/fr.svg");
pub const FLAG_EN_SVG: &[u8] = include_bytes!("../resources/flags/en.svg");
pub const FLAG_ES_SVG: &[u8] = include_bytes!("../resources/flags/es.svg");

/// The pictures of the notifications and settings, drawn for this application
/// by `resources/glyphs/draw.js`.
macro_rules! glyphs {
    ($($name:literal),*) => {
        &[$((
            $name,
            concat!("bytes://glyphs/", $name, ".svg"),
            include_bytes!(concat!("../resources/glyphs/", $name, ".svg")),
        )),*]
    };
}

/// The title, drawn from the Lilita One font (`resources/branding/`).
pub const WORDMARK_SVG: &[u8] = include_bytes!("../resources/branding/wordmark.svg");

pub const GLYPHS: &[(&str, &str, &[u8])] = glyphs!(
    "combat", "message", "group", "trade", "craft", "challenge", "perceptor", "scale", "launch",
    "shortcuts", "close", "taskbar", "short_names", "on_top", "options", "overlay", "move",
    "autofocus", "accept", "about", "mount", "eye", "eye_off", "autostart", "maximize", "motion",
    "book", "bell", "bell_quiet", "overlay_open", "overlay_cross"
);

/// Class avatar PNGs keyed by canonical filename stem (lowercase, no
/// accent). The key is the `class_filename()` output and is reused as
/// the egui texture cache key. Order is alphabetical for diff stability.
pub const CLASS_PNGS: &[(&str, &[u8])] = &[
    ("bellaphone", include_bytes!("../resources/classes/bellaphone.png")),
    ("cra", include_bytes!("../resources/classes/cra.png")),
    ("ecaflip", include_bytes!("../resources/classes/ecaflip.png")),
    ("eliotrope", include_bytes!("../resources/classes/eliotrope.png")),
    ("eniripsa", include_bytes!("../resources/classes/eniripsa.png")),
    ("enutrof", include_bytes!("../resources/classes/enutrof.png")),
    ("feca", include_bytes!("../resources/classes/feca.png")),
    ("forgelance", include_bytes!("../resources/classes/forgelance.png")),
    ("huppermage", include_bytes!("../resources/classes/huppermage.png")),
    ("iop", include_bytes!("../resources/classes/iop.png")),
    ("osamodas", include_bytes!("../resources/classes/osamodas.png")),
    ("ouginak", include_bytes!("../resources/classes/ouginak.png")),
    ("pandawa", include_bytes!("../resources/classes/pandawa.png")),
    ("roublard", include_bytes!("../resources/classes/roublard.png")),
    ("sacrieur", include_bytes!("../resources/classes/sacrieur.png")),
    ("sadida", include_bytes!("../resources/classes/sadida.png")),
    ("sram", include_bytes!("../resources/classes/sram.png")),
    ("steamer", include_bytes!("../resources/classes/steamer.png")),
    ("xelor", include_bytes!("../resources/classes/xelor.png")),
    ("zobal", include_bytes!("../resources/classes/zobal.png")),
];

/// Dofus Rétro class heads, from Dracoon (MIT). Picked by hand: Retro window
/// titles carry no class. In the game's order of classes, male then female.
macro_rules! retro_heads {
    ($($class:literal),*) => {
        &[$(
            (concat!($class, "_m"), include_bytes!(concat!("../resources/classes-retro/", $class, "_m.png"))),
            (concat!($class, "_f"), include_bytes!(concat!("../resources/classes-retro/", $class, "_f.png"))),
        )*]
    };
}

pub const RETRO_CLASS_PNGS: &[(&str, &[u8])] = retro_heads!(
    "feca", "osamodas", "enutrof", "sram", "xelor", "ecaflip", "eniripsa", "iop", "cra", "sadida",
    "sacrieur", "pandawa"
);

/// Every class head, of both games.
pub fn class_pngs() -> impl Iterator<Item = &'static (&'static str, &'static [u8])> {
    CLASS_PNGS.iter().chain(RETRO_CLASS_PNGS)
}

/// The name of the Retro head `stem`, when there is one.
pub fn retro_head(stem: &str) -> Option<&'static str> {
    RETRO_CLASS_PNGS.iter().map(|(name, _)| *name).find(|name| *name == stem)
}

/// The interface's font, Lilita One by Juan Montoreano (SIL Open Font License
/// 1.1, in `resources/fonts/LilitaOne-OFL.txt`).
pub const UI_FONT_TTF: &[u8] = include_bytes!("../resources/fonts/LilitaOne-Regular.ttf");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_retro_classes_in_both_genders_and_no_clash_with_unity() {
        assert_eq!(RETRO_CLASS_PNGS.len(), 24);
        assert_eq!(retro_head("iop_f"), Some("iop_f"));
        assert_eq!(retro_head("iop"), None);
        // The picker sets each male beside its female.
        for pair in RETRO_CLASS_PNGS.chunks(2) {
            let (class, male) = pair[0].0.split_once('_').unwrap();
            assert_eq!(male, "m");
            assert_eq!(pair[1].0, format!("{class}_f"));
        }
        let mut names: Vec<_> = class_pngs().map(|(name, _)| *name).collect();
        names.sort_unstable();
        let all = names.len();
        names.dedup();
        assert_eq!(names.len(), all);
    }
}
