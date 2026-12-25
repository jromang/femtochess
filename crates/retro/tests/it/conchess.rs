//! The Conchess modules.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{ends_and_plays_on, game, takeback};
use crate::support::roms;
use femtochess_retro::conchess::{Conchess, Level, Machine, Model};
use femtochess_retro::follow::Clocked;

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Standard | Model::StandardB => &["T1", "P2", "P3", "T3", "T4", "P4", "P5"],
        Model::Glasgow => &["T1", "T2", "T3", "T4", "T5"],
        _ => &["L2", "L3", "L4", "L5", "L6", "L7", "L8", "L10"],
    }
}

/// Every model plays both sides, at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_games() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut Conchess::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Conchess::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of Randy's table is taken: Level shows it afterwards (its digit's LED, flashing
/// for P, steady for T).
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut fresh = Machine::new(model, &set);
        fresh.run(1.0, &NEVER).expect("runs");
        for text in levels(model) {
            let level = Level::parse(text).expect("a level");
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            let shown = m.shown_level(&NEVER).expect("runs");
            assert_eq!(shown, Some(level), "{model:?} level {text}");
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Standard, Model::Amsterdam8] {
        let set = roms::load(model.set());
        let mut machine = Conchess::new(model, &set, levels(model)[0]);
        takeback(&mut machine);
    }
}

/// The emulation's speed, in release mode: the machine thinking as White for 30 seconds of its
/// time (`cargo test --release --test conchess speed -- --ignored --nocapture`).
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    use femtochess_retro::follow::Hands;
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut m = Machine::new(model, &set);
        m.run(1.0, &NEVER).expect("runs");
        m.go(&NEVER).expect("runs");
        let start = std::time::Instant::now();
        m.run(30.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!("{model:?}: {:.0}× real time", 30.0 / host);
    }
}

/// The machine's own promotion, read on its status LEDs.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_read() {
    for (model, game, last) in [
        (
            Model::Glasgow,
            "e2e4 f7f5 e4f5 g7g6 f1d3 e7e6 f5g6 f8a3 g6g7 a3f8 d1h5 e8e7",
            "g7h8q",
        ),
        (
            Model::Victoria,
            "g1f3 c7c6 d2d4 e7e5 d4e5 g8f6 e5f6 f8e7 f6e7 h8f8",
            "e7d8q",
        ),
    ] {
        let set = roms::load(model.set());
        let m = ends_and_plays_on(
            &mut Conchess::new(model, &set, levels(model)[0]),
            true,
            game,
        );
        assert_eq!(uci(m), last, "{model:?}");
    }
}

/// The machine waits for its own promotion's piece on its key before it goes on (#141): the
/// game of a probe at L6, the machine Black.
#[test]
#[ignore = "needs the ROMs"]
fn the_game_goes_on_after_the_machines_promotion() {
    let set = roms::load(Model::GlasgowPlus.set());
    let (_, moves) = game(
        &mut Conchess::new(Model::GlasgowPlus, &set, "L6"),
        false,
        20,
    );
    assert_eq!(
        moves.join(" "),
        "a2a3 e7e5 e2e4 g8f6 f2f4 e5f4 b1c3 d7d5 c3b1 d5e4 g2g3 f4g3 c2c4 f8d6 f1g2 g3h2 b1c3 \
         h2g1q e1e2 c8g4"
    );
}
