//! Intelligent Games' Intelligent Chess.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{engine_at, game, last_move, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::saitek::intchess::{Key, Machine, Model};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "8", "11", "12"];

/// It plays both sides, at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn the_machine_plays_games() {
    let set = roms::load(Model::IntelligentChess.set());
    let start = std::time::Instant::now();
    let (_, moves) = game(&mut engine_at(&set, LEVELS[0]), false, 12);
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(&mut engine_at(&set, LEVELS[0]), true, 8);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// Every level of Randy's table is taken: the display shows it (`L` and its number) before
/// Enter.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    let set = roms::load(Model::IntelligentChess.set());
    let mut fresh = Machine::new(Model::IntelligentChess, &set);
    fresh.run(0.5, &NEVER).expect("runs");
    fresh.reset();
    fresh.run(0.5, &NEVER).expect("runs");
    fresh.press(Key::NewGame, 0.5, &NEVER).expect("runs");
    fresh.run(0.5, &NEVER).expect("runs");
    for level in LEVELS {
        let mut m = fresh.clone();
        let n = level.parse().expect("a number");
        assert!(m.set_level(n, &NEVER).expect("runs"), "level {level}");
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::IntelligentChess.set());
    let mut machine = engine_at(&set, LEVELS[0]);
    takeback(&mut machine);
}

/// The emulation's speed, in release mode: the machine thinking as White for 30 seconds of its
/// time (`cargo test --release --test intchess speed -- --ignored --nocapture`).
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    use femtochess_retro::follow::Hands;
    let set = roms::load(Model::IntelligentChess.set());
    let mut m = Machine::new(Model::IntelligentChess, &set);
    m.run(0.5, &NEVER).expect("runs");
    m.reset();
    m.run(0.5, &NEVER).expect("runs");
    m.press(Key::NewGame, 0.5, &NEVER).expect("runs");
    m.run(0.5, &NEVER).expect("runs");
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
    let set = roms::load(Model::IntelligentChess.set());
    let game = "e2e4 c7c5 b1c3 c5c4 f1c4 a7a6 d2d4 e7e6 c1f4 d7d5 e4d5 f8c5 d4c5 g8f6 d5e6 f6g8 \
                e6f7 e8e7 d1d8 e7d8";
    let m = last_move(&mut engine_at(&set, LEVELS[0]), true, game);
    assert_eq!(uci(m), "f7f8q");
}
