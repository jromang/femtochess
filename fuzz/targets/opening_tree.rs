//! The opening tree of the card.
#![no_main]

use std::io::Cursor;

use femtochess_otree::Tree;
use libfuzzer_sys::fuzz_target;
use shakmaty::{Chess, Position};

fuzz_target!(|data: &[u8]| {
    let Ok(mut tree) = Tree::open(Cursor::new(data)) else {
        return;
    };
    let header = tree.header().clone();
    for band in 0..=header.bands.len() {
        header.band_range(band);
    }
    header.band(1500);
    // Down the first move of each position, as far as the tree goes.
    let mut position = Chess::default();
    for _ in 0..8 {
        let Ok(moves) = tree.moves(&position) else {
            return;
        };
        for played in &moves {
            played.total().games();
        }
        let Some(first) = moves.first() else {
            return;
        };
        position.play_unchecked(first.mv);
    }
});
