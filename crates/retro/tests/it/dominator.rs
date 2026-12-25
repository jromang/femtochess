//! CXG's Sphinx Galaxy, Dominator and Commander.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{ends_and_plays_on, game, takeback};
use crate::support::roms;
use femtochess_retro::dominator::{Key, Machine, Model, Sphinx};
use femtochess_retro::follow::Clocked;
use shakmaty::{File, Rank, Square};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): the square pressed
/// after Level, quickest first.
fn levels(model: Model) -> [&'static str; 10] {
    if model == Model::GalaxyV103 {
        ["a2", "a3", "a4", "a6", "a8", "c1", "c2", "c3", "c4", "b1"]
    } else {
        ["a2", "a3", "a5", "a6", "a8", "d1", "d2", "d3", "d4", "c1"]
    }
}

/// Every model plays both sides, at its quickest level (5 s a move, 10 s on the Galaxy 1.03).
#[test]
#[ignore = "needs the ROMs"]
fn every_model_plays() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let quickest = levels(model)[0];
        let (_, moves) = game(&mut Sphinx::new(model, &set, quickest), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Sphinx::new(model, &set, quickest), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The square lit after Level: the level's.
fn shown_level(m: &mut Machine) -> Vec<Square> {
    m.leds();
    m.run(1.0, &NEVER).expect("runs");
    let leds = m.leds();
    let galaxy = m.model().galaxy();
    let mut lit = Vec::new();
    for r in 0..8usize {
        for f in 0..8usize {
            let on = if galaxy {
                leds.duty(f, 4) > 0.03 && leds.duty(r, 5) > 0.03
            } else {
                leds.duty(r, f) > 0.03
            };
            if on {
                lit.push(Square::from_coords(
                    File::new(f as u32),
                    Rank::new(r as u32),
                ));
            }
        }
    }
    lit
}

/// Every level of the table is taken: Level then lights its square.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let fresh = Machine::new(model, &set);
        for level in levels(model) {
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Level, 0.5, &NEVER).expect("runs");
            let shown = shown_level(&mut m);
            let square = Square::from_ascii(level.as_bytes()).expect("a square");
            assert_eq!(shown, [square], "{model:?} level {level}");
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Dominator, Model::Galaxy, Model::Commander] {
        let set = roms::load(model.set());
        let mut machine = Sphinx::new(model, &set, "a2");
        takeback(&mut machine);
    }
}

/// The machine's own promotion, its piece read on its status LEDs, the square pressed once
/// more (Ronco's interfaces); the game goes on.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_read() {
    let games = [
        // Found with `examples/promotion_search.rs` (sdtor white a1, seed 8).
        (
            Model::Dominator,
            "d2d4 b8a6 e2e4 f7f5 f1a6 g8f6 a6c4 a7a6 e4e5 f6g8 c4g8 a8a7 g8c4 d7d5 e5d6 c7c6 \
             d6e7 c8e6",
            "e7d8q",
        ),
        // Found with `examples/promotion_search.rs` (sgalaxy white a1, seed 4).
        (
            Model::Galaxy,
            "g1f3 c7c5 g2g3 c5c4 f1g2 d8b6 b1c3 b6a5 e2e4 a5a4 c3a4 d7d5 e4d5 g8f6 f3e5 c8d7 \
             a4c3 e7e6 d5e6 f8c5 g2b7 d7b5 b7a8 b8d7 e6d7 e8f8",
            "d7d8q",
        ),
        (
            Model::Commander,
            "c2c4 f7f6 d2d4 d7d6 e2e4 c8d7 g1f3 f6f5 f1d3 d7c6 d4d5 c6b5 c4b5 c7c6 b5c6 d8c8 \
             c6b7 a7a5",
            "b7c8q",
        ),
    ];
    for (model, game, promotion) in games {
        let set = roms::load(model.set());
        let last = ends_and_plays_on(&mut Sphinx::new(model, &set, "a1"), true, game);
        assert_eq!(uci(last), promotion, "{model:?}");
    }
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
#[ignore = "needs the ROMs"]
fn speed() {
    for model in [Model::Dominator, Model::Galaxy, Model::Commander] {
        let set = roms::load(model.set());
        let mut machine = Machine::new(model, &set);
        let start = std::time::Instant::now();
        machine.run(1.0, &NEVER).expect("runs");
        machine.press(Key::Move, 0.5, &NEVER).expect("runs");
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!(
            "{model:?}: {:.0} machine seconds in {host:.2} s: {:.1}× real time",
            machine.seconds(),
            machine.seconds() / host
        );
    }
}
