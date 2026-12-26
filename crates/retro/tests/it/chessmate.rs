//! Commodore's Chessmate.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{engine_at, game, last_move, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::other::chessmate::{Machine, Model};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 7] = ["2", "3", "4", "5", "6", "7", "8"];

/// It plays both sides, at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn the_machine_plays_games() {
    let set = roms::load(Model::Chessmate.set());
    let start = std::time::Instant::now();
    let (_, moves) = game(&mut engine_at(&set, LEVELS[0]), false, 12);
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(&mut engine_at(&set, LEVELS[0]), true, 8);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// Every level of Randy's table is taken: the machine keeps it in its memory (its display shows
/// `F` and the level's digit meanwhile).
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    let set = roms::load(Model::Chessmate.set());
    let mut fresh = Machine::new(Model::Chessmate, &set);
    fresh.run(1.0, &NEVER).expect("runs");
    for level in LEVELS {
        let mut m = fresh.clone();
        let n = level.parse().expect("a number");
        m.set_level(n, &NEVER).expect("runs");
        assert_eq!(m.level(), n, "level {level}");
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::Chessmate.set());
    let mut machine = engine_at(&set, LEVELS[0]);
    takeback(&mut machine);
}

/// The emulation's speed, in release mode: the machine thinking as White for 30 seconds of its
/// time (`cargo test --release --test chessmate speed -- --ignored --nocapture`).
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    use femtochess_retro::follow::Hands;
    let set = roms::load(Model::Chessmate.set());
    let mut m = Machine::new(Model::Chessmate, &set);
    m.run(1.0, &NEVER).expect("runs");
    m.go(&NEVER).expect("runs");
    let start = std::time::Instant::now();
    m.run(30.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    eprintln!("{:.0}× real time", 30.0 / host);
}

/// The machine's own promotion (always to a queen), read on its display.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_followed() {
    let set = roms::load(Model::Chessmate.set());
    let game = "d2d4 e7e5 d4e5 g8f6 e5f6 f8e7 f6e7 h8f8";
    let m = last_move(&mut engine_at(&set, LEVELS[0]), true, game);
    assert_eq!(uci(m), "e7d8q");
}
