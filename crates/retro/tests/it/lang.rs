//! The 68000 and 68020 Mephistos (Lang's Amsterdam, Dallas, Roma; Nitsche and Henne's Glasgow).

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{game, last_move, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::mephisto68k::{Machine, Mephisto68k, Model};

const MODELS: [Model; 10] = Model::ALL;

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), as typed after LEV.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        // Nitsche and Henne's program: one digit after LEV (9 analyses for ever).
        Model::Glasgow => &["1", "2", "3", "4", "5", "6"],
        Model::Roma | Model::Roma32 | Model::RomaG => &[
            "03",
            "04",
            "50 00:00:30",
            "50 00:01:00",
            "50 00:05:00",
            "32",
            "34",
            "35",
            "37",
            "52 40/01:30",
        ],
        _ => &[
            "1",
            "2",
            "3",
            "4",
            "8 00:05:00",
            "7 00:05:00",
            "7 00:10:00",
            "7 00:15:00",
            "7 00:30:00",
            "6",
        ],
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_games() {
    for model in MODELS {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut Mephisto68k::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Mephisto68k::new(model, &set, first), true, 6);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in MODELS {
        let set = roms::load(model.set());
        let fresh = Machine::new(model, &model.image(&set));
        for level in levels(model) {
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
            // Back to PLAy once the level is taken (a look may catch the display mid-refresh).
            let mut seen = Vec::new();
            for _ in 0..8 {
                m.run(0.1, &NEVER).expect("runs");
                seen.push(m.display_text());
            }
            eprintln!("{model:?} level {level:12} → {}", seen.join(" "));
            assert!(
                seen.iter().any(|d| d == "PLAy"),
                "{model:?} level {level}: {seen:?}"
            );
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::Amsterdam.set());
    let mut machine = Mephisto68k::new(Model::Amsterdam, &set, "1");
    takeback(&mut machine);
}

/// The machine's own underpromotion, read on its display after INFO 1 (`Pr S`), as Ronco's
/// interface reads it: a knight taking on c8 with check, never a queen.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_underpromotion_is_read() {
    let set = roms::load(Model::Amsterdam.set());
    let game = "e2e4 d7d5 e4d5 g8f6 f1b5 b8d7 b1c3 b7b6 b5c6 a7a6 c6a8 f6g4 d1g4 h7h6 a8c6 a6a5 \
                d2d3 h8g8 c1h6 e7e6 d5e6 d8h4 e6d7 e8e7";
    let last = last_move(
        &mut Mephisto68k::new(Model::Amsterdam, &set, "1"),
        true,
        game,
    );
    assert_eq!(uci(last), "d7c8n");
}
