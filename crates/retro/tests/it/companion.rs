//! SciSys's Chess Companion.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{engine_at, game, last_move, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::saitek::companion::{Machine, Model};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 5] = ["3", "4", "5", "6", "7"];

/// It plays both sides, at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn the_machine_plays_games() {
    let set = roms::load(Model::Companion.set());
    let start = std::time::Instant::now();
    let (_, moves) = game(&mut engine_at(&set, LEVELS[0]), false, 12);
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(&mut engine_at(&set, LEVELS[0]), true, 8);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// Every level of Randy's table is taken: its rank LED lit.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    let set = roms::load(Model::Companion.set());
    let mut fresh = Machine::new(Model::Companion, &set);
    fresh.run(1.0, &NEVER).expect("runs");
    for level in LEVELS {
        let mut m = fresh.clone();
        let n = level.parse().expect("a number");
        assert!(m.set_level(n, &NEVER).expect("runs"), "level {level}");
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::Companion.set());
    let mut machine = engine_at(&set, LEVELS[0]);
    takeback(&mut machine);
}

/// The emulation's speed, in release mode: the machine thinking as White for 30 seconds of its
/// time (`cargo test --release --test companion speed -- --ignored --nocapture`).
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    use femtochess_retro::follow::Hands;
    let set = roms::load(Model::Companion.set());
    let mut m = Machine::new(Model::Companion, &set);
    m.run(1.0, &NEVER).expect("runs");
    m.go(&NEVER).expect("runs");
    let start = std::time::Instant::now();
    m.run(30.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    eprintln!("{:.0}× real time", 30.0 / host);
}

/// The machine's own promotion, read on its LEDs, its square pressed again.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_followed() {
    let set = roms::load(Model::Companion.set());
    let game = "e2e4 f7f5 e4f5 g7g6 f5g6 h7h6 d2d4 h8h7 g6h7 e7e5";
    let m = last_move(&mut engine_at(&set, LEVELS[0]), true, game);
    assert_eq!(uci(m), "h7g8q");
}
