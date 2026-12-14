//! Intelligent Games' Intelligent Chess with the user's ROM: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without it the tests say so
//! and pass.

use femtochess_retro::intchess::{IntelligentChess, Key, Machine, SET};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

fn set() -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    rom::load_set(&std::fs::read(dir.join(format!("{SET}.zip"))).ok()?, SET)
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

fn game(
    machine: &mut IntelligentChess,
    machine_white: bool,
    plies: usize,
) -> (Vec<Chess>, Vec<String>) {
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
const LEVELS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "8", "11", "12"];

/// It plays both sides, at its quickest level.
#[test]
fn the_machine_plays_games() {
    let Some(set) = set() else {
        eprintln!("no ROM for the Intelligent Chess: skipped");
        return;
    };
    let start = std::time::Instant::now();
    let (_, moves) = game(&mut IntelligentChess::new(&set, LEVELS[0]), false, 12);
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(&mut IntelligentChess::new(&set, LEVELS[0]), true, 8);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// Every level of Randy's table is taken: the display shows it (`L` and its number) before
/// Enter.
#[test]
fn every_level_is_taken() {
    let Some(set) = set() else {
        eprintln!("no ROM for the Intelligent Chess: skipped");
        return;
    };
    let mut fresh = Machine::new(&set);
    fresh.run(0.5, &NEVER).expect("runs");
    fresh.reset();
    fresh.run(0.5, &NEVER).expect("runs");
    fresh.press(Key::NewGame, 0.5, &NEVER).expect("runs");
    fresh.run(0.5, &NEVER).expect("runs");
    for level in LEVELS {
        let mut m = fresh.clone();
        let n = level.parse().expect("a number");
        assert!(m.set_level(n, &NEVER).expect("runs"), "level {level}");
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set() else {
        eprintln!("no ROM for the Intelligent Chess: skipped");
        return;
    };
    let mut machine = IntelligentChess::new(&set, LEVELS[0]);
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

/// The emulation's speed, in release mode: the machine thinking as White for 30 seconds of its
/// time (`cargo test --release --test intchess speed -- --ignored --nocapture`).
#[test]
#[ignore]
fn speed() {
    use femtochess_retro::follow::Hands;
    let Some(set) = set() else {
        eprintln!("no ROM: skipped");
        return;
    };
    let mut m = Machine::new(&set);
    m.run(0.5, &NEVER).expect("runs");
    m.reset();
    m.run(0.5, &NEVER).expect("runs");
    m.press(Key::NewGame, 0.5, &NEVER).expect("runs");
    m.run(0.5, &NEVER).expect("runs");
    m.go(&NEVER).expect("runs");
    let start = std::time::Instant::now();
    m.run(30.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    eprintln!("{:.0}× real time", 30.0 / host);
}

/// Plays the game `moves` (UCI) with the machine as White: its moves must be the game's, and
/// its next one is returned.
fn replay(machine: &mut IntelligentChess, moves: &str) -> Move {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let moves: Vec<&str> = moves.split_whitespace().collect();
    for (ply, &expected) in moves.iter().enumerate() {
        let m = if ply % 2 == 0 {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("the machine's move at ply {ply}"));
            assert_eq!(uci(m), expected, "ply {ply}");
            m
        } else {
            UciMove::from_ascii(expected.as_bytes())
                .expect("UCI")
                .to_move(&position)
                .expect("legal")
        };
        position.play_unchecked(m);
        history.push(position.clone());
    }
    machine
        .find(&position, &history, &NEVER)
        .expect("the machine's last move")
}

/// The machine's own promotion (always to a queen), read on its display.
#[test]
fn the_machines_promotion_is_followed() {
    let Some(set) = set() else {
        eprintln!("no ROM: skipped");
        return;
    };
    let game = "e2e4 c7c5 b1c3 c5c4 f1c4 a7a6 d2d4 e7e6 c1f4 d7d5 e4d5 f8c5 d4c5 g8f6 d5e6 f6g8 \
                e6f7 e8e7 d1d8 e7d8";
    let m = replay(&mut IntelligentChess::new(&set, LEVELS[0]), game);
    assert_eq!(uci(m), "f7f8q");
}
