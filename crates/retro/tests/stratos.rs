//! Saitek's Stratos family (Stratos, Turbo King, Simultano, 2150, Corona) with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::rom;
use femtochess_retro::stratos::{Key, Machine, Model, Stratos};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position, Square};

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

fn game(machine: &mut Stratos, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

#[test]
#[ignore]
fn explore_game() {
    let want = std::env::var("MODEL").unwrap_or_default();
    let model = Model::ALL
        .into_iter()
        .find(|m| m.set() == want)
        .unwrap_or(Model::Stratos);
    let set = set_of(model).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let stop = move || std::time::Instant::now() > deadline;
    let mut machine = Stratos::new(model, &set, "a3");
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

#[test]
#[ignore]
fn boot() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            continue;
        };
        let mut m = Machine::new(model, &set);
        let mut seen = String::new();
        for _ in 0..60 {
            m.leds();
            m.run(0.25, &NEVER).unwrap();
            let l = m.leds();
            seen.push(if (l.ranks() | l.files() | l.squares()).any() {
                '*'
            } else {
                '.'
            });
        }
        eprintln!("{model:?} {seen}");
    }
}

#[test]
#[ignore]
fn explore() {
    let want = std::env::var("MODEL").unwrap_or_default();
    let model = Model::ALL
        .into_iter()
        .find(|m| m.set() == want)
        .unwrap_or(Model::Stratos);
    let Some(set) = set_of(model) else {
        return;
    };
    let mut m = Machine::new(model, &set);
    m.run(10.0, &NEVER).unwrap();
    m.press(Key::NewGame, 1.0, &NEVER).unwrap();
    m.run(1.0, &NEVER).unwrap();
    m.press(Key::Level, 0.5, &NEVER).unwrap();
    m.run(0.5, &NEVER).unwrap();
    for key in [Key::Plus, Key::Plus, Key::Tab, Key::Minus] {
        m.leds();
        m.run(0.5, &NEVER).unwrap();
        let l = m.leds();
        eprintln!(
            "shown {:?} ranks {:x} files {:x}",
            l.square(),
            l.ranks().0,
            l.files().0
        );
        m.press(key, 0.5, &NEVER).unwrap();
    }
    m.leds();
    m.run(0.5, &NEVER).unwrap();
    let l = m.leds();
    eprintln!(
        "shown {:?} ranks {:x} files {:x}",
        l.square(),
        l.ranks().0,
        l.files().0
    );
    m.press(Key::Normal, 1.0, &NEVER).unwrap();
    m.press(Key::Level, 0.5, &NEVER).unwrap();
    for _ in 0..4 {
        m.leds();
        m.run(0.25, &NEVER).unwrap();
        let l = m.leds();
        eprintln!("level: {:?} {:?}", l.square(), l.squares());
    }
    m.press(Key::Normal, 1.0, &NEVER).unwrap();
    m.press_square(Square::A2, 1.0, &NEVER).unwrap();
    m.run(0.5, &NEVER).unwrap();
    m.press_square(Square::A3, 1.0, &NEVER).unwrap();
    for i in 0..40 {
        m.leds();
        m.run(0.25, &NEVER).unwrap();
        let l = m.leds();
        eprintln!(
            "{i}: ranks {:x} files {:x} sq {:?}",
            l.ranks().0,
            l.files().0,
            l.square()
        );
    }
}

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): squares of the board,
/// quickest first.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Cc2150 => &["a3", "a4", "a5", "a6", "a7", "a8"],
        Model::Corona2 | Model::Corona | Model::CoronaB => {
            &["a3", "b6", "a5", "a6", "a8", "c1", "c3", "c4", "c6", "g1"]
        }
        _ => &["a3", "b6", "a5", "a6", "a8", "c1", "c3", "c6", "b2"],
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
        let (_, moves) = game(&mut Stratos::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Stratos::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}
