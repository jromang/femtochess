//! SciSys's President Chess and Sensor Chess.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{game, last_move, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::scisys::{Machine, Model, SciSys};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(_model: Model) -> &'static [&'static str] {
    &["1", "2", "3", "4", "5", "6"]
}

/// Every model plays both sides, at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_games() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut SciSys::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut SciSys::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of Randy's table is taken: its LED on the h file lit.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut fresh = Machine::new(model, &set);
        fresh.run(model.waking(), &NEVER).expect("runs");
        for level in levels(model) {
            let mut m = fresh.clone();
            let n = level.parse().expect("a number");
            assert!(
                m.set_level(n, &NEVER).expect("runs"),
                "{model:?} level {level}"
            );
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let model = Model::PresidentChess;
    let set = roms::load(model.set());
    let mut machine = SciSys::new(model, &set, levels(model)[0]);
    takeback(&mut machine);
}

/// The emulation's speed, in release mode: the machine thinking as White for 30 seconds of its
/// time (`cargo test --release --test scisys speed -- --ignored --nocapture`).
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    use femtochess_retro::follow::Hands;
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut m = Machine::new(model, &set);
        m.run(model.waking(), &NEVER).expect("runs");
        m.go(&NEVER).expect("runs");
        let start = std::time::Instant::now();
        m.run(30.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!("{model:?}: {:.0}× real time", 30.0 / host);
    }
}

/// The machine's own promotion, read on its status LEDs or its keys' LEDs.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_read() {
    for (model, game, last) in [
        (
            Model::PresidentChess,
            "d2d4 e7e5 d4e5 g8f6 e5f6 f8e7 f6e7 h8f8",
            "e7d8q",
        ),
        (
            Model::SensorChess,
            "e2e4 f7f5 e4f5 g7g6 f5g6 h7h6 d2d4 h8h7 g6h7 e7e5",
            "h7g8q",
        ),
    ] {
        let set = roms::load(model.set());
        let m = last_move(&mut SciSys::new(model, &set, levels(model)[0]), true, game);
        assert_eq!(uci(m), last, "{model:?}");
    }
}

/// A check lights the king's square for two seconds, the board not read meanwhile: the
/// player's move is made once it is dark (#141; the game of a probe at level 4, the machine
/// Black).
#[test]
#[ignore = "needs the ROMs"]
fn the_players_move_after_a_check_is_seen() {
    let set = roms::load(Model::SensorChess.set());
    let (_, moves) = game(&mut SciSys::new(Model::SensorChess, &set, "4"), false, 14);
    assert_eq!(
        moves.join(" "),
        "a2a3 e7e5 e2e4 g8f6 f2f4 e5f4 b1c3 d7d5 c3b1 f6e4 h2h3 d8h4 e1e2 e4g3"
    );
}
