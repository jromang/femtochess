//! Energopribor's Debut-M with the user's ROM: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without it the tests say so and pass.

use femtochess_retro::debut::{Debut, Key, Machine, Model};
use femtochess_retro::rom;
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
    let zip = std::fs::read(dir.join(format!("{}.zip", model.set()))).ok()?;
    rom::load_set(&zip, model.set())
}

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): 40 moves in 3, 5, 10,
/// 15, 30, 45, 60, 90, 120, 150 minutes.
const LEVELS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];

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

fn game(machine: &mut Debut, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
fn the_machine_plays_games() {
    let Some(set) = set_of(Model::DebutM) else {
        eprintln!("no ROM for the Debut-M: skipped");
        return;
    };
    let start = std::time::Instant::now();
    let (_, moves) = game(&mut Debut::new(Model::DebutM, &set, LEVELS[0]), false, 12);
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(&mut Debut::new(Model::DebutM, &set, LEVELS[0]), true, 8);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// The level key shows the level in the last digit (`УР0n`).
#[test]
fn every_level_is_taken() {
    const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
    let Some(set) = set_of(Model::DebutM) else {
        eprintln!("no ROM for the Debut-M: skipped");
        return;
    };
    let fresh = Machine::new(Model::DebutM, &set);
    for level in LEVELS {
        let mut m = fresh.clone();
        m.run(1.0, &NEVER).expect("runs");
        m.set_level(level, &NEVER).expect("runs");
        m.press(Key::Level, 0.5, &NEVER).expect("runs");
        m.run(0.25, &NEVER).expect("runs");
        let shown = m.lcd();
        eprintln!("level {level} → {shown:02x?}");
        let n: usize = level.parse().expect("a number");
        assert_eq!(shown[3] & 0x7f, DIGITS[n], "level {level}");
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set_of(Model::DebutM) else {
        eprintln!("no ROM for the Debut-M: skipped");
        return;
    };
    let mut machine = Debut::new(Model::DebutM, &set, "0");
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

/// Plays `moves` (UCI) from the start, the machine on the side of `machine_white`; its moves
/// must be the game's. The machine's move after them, if it has one.
fn replay(machine: &mut Debut, machine_white: bool, moves: &str) -> Option<Move> {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for (ply, expected) in moves.split_whitespace().enumerate() {
        let m = if (position.turn() == Color::White) == machine_white {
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
    let m = machine.find(&position, &history, &NEVER)?;
    assert!(position.is_legal(m));
    Some(m)
}

/// The machine's own promotion (a queen: it shows no piece), and the player's (a queen: the
/// program asks for none), the game going on. Found by playing the machine at level 0.
#[test]
fn promotions() {
    let Some(set) = set_of(Model::DebutM) else {
        eprintln!("no ROM for the Debut-M: skipped");
        return;
    };
    let machine_promotes = "d2d4 e7e5 d4e5 g8f6 e5f6 f8e7 f6e7 g7g6";
    let m = replay(
        &mut Debut::new(Model::DebutM, &set, "0"),
        true,
        machine_promotes,
    );
    assert_eq!(m.map(uci).as_deref(), Some("e7d8q"));
    let player_promotes = "h2h4 d7d5 e2e4 d5e4 b2b3 e7e5 h4h5 f8c5 h5h6 c5f2 e1f2 d8d4 f2g3 \
                           d4a1 h6g7 c8g4 g7h8q g4d1 d2d4 a1b1 d4e5";
    assert!(
        replay(
            &mut Debut::new(Model::DebutM, &set, "0"),
            false,
            player_promotes
        )
        .is_some()
    );
    // An underpromotion cannot be told to the machine: it cannot follow the game.
    let player_underpromotes = "h2h4 d7d5 e2e4 d5e4 b2b3 e7e5 h4h5 f8c5 h5h6 c5f2 e1f2 d8d4 \
                                f2g3 d4a1 h6g7 c8g4 g7h8n";
    assert!(
        replay(
            &mut Debut::new(Model::DebutM, &set, "0"),
            false,
            player_underpromotes
        )
        .is_none()
    );
}

/// En passant captures, the machine's (it takes the pawn off itself) and the player's (the
/// taken pawn's square pressed), and castlings, the game going on.
#[test]
fn en_passant_and_castling() {
    let Some(set) = set_of(Model::DebutM) else {
        eprintln!("no ROM for the Debut-M: skipped");
        return;
    };
    let games = [
        // The machine takes en passant (f4e3).
        "h2h4 d7d5 h4h5 e7e5 h5h6 g8h6 g2g4 h6g4 f2f4 e5f4 b1c3 f8c5 e2e4 f4e3 d2d4",
        // The player takes en passant (d5e6); the machine castles long (e8c8).
        "d2d4 d7d5 e2e4 d5e4 d4d5 e7e5 d5e6 d8d1 e1d1 c8e6 c1e3 b8c6 d1e2 e8c8 e3g5",
        // The player castles (e1g1).
        "e2e4 c7c5 g1f3 d7d6 f1e2 e7e5 e1g1 g8f6 b1c3 b8c6 d2d3 c8e6 a2a4",
    ];
    for game in games {
        let m = replay(&mut Debut::new(Model::DebutM, &set, "0"), false, game);
        assert!(m.is_some(), "{game}");
    }
}

/// Machine seconds per host second while the machine thinks (`--release -- --nocapture`).
#[test]
fn speed() {
    let Some(set) = set_of(Model::DebutM) else {
        eprintln!("no ROM for the Debut-M: skipped");
        return;
    };
    let mut machine = Machine::new(Model::DebutM, &set);
    machine.run(1.0, &NEVER).expect("runs");
    machine.set_level("9", &NEVER).expect("runs");
    machine
        .press_square(shakmaty::Square::H2, 1.0, &NEVER)
        .expect("runs");
    machine
        .press_square(shakmaty::Square::H4, 1.0, &NEVER)
        .expect("runs");
    let (from, start) = (machine.seconds(), std::time::Instant::now());
    machine.run(60.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    eprintln!(
        "60 machine seconds in {host:.3} s: {:.0}× real time",
        (machine.seconds() - from) / host
    );
}
