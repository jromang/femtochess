//! The device's screen, the same on every board and in the simulator: its Slint UI (`ui/`), the
//! model's views drawn on it and its touches turned into commands ([`Screen`]), and the platform
//! that draws it into memory with Slint's software renderer ([`platform`]).
//!
//! `ui/eboard.slint`, the simulator's emulated e-board, is compiled here too, so that both windows
//! share their types (`SquareData`…); a board never creates it, and the linker leaves it out.
//!
//! # Text
//!
//! The six fonts the `.slint` files import (`ui/fonts/`: Noto Sans 400, 600 and 700 for the text,
//! DejaVu Sans Mono 400 and 700 for the clocks and the notation, Noto Sans Symbols 2 for the
//! pieces; 196 KB, cut down by `tools/fonts/subset.py`) are embedded in the binary as they are
//! (build.rs, Slint's `EmbedFiles`), and Slint's software renderer draws the text from them at run
//! time with its std font stack: fontique finds the fonts, parley lays the text out and shapes it
//! (with the fonts' kerning), swash rasterises each glyph at the text's size and a quarter-pixel
//! position into Slint's glyph cache. The boards and the simulator draw the same way from the
//! same fonts, so the simulator's screens are the board's pixels.
//!
//! - **Only these fonts**: the platform gives Slint a font collection without the system's
//!   ([`platform::embedded_fonts_only`]): the PC never draws a character from its own fonts,
//!   which a board does not have. A character missing from its font is not drawn as it should be
//!   (the font's missing glyph, or nothing); the tests check that every character the screens
//!   show is in the fonts that draw it (Latin-1 and Latin Extended-A in the text fonts,
//!   punctuation, the figurines in the monospaced ones, the pieces in the pieces' font).
//! - **The glyph cache**: Slint's, on the thread that draws, holds at most 1 MiB of glyph pixels
//!   (an alpha map a glyph, a byte a pixel), the least recently used first out; Slint 1.19 has no
//!   setting for it. A glyph is rasterised the first time it is drawn at a size, then drawn from
//!   the cache. On the PC, the boot screen's first frame leaves 128 KB more on the heap (the
//!   glyphs, the laid-out text, the fonts' tables read): 81 KB in 632 blocks under 1 KB, which a
//!   board puts in its internal RAM, and 47 KB in 19 larger ones, in PSRAM; Home, New game, the
//!   settings and Sound and voice after it bring the whole to about 320 KB.
//! - **Time**: on the PC, the boot screen's first frame takes about 0.7 ms (cold: its glyphs
//!   rasterised), the next ones 0.09 ms (warm). `examples/start_screen.rs` prints them.
//!
//! Until #174 the glyphs were pre-rendered at build time (`EmbedForSoftwareRenderer`), as signed
//! distance fields: 4.6 MB of the CoreP4X's flash for 378 characters in six fonts, without
//! kerning. The run-time stack takes about as much: the fonts (196 KB), Slint's text stack
//! (parley, harfrust, skrifa and read-fonts, swash and zeno, fontique, ICU's segmenters: about
//! 1.3 MB), and 3.05 MB of ICU's word dictionaries for the scripts written without spaces (Thai,
//! Lao, Khmer, Burmese, Chinese, Japanese), which Slint 1.19 links in on every target but
//! WebAssembly (parley's `complex-scripts`, with no Slint feature to turn it off): the firmware
//! went from 13.51 MB to 13.48 MB. Without those dictionaries it would be 10.42 MB (tried with
//! parley patched).

#![deny(unsafe_code)]

mod generated {
    //! The code generated from `ui/*.slint`.
    #![allow(unsafe_code, missing_debug_implementations, clippy::unwrap_used)]
    slint::include_modules!();
}

mod icons;
pub mod platform;
mod render;
pub mod sample;
mod screen;

pub use generated::*;
pub use screen::Screen;
/// Slint, as this crate uses it (the boards' and the simulator's version).
pub use slint;

/// The device's screen's width, in pixels.
pub const WIDTH: u32 = 480;
/// The device's screen's height, in pixels.
pub const HEIGHT: u32 = 480;

#[cfg(test)]
mod tests {
    use femtochess_core::preferences::VINTAGE;
    use femtochess_core::vintage::PROGRAMS;
    use femtochess_ui_model::text;
    use skrifa::MetadataProvider;

    /// The text's fonts (`Theme.sans`, the windows' default), as embedded.
    const SANS: [&[u8]; 3] = [
        include_bytes!("../ui/fonts/NotoSans-Regular.ttf"),
        include_bytes!("../ui/fonts/NotoSans-SemiBold.ttf"),
        include_bytes!("../ui/fonts/NotoSans-Bold.ttf"),
    ];
    /// The clocks' and the notation's (`Theme.mono`).
    const MONO: [&[u8]; 2] = [
        include_bytes!("../ui/fonts/DejaVuSansMono.ttf"),
        include_bytes!("../ui/fonts/DejaVuSansMono-Bold.ttf"),
    ];
    /// The pieces' (`Theme.pieces`).
    const PIECES: [&[u8]; 1] = [include_bytes!("../ui/fonts/NotoSansSymbols2-Regular.ttf")];

    /// The characters of `text` that one of `fonts` lacks, but for the line breaks: Slint draws
    /// them from no other font.
    fn missing(fonts: &[&[u8]], text: &str) -> String {
        let fonts: Vec<_> = fonts
            .iter()
            .map(|data| skrifa::FontRef::new(data).expect("a font"))
            .collect();
        text.chars()
            .filter(|&c| c != '\n' && fonts.iter().any(|font| font.charmap().map(c).is_none()))
            .collect()
    }

    #[test]
    fn the_vintage_machines_names_are_drawn() {
        for set in VINTAGE {
            let (name, about) = text::vintage(set);
            assert_eq!(missing(&SANS, name), "", "{set}: {name}");
            assert_eq!(missing(&SANS, about), "", "{set}: {about}");
        }
        for program in &PROGRAMS {
            assert_eq!(missing(&SANS, program.maker), "", "{}", program.set);
            assert_eq!(missing(&SANS, program.author), "", "{}", program.set);
        }
    }

    #[test]
    fn french_german_and_the_opening_names_are_drawn() {
        let french = "àâæçéèêëîïôœùûüÿ ÀÂÆÇÉÈÊËÎÏÔŒÙÛÜŸ « » ’ – — …";
        let german = "äöüß ÄÖÜẞ „ “ ‚ ‘";
        // The letters of lichess-org/chess-openings beyond ASCII (Réti, Grünfeld, Kádas…).
        let openings = "üéäóöáøćč";
        for text in [french, german, openings] {
            assert_eq!(missing(&SANS, text), "");
        }
    }

    #[test]
    fn the_time_zones_cities_and_offsets_are_drawn() {
        for zone in &femtochess_core::zones::ZONES {
            assert_eq!(missing(&SANS, zone.city), "", "{}", zone.name);
        }
        let times = "UTC−3 · UTC+5:30 · --:-- · 2:32 PM";
        assert_eq!(missing(&SANS, times), "");
        assert_eq!(missing(&MONO, times), "");
    }

    #[test]
    fn the_notation_and_the_screens_signs_are_drawn() {
        // The results, the evaluations, the separators, the screens' arrows, the no-break space
        // (the thousands' "2 789 785", "on the board"): in both. There is no narrower no-break
        // space (U+202F).
        let signs = "½–½ ± − × · ‹ › “ ” … ° % \u{a0}";
        assert_eq!(missing(&SANS, "\u{202f}"), "\u{202f}");
        assert_eq!(missing(&SANS, signs), "");
        assert_eq!(missing(&MONO, signs), "");
        // In the monospaced fonts only, which the screens draw them with (Noto Sans has none of
        // them): the moves' figurines, a move's squares ("e2 → e4"), a machine's rating ("≈2040").
        assert_eq!(missing(&MONO, "♔♕♖♗♘♙♚♛♜♝♞♟ → ≈"), "");
        assert_eq!(missing(&SANS, "♔→≈"), "♔→≈");
    }

    #[test]
    fn the_pieces_are_drawn() {
        // The boards' pieces, and the signs drawn in the pieces' font (ui/device.slint).
        assert_eq!(missing(&PIECES, "♔♕♖♗♘♙♚♛♜♝♞♟▶"), "");
    }
}
