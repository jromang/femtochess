//! Conic's Computer Chess.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{engine_at, game, last_move, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::other::conic::{Key, Machine, Model};
use femtochess_retro::rom::VerifiedSet;

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 6] = ["1", "3", "5", "7", "9", "11"];

/// The program and its modified version.
fn programs() -> impl Iterator<Item = (Model, VerifiedSet)> {
    Model::ALL
        .into_iter()
        .map(|model| (model, roms::load(model.set())))
}

/// It plays both sides, at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn the_machine_plays_games() {
    for (model, set) in programs() {
        let start = std::time::Instant::now();
        let (_, moves) = game(&mut engine_at(&set, LEVELS[0]), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut engine_at(&set, LEVELS[0]), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{:.1?}", start.elapsed());
    }
}

/// Every level of Randy's table is taken: the machine keeps it in its memory (its LEDs draw its
/// number meanwhile).
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for (model, set) in programs() {
        let mut fresh = Machine::new(model, &set);
        fresh.run(8.0, &NEVER).expect("runs");
        fresh.press(Key::Clear, 1.0, &NEVER).expect("runs");
        for level in LEVELS {
            let mut m = fresh.clone();
            let n = level.parse().expect("a number");
            m.set_level(n, &NEVER).expect("runs");
            assert_eq!(m.level(), n, "{model:?} level {level}");
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for (_, set) in programs() {
        let mut machine = engine_at(&set, LEVELS[0]);
        takeback(&mut machine);
    }
}

/// The emulation's speed, in release mode: the machine thinking as White for 30 seconds of its
/// time (`cargo test --release --test conic speed -- --ignored --nocapture`).
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    use femtochess_retro::follow::Hands;
    let set = roms::load(Model::Conic.set());
    let mut m = Machine::new(Model::Conic, &set);
    m.run(8.0, &NEVER).expect("runs");
    m.press(Key::Clear, 1.0, &NEVER).expect("runs");
    m.go(&NEVER).expect("runs");
    let start = std::time::Instant::now();
    m.run(30.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    eprintln!("{:.0}× real time", 30.0 / host);
}

/// The machine's own promotion (always to a queen).
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_followed() {
    for (_, set) in programs() {
        let mut machine = engine_at(&set, LEVELS[0]);
        let game = "d2d4 e7e5 d4e5 g8f6 c1g5 f8d6 e5d6 d8e7 d6e7 h8f8";
        let m = last_move(&mut machine, true, game);
        assert_eq!(uci(m), "e7f8q");
    }
}

/// The rook's LEDs must not hide the castle after the king leaves e8.
/// In the first line both f8 and g8 are legal king destinations after 7.Rb1.
#[test]
#[ignore = "needs the ROMs"]
fn the_machine_castles_and_continues_playing() {
    for (_, set) in programs() {
        for game in [
            "c2c4 e7e5 g1h3 b8c6 e2e3 d8f6 b1c3 f8e7 d1g4 g8h6 g4e6 f6e6 a1b1 e8g8 d2d3",
            "b1a3 d7d5 e2e4 d5e4 c2c3 d8d5 a3b1 c8e6 d1e2 b8c6 d2d4 e8c8 e2g4",
        ] {
            last_move(&mut engine_at(&set, LEVELS[0]), false, game);
        }
    }
}
