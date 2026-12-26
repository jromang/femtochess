//! The puzzles of the card.
#![no_main]

use std::io::Cursor;

use femtochess_puzzles::{Puzzles, Wanted, handled};
use femtochess_random::Xorshift64;
use libfuzzer_sys::fuzz_target;
use shakmaty::{Board, Position};

fuzz_target!(|data: &[u8]| {
    let Ok(mut puzzles) = Puzzles::open(Cursor::new(data)) else {
        return;
    };
    let mut random = Xorshift64::new(7);
    for (rating, themes, pieces) in [(1500, 0, None), (0, 1, Some(9)), (u16::MAX, u64::MAX, None)] {
        let wanted = Wanted {
            rating,
            themes,
            pieces,
        };
        let seen = |id: &[u8]| id.first() == Some(&b'0');
        if let Ok(Some(puzzle)) = puzzles.pick(&wanted, &Board::new(), &seen, &mut random) {
            handled(&Board::new(), puzzle.start.board());
        }
    }
});
