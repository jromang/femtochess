//! SciSys's President Chess and Sensor Chess with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so
//! and pass.

use femtochess_retro::rom;
use femtochess_retro::scisys::{Machine, Model, SciSys};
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

fn game(machine: &mut SciSys, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(_model: Model) -> &'static [&'static str] {
    &["1", "2", "3", "4", "5", "6"]
}

#[test]
#[ignore]
fn explore_game() {
    let want = std::env::var("MODEL").unwrap_or_default();
    let model = Model::of_set(&want).unwrap_or(Model::PresidentChess);
    let set = set_of(model).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let stop = move || std::time::Instant::now() > deadline;
    let mut machine = SciSys::new(model, &set, levels(model)[0]);
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let white = std::env::var("WHITE").is_ok();
    for ply in 0..12 {
        let m = if (position.turn() == Color::White) == white {
            let Some(m) = machine.find(&position, &history, &stop) else {
                eprintln!("no move at ply {ply}");
                return;
            };
            m
        } else {
            player_move(&position, ply)
        };
        eprintln!("{ply}: {}", uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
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
        let (_, moves) = game(&mut SciSys::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut SciSys::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of Randy's table is taken: its LED on the h file lit.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        for level in levels(model) {
            let mut m = Machine::new(model, &set);
            m.run(1.0, &NEVER).expect("runs");
            let n = level.parse().expect("a number");
            assert!(
                m.set_level(n, &NEVER).expect("runs"),
                "{model:?} level {level}"
            );
        }
    }
}
