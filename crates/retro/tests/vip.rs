//! Kittinger's VIP and Super VIP with the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's
//! card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::rom;
use femtochess_retro::vip::{Key, Machine, Model, Vip};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

fn set_of(model: Model) -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    let set = model.set();
    rom::load_set(&std::fs::read(dir.join(format!("{set}.zip"))).ok()?, set)
}

const NEVER: fn() -> bool = || false;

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

fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

/// The player's move: the first legal one in UCI order, shifted by the ply.
fn player_move(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    moves[(ply * 5) % moves.len()]
}

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut Vip, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for ply in 0..plies {
        if position.is_game_over() {
            break;
        }
        let m = if (position.turn() == Color::White) == machine_white {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("the machine's move after {}", moves.join(" ")));
            assert!(position.is_legal(m), "{}", uci(m));
            m
        } else {
            player_move(&position, ply)
        };
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
    (history, moves)
}

/// The machine on `white`'s side at `level` against a player who plays the `shift`-th legal
/// move in UCI order (times the ply) promotes with `promotion` within 44 plies; a move after.
fn promotes(model: Model, level: &str, white: bool, shift: usize, promotion: &str) {
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut machine = Vip::new(model, &set, level);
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

/// The VIP's own promotion, its piece asked with Verify (Ronco's interface): a7a8, a queen.
#[test]
fn the_vips_promotion_is_verified() {
    promotes(Model::Vip, "FT 2", true, 11, "a7a8q");
}

/// The Super VIP's own promotion, its piece shown on the LCD after the move: it takes the
/// queen on d8 and makes a rook.
#[test]
fn the_super_vips_underpromotion_is_read() {
    promotes(Model::SuperVip, "FT 2", true, 23, "c7d8r");
}

/// Every model plays both sides, at its quickest level (5 s a move).
#[test]
fn the_machines_play_both_sides() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let (_, moves) = game(&mut Vip::new(model, &set, LEVELS[0].0), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Vip::new(model, &set, LEVELS[0].0), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: Level then shows it (`Ft 2`).
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.run(1.0, &NEVER).expect("runs");
        for (name, n) in LEVELS {
            let mut m = fresh.clone();
            m.set_level(n, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Level, 0.6, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            assert_eq!(m.shown_level(), Some(n), "{model:?} {name}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Vip, Model::SuperVip] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Vip::new(model, &set, LEVELS[0].0);
        let (history, _) = game(&mut machine, false, 10);
        let mut back: Vec<Chess> = history[..history.len() - 4].to_vec();
        let mut position = back.last().expect("a position").clone();
        let other = position
            .legal_moves()
            .into_iter()
            .next_back()
            .expect("a move");
        position.play_unchecked(other);
        back.push(position.clone());
        let m = machine
            .find(&position, &back, &NEVER)
            .expect("a move after the takeback");
        assert!(position.is_legal(m));
    }
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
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
