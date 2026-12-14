//! SciSys's Superstar 28K and Turbostar 432 with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so
//! and pass.

use femtochess_retro::rom;
use femtochess_retro::superstar::{Key, Machine, Model, Superstar, parse_level};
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

fn game(machine: &mut Superstar, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): squares of the board,
/// quickest first.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Superstar28k => &["a1", "b7", "a2", "a3", "a6", "a7", "b6", "b4", "b2"],
        _ => &["a1", "b7", "a3", "a4", "a7", "c1", "c2", "c3", "c4", "b3"],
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
        let (_, moves) = game(&mut Superstar::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Superstar::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of Randy's table is taken: Level shows its square afterwards.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut booted = Machine::new(model, &set);
        booted.run(10.0, &NEVER).expect("runs");
        booted.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        booted.run(1.0, &NEVER).expect("runs");
        for level in levels(model) {
            let square = parse_level(level).expect("a square");
            let mut m = booted.clone();
            m.set_level(square, &NEVER).expect("runs");
            let shown = m.shown_level(&NEVER).expect("runs");
            assert_eq!(shown, Some(square), "{model:?} level {level}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let model = Model::Turbostar432;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut machine = Superstar::new(model, &set, levels(model)[0]);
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
