//! Keep the positions, repetitions and checks identical on the host and the board.

use std::hint::black_box;
use std::time::Instant;

use femtochess_core::record::Record;
use shakmaty::{Chess, Position, perft, san::San};

const LINE: &str = "e4 e5 Nf3 Nc6 Bb5 a6 Ba4 Nf6 O-O Be7 Re1 b5 Bb3 d6 c3 O-O h3 Nb8 d4 Nbd7";

fn measure(name: &str, repeats: usize, mut work: impl FnMut()) {
    work();
    for trial in 1..=5 {
        let start = Instant::now();
        for _ in 0..repeats {
            work();
        }
        let micros = start.elapsed().as_micros();
        println!("CHESSBENCH {name} {trial} {repeats} {micros}");
    }
}

pub(super) fn run() {
    let start = Chess::default();
    let mut position = start.clone();
    let mut moves = Vec::new();
    let mut pgn = String::new();
    for (index, word) in LINE.split_whitespace().enumerate() {
        let san = San::from_ascii(word.as_bytes()).expect("the benchmark uses valid SAN");
        let mv = san.to_move(&position).expect("the benchmark line is legal");
        moves.push((position.clone(), san, mv));
        position.play_unchecked(mv);
        if index % 2 == 0 {
            pgn.push_str(&(index / 2 + 1).to_string());
            pgn.push_str(". ");
        }
        pgn.push_str(word);
        pgn.push(' ');
    }
    pgn.push('*');
    measure("perft4", 1, || {
        assert_eq!(perft(black_box(&start), 4), 197_281);
    });
    measure("san", 500, || {
        for (pos, san, mv) in black_box(&moves) {
            assert_eq!(san.to_move(pos), Ok(*mv));
        }
    });
    measure("pgn", 100, || {
        let game = Record::read(black_box(pgn.as_bytes())).expect("the benchmark PGN is valid");
        assert!(game.complete);
        assert_eq!(game.game.ply_count(), moves.len());
        assert_eq!(game.game.current(), &position);
    });
}
