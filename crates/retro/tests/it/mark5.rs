//! SciSys's Mark V and Mark VI.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{game, last_move, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::mark5::{Key, Level, Machine, Mark5, Model};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): seconds a move, then a
/// tournament level, quickest first.
fn levels(_model: Model) -> &'static [&'static str] {
    &["5", "10", "30", "60", "180", "300", "600", "TOURN 40/90"]
}

/// Every model plays both sides, at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_games() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut Mark5::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Mark5::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of Randy's table is taken: the LCD shows its mode, the machine keeps its time a
/// move in its memory.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut fresh = Machine::new(model, &set);
        fresh.run(2.0, &NEVER).expect("runs");
        fresh.press(Key::NewGame, 0.5, &NEVER).expect("runs");
        fresh.run(0.5, &NEVER).expect("runs");
        fresh.press(Key::Yes, 0.5, &NEVER).expect("runs");
        fresh.run(0.5, &NEVER).expect("runs");
        for text in levels(model) {
            let level = Level::parse(text).expect("a level");
            let mut m = fresh.clone();
            m.set_level(&level, &NEVER).expect("runs");
            m.run(0.5, &NEVER).expect("runs");
            match text.parse::<u16>() {
                Ok(seconds) => {
                    assert_eq!(m.level_mode(), 1, "{model:?} level {text}");
                    assert_eq!(m.seconds_a_move(), seconds, "{model:?} level {text}");
                }
                Err(_) => assert_eq!(m.level_mode(), 4, "{model:?} level {text}"),
            }
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let model = Model::Mark5;
    let set = roms::load(model.set());
    let mut machine = Mark5::new(model, &set, levels(model)[0]);
    takeback(&mut machine);
}

/// The emulation's speed, in release mode: the machine thinking as White for 30 seconds of its
/// time (`cargo test --release --test mark5 speed -- --ignored --nocapture`).
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    use femtochess_retro::follow::Hands;
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut m = Machine::new(model, &set);
        m.run(2.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 0.5, &NEVER).expect("runs");
        m.run(0.5, &NEVER).expect("runs");
        m.press(Key::Yes, 0.5, &NEVER).expect("runs");
        m.run(0.5, &NEVER).expect("runs");
        m.go(&NEVER).expect("runs");
        let start = std::time::Instant::now();
        m.run(30.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!("{model:?}: {:.0}× real time", 30.0 / host);
    }
}

/// The machine's own promotion, read in the text the program writes for its LCD.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_read() {
    {
        let (model, game, last) = (
            Model::Mark6,
            "e2e4 f7f5 e4f5 g7g6 d2d4 e7e6 f5g6 f8c5 d4c5 d7d6 g6g7 b7b6",
            "g7h8q",
        );
        let set = roms::load(model.set());
        let m = last_move(&mut Mark5::new(model, &set, levels(model)[0]), true, game);
        assert_eq!(uci(m), last, "{model:?}");
    }
}
