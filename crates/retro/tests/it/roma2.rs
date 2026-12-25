//! The Roma II and Montreal, Lang's Roma program of 1987.

use crate::support::keyed::{NEVER, player_move, uci};
use crate::support::play::{game, last_move, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::roma2::{Machine, Model, Roma2};
use shakmaty::{Chess, Position};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first, as
/// typed after LEV.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Roma2 => &[
            "03",
            "04",
            "50 00:00:30",
            "50 00:01:00",
            "50 00:02:00",
            "32",
            "34",
            "35",
            "37",
            "40",
        ],
        Model::Montreal => &[
            "nor2", "nor3", "nor5", "nor6", "nor7", "bli2", "bli4", "bli5", "bli7", "tou0",
        ],
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_games() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut Roma2::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Roma2::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: the machine is back to its game (`PLAy`) once it is
/// typed.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let fresh = Machine::new(model, &model.image(&set));
        for level in levels(model) {
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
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
    let set = roms::load(Model::Roma2.set());
    let mut machine = Roma2::new(Model::Roma2, &set, "03");
    takeback(&mut machine);
}

/// The machine's own promotion, asked on its display after INFO 1 (`Pr d`), as Ronco's
/// interfaces ask it: its c-pawn eats its way to a8.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_read() {
    let set = roms::load(Model::Roma2.set());
    let game = "c2c4 d7d5 c4d5 c7c6 d5c6 g8f6 c6b7 e7e6";
    let last = last_move(&mut Roma2::new(Model::Roma2, &set, "03"), true, game);
    assert_eq!(uci(last), "b7a8q");
}

/// The machine's speed while it thinks, over its first moves as Black at its second level:
/// machine seconds and instructions per second of this computer.
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    use femtochess_retro::follow::Hands;
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut m = Machine::new(model, &model.image(&set));
        m.run(1.0, &NEVER).expect("runs");
        m.set_level(levels(model)[1], &NEVER).expect("runs");
        let mut position = Chess::default();
        let (mut host, mut machine, mut instructions) = (0.0, 0.0, 0);
        for ply in 0..16 {
            let mv = if ply % 2 == 0 {
                let mv = player_move(&position, ply);
                m.play(&position, mv, &NEVER).expect("runs");
                mv
            } else {
                let (seconds, count) = (m.seconds(), m.instructions());
                let start = std::time::Instant::now();
                let mv = m.answer(&position, &NEVER).expect("a move");
                host += start.elapsed().as_secs_f64();
                machine += m.seconds() - seconds;
                instructions += m.instructions() - count;
                mv
            };
            position.play_unchecked(mv);
        }
        eprintln!(
            "{model:?}: {:.1}× real time, {:.1} M instructions/s ({machine:.0} s of the machine)",
            machine / host,
            instructions as f64 / host / 1e6
        );
    }
}
