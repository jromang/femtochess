//! SciSys's Super System III and IV with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so
//! and pass.

use femtochess_retro::rom;
use femtochess_retro::ssystem3::{Key, Machine, Model, SuperSystem};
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

fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

/// The player's move: the first legal one in UCI order, shifted by the ply.
fn player_move(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    moves[(ply * 5) % moves.len()]
}

const NEVER: fn() -> bool = || false;

fn game(machine: &mut SuperSystem, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): hours, minutes and
/// seconds a move, quickest first.
fn levels(_model: Model) -> &'static [&'static str] {
    &[
        "000005", "000010", "000030", "000100", "000300", "000500", "001000",
    ]
}

/// Every model plays both sides, at its quickest level.
#[test]
fn the_machines_play_games() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut SuperSystem::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut SuperSystem::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of Randy's table is taken: the machine keeps it in its memory.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.run(2.5, &NEVER).expect("runs");
        fresh.press(Key::NewGame, 0.5, &NEVER).expect("runs");
        fresh.run(0.5, &NEVER).expect("runs");
        for level in levels(model) {
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            let bcd = |i: usize| {
                let d = level.as_bytes();
                (d[i] - b'0') << 4 | (d[i + 1] - b'0')
            };
            assert_eq!(
                m.level_bcd(),
                [bcd(0), bcd(2), bcd(4)],
                "{model:?} level {level}"
            );
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let model = Model::SuperSystem3;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut machine = SuperSystem::new(model, &set, levels(model)[0]);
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
