//! The device's screen, the same on every board and in the simulator: its Slint UI (`ui/`), the
//! model's views drawn on it and its touches turned into commands ([`Screen`]), the platform that
//! draws it into memory with Slint's software renderer ([`platform`]), and a board's touch panel
//! read on a thread of its own ([`touch`]).
//!
//! `ui/device.slint` is the window, each file of `ui/screens/` one of its screens: the struct it
//! draws, which `render` makes from a view, and the global its touches go through, which `touches`
//! connects. Their look is `ui/theme.slint`'s.
//!
//! `ui/eboard.slint`, the simulator's emulated e-board, is compiled here too, so that both windows
//! share their types (`SquareData`…); a board never creates it, and the linker leaves it out.
//!
//! # Glyphs
//!
//! No font is rasterised at run time: build.rs has Slint pre-render the glyphs
//! (`EmbedForSoftwareRenderer`), and the simulator draws with the same build, so its screens are
//! the board's pixels.
//!
//! - **Characters**: those of the `.slint` files' string literals, and every character of the
//!   text fonts ([`CHARACTERS`]: Latin-1, Latin Extended-A, punctuation, the figurines…), for the
//!   text that comes from the model. Any other character is left blank. Slint embeds the same
//!   characters in each of the six fonts; one that a font lacks is drawn from the build machine's
//!   own fonts (its sans-serif), so the pieces' font also carries every letter, never drawn.
//! - **Sizes**: signed distance fields, one size per font (2/3 of the largest literal
//!   `font-size`, at most 6 times the smallest: 72 px), scaled when drawn. Thin strokes drawn
//!   much larger than that (the outlined figurines of the 112 px move) lose a little. Alpha maps,
//!   the exact rasteriser's glyphs, would take one set per literal font size (13) in every font,
//!   about 18 MB for these characters.
//!
//! The six fonts have 378 characters each. Their rasters take 4.6 MB before compression.
//! CoreP4X releases restore the exact rasters to PSRAM at startup (boards/corep4x/pack.py).
//! Possible further savings include the pieces' font without the letters it never draws
//! (0.7 MB; Slint draws them from the machine's fonts), the monospaced fonts without the letters
//! their texts never show (about 1 MB), fewer fonts, Latin Extended-A dropped (1.5 MB, but some
//! opening and players' names need it), a smaller distance field (its area: 48 px instead of 72
//! px saves 55 %).

mod generated {
    //! The code generated from `ui/*.slint`.
    #![allow(
        clippy::all,
        clippy::pedantic,
        clippy::restriction,
        missing_debug_implementations,
        unreachable_pub,
        unsafe_code,
        reason = "Slint writes this code"
    )]
    slint::include_modules!();
}

#[cfg(feature = "desktop-chooser")]
mod chooser;
#[cfg(feature = "desktop-chooser")]
pub use chooser::{Chooser, ChooserText};

mod boot;
pub mod platform;
mod render;
pub mod sample;
mod screen;
pub mod touch;
mod touches;

pub use boot::BootStage;
pub use generated::*;
pub use screen::Screen;
/// Slint, as this crate uses it (the boards' and the simulator's version).
pub use slint;

/// The characters drawn besides those of the `.slint` files' string literals: every character of
/// the text fonts (build.rs). Any other is left blank.
pub const CHARACTERS: &str = include_str!(concat!(env!("OUT_DIR"), "/characters.txt"));

/// The device's screen's width, in pixels.
pub const WIDTH: u32 = 480;
/// The device's screen's height, in pixels.
pub const HEIGHT: u32 = 480;

#[cfg(test)]
mod tests {
    use super::CHARACTERS;
    use femtochess_core::preferences::VINTAGE;
    use femtochess_core::vintage::PROGRAMS;
    use femtochess_ui_model::{Language, text};

    fn missing(text: &str) -> String {
        text.chars()
            .filter(|&c| !c.is_whitespace() && !CHARACTERS.contains(c))
            .collect()
    }

    #[test]
    fn the_vintage_machines_names_are_drawn() {
        for set in VINTAGE {
            let name = text::vintage_name(set);
            assert_eq!(missing(name), "", "{set}: {name}");
        }
        for program in &PROGRAMS {
            assert_eq!(missing(program.maker), "", "{}", program.set);
            assert_eq!(missing(program.author), "", "{}", program.set);
        }
    }

    #[test]
    fn french_german_and_the_opening_names_are_drawn() {
        let french = "àâæçéèêëîïôœùûüÿ ÀÂÆÇÉÈÊËÎÏÔŒÙÛÜŸ « » ’ – — …";
        let german = "äöüß ÄÖÜẞ „ “ ‚ ‘";
        // The letters of lichess-org/chess-openings beyond ASCII (Réti, Grünfeld, Kádas…).
        let openings = "üéäóöáøćč";
        for text in [french, german, openings] {
            assert_eq!(missing(text), "");
        }
    }

    /// The other languages of PicoChess, for the translations to come: Dutch, Spanish, Italian.
    #[test]
    fn dutch_spanish_and_italian_are_drawn() {
        let dutch = "éëïóöü ÉËÏÓÖÜ ĳ Ĳ ‘ ’ “ ” „";
        let spanish = "áéíóúüñ ÁÉÍÓÚÜÑ ¿ ¡ « » ª º";
        let italian = "àèéìíîòóùú ÀÈÉÌÍÎÒÓÙÚ « »";
        for text in [dutch, spanish, italian] {
            assert_eq!(missing(text), "");
        }
    }

    /// Every message of every language, in all its variants (the variables, names and numbers,
    /// are checked where they come from).
    #[test]
    fn every_message_is_drawn() {
        for language in Language::ALL {
            for literal in language.literals() {
                assert_eq!(missing(literal), "", "{}: {literal}", language.code());
            }
        }
    }

    #[test]
    fn the_time_zones_cities_and_offsets_are_drawn() {
        for zone in &femtochess_core::zones::ZONES {
            assert_eq!(missing(zone.city), "", "{}", zone.name);
        }
        assert_eq!(missing("UTC−3 · UTC+5:30 · --:-- · 2:32 PM"), "");
    }

    #[test]
    fn the_notation_is_drawn() {
        assert_eq!(missing("♔♕♖♗♘♙♚♛♜♝♞♟ ½–½ ± − ≈ × · →"), "");
    }
}
