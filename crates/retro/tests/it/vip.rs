//! Kittinger's VIP and Super VIP.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{Find, engine_at, game, takeback};
use crate::support::roms;
use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::novag::vip::{Key, Machine, Model};
use shakmaty::{Chess, Move, Position};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first, as
/// numbers: `FT 2`, `FT 3`, `FT 5`, `FT 6`, `FT 8`, `SD 1` to `SD 5`, `TR 5`.
const LEVELS: [(&str, u8); 11] = [
    ("FT 2", 10),
    ("FT 3", 11),
    ("FT 5", 13),
    ("FT 6", 14),
    ("FT 8", 16),
    ("SD 1", 17),
    ("SD 2", 18),
    ("SD 3", 19),
    ("SD 4", 20),
    ("SD 5", 21),
    ("TR 5", 5),
];

/// The machine on `white`'s side at `level` against a player who plays the `shift`-th legal
/// move in UCI order (times the ply) promotes with `promotion` within 44 plies; a move after.
fn promotes(model: Model, level: &str, white: bool, shift: usize, promotion: &str) {
    let set = roms::load(model.set());
    let mut machine = engine_at(&set, level);
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    let mut promoted = false;
    for ply in 0..44 {
        if position.is_game_over() {
            break;
        }
        let ours = (ply % 2 == 0) == white;
        let m = if ours {
            machine
                .find(&position, &history)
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

/// The VIP's own promotion, its piece asked with Verify (Ronco's interface): a7a8, a queen.
#[test]
#[ignore = "needs the ROMs"]
fn the_vips_promotion_is_verified() {
    promotes(Model::Vip, "FT 2", true, 11, "a7a8q");
}

/// The Super VIP's own promotion, its piece shown on the LCD after the move: it takes the
/// queen on d8 and makes a rook.
#[test]
#[ignore = "needs the ROMs"]
fn the_super_vips_underpromotion_is_read() {
    promotes(Model::SuperVip, "FT 2", true, 23, "c7d8r");
}

/// Every model plays both sides, at its quickest level (5 s a move).
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_both_sides() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let (_, moves) = game(&mut engine_at(&set, LEVELS[0].0), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut engine_at(&set, LEVELS[0].0), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: Level then shows it (`Ft 2`).
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut fresh = Machine::new(model, &set);
        fresh.run(1.0, &NEVER).expect("runs");
        for (name, n) in LEVELS {
            let mut m = fresh.clone();
            m.set_level(n, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Level, 0.6, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            assert_eq!(m.shown_level(), Ok(Some(n)), "{model:?} {name}");
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Vip, Model::SuperVip] {
        let set = roms::load(model.set());
        let mut machine = engine_at(&set, LEVELS[0].0);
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
