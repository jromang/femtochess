//! Kittinger's Primo, Beluga, Supremo and Super Nova.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{game, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::primo::{Key, Machine, Model, Primo};
use shakmaty::{Chess, Move, Position};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first: the
/// same for every model.
const LEVELS: [&str; 11] = [
    "10", "11", "13", "14", "16", "17", "18", "19", "20", "21", "5",
];

/// Every level of the table is taken: Set Level then shows it (`LE10` on the Primo and the
/// Beluga, `Ft 2` on the others).
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut fresh = Machine::new(model, &set);
        fresh.run(1.0, &NEVER).expect("runs");
        for level in LEVELS {
            let n: u8 = level.parse().expect("a number");
            let mut m = fresh.clone();
            m.set_level(n, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Level, 0.5, &NEVER).expect("runs");
            m.run(0.5, &NEVER).expect("runs");
            assert_eq!(m.shown_level(), Some(n), "{model:?} {level}");
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Primo, Model::SuperNova] {
        let set = roms::load(model.set());
        let mut machine = Primo::new(model, &set, LEVELS[0]);
        takeback(&mut machine);
    }
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
#[ignore = "needs the ROMs"]
fn speed() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut machine = Machine::new(model, &set);
        let start = std::time::Instant::now();
        machine.run(1.0, &NEVER).expect("runs");
        machine.set_level(10, &NEVER).expect("runs");
        machine.press(Key::Go, 1.0, &NEVER).expect("runs");
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!(
            "{model:?}: {:.0} machine seconds in {host:.2} s: {:.1}× real time",
            machine.seconds(),
            machine.seconds() / host
        );
    }
}

/// The machine on `white`'s side at `level` against a player who plays the `shift`-th legal
/// move in UCI order (times the ply) promotes with `promotion` within 40 plies; a move after.
fn promotes(model: Model, level: &str, white: bool, shift: usize, promotion: &str) {
    let set = roms::load(model.set());
    let mut machine = Primo::new(model, &set, level);
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    let mut promoted = false;
    for ply in 0..40 {
        if position.is_game_over() {
            break;
        }
        let ours = (ply % 2 == 0) == white;
        let m = if ours {
            machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("{model:?}: the machine's move after {moves:?}"))
        } else {
            let mut legal: Vec<Move> = position.legal_moves().into_iter().collect();
            legal.sort_by_key(|m| uci(*m));
            legal[(ply * shift) % legal.len()]
        };
        assert!(position.is_legal(m));
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
        if promoted && ours {
            eprintln!("{model:?}: {}", moves.join(" "));
            return;
        }
        if ours && m.is_promotion() {
            assert_eq!(uci(m), promotion, "{model:?}: {}", moves.join(" "));
            promoted = true;
        }
    }
    assert!(promoted, "{model:?}: no promotion in {}", moves.join(" "));
}

/// The Primo's and the Beluga's own promotions, their piece asked with Verify once the pawn is
/// down (Ronco's interface).
#[test]
#[ignore = "needs the ROMs"]
fn the_primos_promotion_is_verified() {
    promotes(Model::Primo, "13", false, 5, "g2h1q");
    promotes(Model::Beluga, "10", false, 11, "g2h1q");
}

/// The Super Nova's and the Supremo's own promotions, their piece shown on the LCD.
#[test]
#[ignore = "needs the ROMs"]
fn the_super_novas_promotion_is_read() {
    promotes(Model::SuperNova, "10", true, 5, "d7c8q");
    promotes(Model::Supremo, "10", true, 7, "b7a8q");
}

/// Every model plays both sides, at its quickest level (5 s a move).
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_both_sides() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let (_, moves) = game(&mut Primo::new(model, &set, LEVELS[0]), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Primo::new(model, &set, LEVELS[0]), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}
