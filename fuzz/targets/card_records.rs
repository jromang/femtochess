//! What the device keeps of its player on the card and in its flash, and the card's lists. The
//! first byte says which; what is read is written, and read again the same.
#![no_main]

use femtochess_core::books::Books;
use femtochess_core::estimate::{self, Estimate};
use femtochess_core::interrupted::Interrupted;
use femtochess_core::openings::Openings;
use femtochess_core::preferences::Preferences;
use femtochess_core::{puzzle, repertoire};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&which, text)) = data.split_first() else {
        return;
    };
    let text = String::from_utf8_lossy(text);
    match which {
        b'0' => {
            let written = Preferences::from_toml(&text).0.to_toml();
            assert_eq!(Preferences::from_toml(&written).0.to_toml(), written);
        }
        b'1' => {
            let mut estimate = Estimate::from_toml(&text).0;
            let written = estimate.to_toml();
            estimate.count(&estimate::Result {
                opponent: "Maia 1500".into(),
                rating: 1500,
                deviation: 80.0,
                score: 1.0,
            });
            assert_eq!(Estimate::from_toml(&written).0.to_toml(), written);
        }
        b'2' => {
            let mut progress = puzzle::Progress::from_toml(&text, 1500).0;
            let written = progress.to_toml();
            progress.score("00008", 1600, true);
            progress.score("00008", 1600, false);
            progress.wanted();
            assert_eq!(
                puzzle::Progress::from_toml(&written, 1500).0.to_toml(),
                written
            );
        }
        b'3' => {
            let written = repertoire::Progress::from_toml(&text).0.to_toml();
            assert_eq!(
                repertoire::Progress::from_toml(&written).0.to_toml(),
                written
            );
        }
        b'4' => {
            if let Ok(game) = Interrupted::parse(&text) {
                let written = game.to_text();
                let again = Interrupted::parse(&written).expect("a game we wrote");
                assert_eq!(again.to_text(), written);
            }
        }
        b'5' => {
            let (openings, _) = Openings::from_tsv(&text);
            openings.of_position(&shakmaty::Chess::default());
        }
        b'6' => {
            let books = Books::from_ini(&text);
            for book in books.iter() {
                books.position(&book.file);
            }
        }
        _ => {}
    }
});
