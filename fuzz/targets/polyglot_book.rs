//! A Polyglot opening book.
#![no_main]

use std::io::Cursor;

use femtochess_engines::polyglot::Book;
use libfuzzer_sys::fuzz_target;
use shakmaty::{Chess, Position};

fuzz_target!(|data: &[u8]| {
    let Ok(mut book) = Book::new(Cursor::new(data)) else {
        return;
    };
    let mut position = Chess::default();
    for random in 0..8 {
        let Ok(Some(m)) = book.pick(&position, random) else {
            return;
        };
        position.play_unchecked(m);
    }
});
