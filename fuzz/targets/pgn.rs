//! A file of games: shown one by one, written again, and trained as a repertoire.
#![no_main]

use std::io::{BufReader, Cursor};

use femtochess_core::pgn;
use femtochess_core::record::{Record, next_game};
use femtochess_core::repertoire::Tree;
use libfuzzer_sys::fuzz_target;
use shakmaty::Color;

fuzz_target!(|data: &[u8]| {
    // A small buffer: what is looked for lies across two of them.
    let mut reader = BufReader::with_capacity(16, Cursor::new(data));
    while let Ok(Some(found)) = next_game(&mut reader) {
        let Some(record) = Record::read(&found.text) else {
            continue;
        };
        assert_eq!(record.annotations.len(), record.game.ply_count());
        let annotations: Vec<_> = record.annotations.iter().cloned().map(Some).collect();
        let text =
            pgn::write_annotated(&record.game, &record.tags, record.game.end(), &annotations);
        let again = Record::read(text.as_bytes()).expect("a game we wrote");
        assert_eq!(again.game.moves(), record.game.moves());
    }
    if let Ok(tree) = Tree::read(data) {
        for side in Color::ALL {
            tree.lines(side);
        }
    }
});
