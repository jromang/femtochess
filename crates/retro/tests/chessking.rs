//! I-Star's Chess King with the user's ROM: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without it the tests say so and pass.

use femtochess_retro::chessking::{ChessKing, Machine, Model};
use femtochess_retro::rom;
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
    let zip = std::fs::read(dir.join(format!("{}.zip", model.set()))).ok()?;
    rom::load_set(&zip, model.set())
}

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): under 5 and under 10
/// seconds a move.
const LEVELS: [&str; 2] = ["2", "3"];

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

fn game(machine: &mut ChessKing, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
    let Some(set) = set_of(Model::ChessKing) else {
        eprintln!("no ROM for the Chess King: skipped");
        return;
    };
    let start = std::time::Instant::now();
    let (_, moves) = game(
        &mut ChessKing::new(Model::ChessKing, &set, LEVELS[0]),
        false,
        12,
    );
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(
        &mut ChessKing::new(Model::ChessKing, &set, LEVELS[0]),
        true,
        8,
    );
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// The level set through the menu is the one in the program's memory (levels 1 to 3: Randy's
/// two and the first).
#[test]
fn every_level_is_taken() {
    let Some(set) = set_of(Model::ChessKing) else {
        eprintln!("no ROM for the Chess King: skipped");
        return;
    };
    let mut started = Machine::new(Model::ChessKing, &set);
    started.start_chess(&NEVER).expect("runs");
    assert_eq!(started.level(), 1);
    for level in ["1", "2", "3"] {
        let mut m = started.clone();
        m.set_level(level, &NEVER).expect("runs");
        m.run(0.5, &NEVER).expect("runs");
        eprintln!("level {level} → {}", m.level());
        assert_eq!(m.level().to_string(), level);
        // Back down from 3.
        if level == "3" {
            m.set_level("2", &NEVER).expect("runs");
            assert_eq!(m.level(), 2);
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set_of(Model::ChessKing) else {
        eprintln!("no ROM for the Chess King: skipped");
        return;
    };
    let mut machine = ChessKing::new(Model::ChessKing, &set, LEVELS[0]);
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
fn replay(machine: &mut ChessKing, machine_white: bool, moves: &str) -> Option<Move> {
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

/// The games below were found by playing the machine at level 2 against moves that give it
/// everything, or push the player's pawns, or castle, or offer en passant captures.
fn after(set: &[u8], machine_white: bool, game: &str) -> Option<String> {
    replay(
        &mut ChessKing::new(Model::ChessKing, set, "2"),
        machine_white,
        game,
    )
    .map(uci)
}

/// The machine's promotion (a queen: the program makes no other), and the player's (the
/// program's offer of a queen confirmed), the game going on.
#[test]
fn promotions() {
    let Some(set) = set_of(Model::ChessKing) else {
        eprintln!("no ROM for the Chess King: skipped");
        return;
    };
    let machine_promotes = "c2c3 h7h6 d2d4 h6h5 a2a4 f7f6 c1f4 b8a6 f4c1 g8h6 f2f4 a6b8 e1f2 \
                            h6g4 f2g3 g4h6 d1d3 h8g8 d3e4 a7a6 e4c2 h6f7 b2b3 a6a5 c1b2 g8h8 \
                            e2e3 a8a7 c2g6 h5h4 g3h3 a7a8 b2a3 h8g8 a3d6 c7d6 g6c2 g8h8 c2h7 \
                            h8h7 f1a6 b8a6 g2g4 a6c7 b3b4 a5b4 h3g2 b4b3 h2h3 h7h8 b1a3 a8a4 \
                            f4f5 h8g8 a1f1 a4a3 g2f2 a3a2 f2e1 a2a1 e1d2 a1f1 h1h2 f1g1 g4g5 \
                            g1g5 c3c4 g5f5 c4c5 d6d5 h2g2 b3b2 d2c2 g8h8 c2d2";
    assert_eq!(
        after(&set, false, machine_promotes).as_deref(),
        Some("b2b1q")
    );
    let player_promotes = "h2h4 h7h6 h4h5 b8a6 f2f3 g8f6 g2g4 a6c5 g4g5 f6h7 g5h6 g7h6 g1h3 \
                           h8g8 f3f4 a8b8 f4f5 h7f6 e2e4 c5e4 h3f2 e4g5 d2d4 g5h7 d4d5 h7g5 \
                           d5d6 g5h7 d6e7 d8e7 e1d2 e7d6 f2d3 f6e4 d2e3 e4g5 f5f6 h7f6 c2c4 \
                           d6e7 e3f4 g5e6 f4e3 g8g3 e3f2 g3g8 c4c5 f6e4 f2e2 e6d4 e2e1 a7a6 \
                           c5c6 d7c6 b2b4 a6a5 b4a5 g8h8 c1d2 e4d2 f1e2 d4e2 a5a6 d2b1 a6b7 \
                           c8b7 d3c1 b1c3 a2a4 c3d1 a4a5 d1c3 a5a6 e2c1 e1d2 b7c8 a6a7 b8b2 \
                           d2c1 b2b1 c1d2 b1h1 a7a8q";
    let next = after(&set, false, player_promotes);
    eprintln!("after the player's queen: {next:?}");
    assert!(next.is_some());
}

/// The player's castlings, told through the menu, on both sides and with both colours.
#[test]
fn castlings() {
    let Some(set) = set_of(Model::ChessKing) else {
        eprintln!("no ROM for the Chess King: skipped");
        return;
    };
    let games = [
        (
            false,
            "e2e4 h7h6 g1f3 a7a6 f1e2 a6a5 e1g1 a5a4 h2h3 g8f6 f3d4 f6e4 e2d3",
            "e4g5",
        ),
        (
            false,
            "d2d4 h7h6 b1c3 h6h5 c1f4 f7f6 d1d2 b8a6 e1c1 c7c6 f2f3 a6b4 g2g3 h8h7 c3a4",
            "b4a2",
        ),
        (
            true,
            "a2a3 d7d5 h2h3 b8c6 h3h4 c8f5 h4h5 d8d7 c2c3 e8c8 e2e4 g8f6 e4f5 e7e5",
            "h5h6",
        ),
    ];
    for (machine_white, game, next) in games {
        assert_eq!(
            after(&set, machine_white, game).as_deref(),
            Some(next),
            "{game}"
        );
    }
}

/// The program knows no en passant: after the player's capture the machine cannot follow.
#[test]
fn en_passant_cannot_be_told() {
    let Some(set) = set_of(Model::ChessKing) else {
        eprintln!("no ROM for the Chess King: skipped");
        return;
    };
    let game = "a2a3 f7f5 h2h3 h7h6 b1c3 g7g6 h3h4 e7e6 g1f3 d8e7 a3a4 d7d6 a1b1 c7c6 h4h5 \
                b7b6 h5g6 c8d7 h1g1 a7a6 b1a1 h6h5 g1h1 e6e5 a1b1 a8a7 h1g1 d6d5 b1a1 c6c5 \
                c3d5 b6b5 d5e7 d7c8 e7c8 a6a5 c8a7 b5a4 f3e5 h5h4 a1a4 f8e7 a4a5 f5f4 a5b5 \
                c5c4 b5b8 e7d8 e5c4 h4h3 g2g4 f4g3";
    assert_eq!(after(&set, true, game), None);
}

/// Machine seconds per host second while the machine thinks (`--release -- --nocapture`): the
/// stretches between the player's move and the machine's answer, at level 3.
#[test]
fn speed() {
    let Some(set) = set_of(Model::ChessKing) else {
        eprintln!("no ROM for the Chess King: skipped");
        return;
    };
    let mut machine = Machine::new(Model::ChessKing, &set);
    machine.start_chess(&NEVER).expect("runs");
    machine.set_level("3", &NEVER).expect("runs");
    let (mut thought, mut host) = (0.0, 0.0);
    for (from, to) in [
        (Square::E2, Square::E4),
        (Square::G1, Square::F3),
        (Square::B1, Square::C3),
    ] {
        machine.select(from, &NEVER).expect("runs");
        machine.select(to, &NEVER).expect("runs");
        let (moves, start, clock) = (
            machine.moves(),
            machine.seconds(),
            std::time::Instant::now(),
        );
        while machine.moves() == moves && machine.seconds() - start < 60.0 {
            machine.run(0.1, &NEVER).expect("runs");
        }
        thought += machine.seconds() - start;
        host += clock.elapsed().as_secs_f64();
        machine.run(1.0, &NEVER).expect("runs");
    }
    eprintln!(
        "{thought:.1} machine seconds of thought in {host:.3} s: {:.0}× real time",
        thought / host
    );
}
