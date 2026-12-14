//! Novag's Chess Robot Adversary with the user's ROM: `$FEMTOCHESS_ROMS`, else the simulator's
//! card (`~/.local/share/femtochess/sd/engines/retro`). Without it the tests say so and pass.

use femtochess_retro::robotadv::{Key, Machine, Model, RobotAdversary};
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
    let set = model.set();
    rom::load_set(&std::fs::read(dir.join(format!("{set}.zip"))).ok()?, set)
}

const NEVER: fn() -> bool = || false;

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(_model: Model) -> &'static [&'static str] {
    &["1", "2", "3", "6", "4", "5"]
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

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(
    machine: &mut RobotAdversary,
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

/// Every machine plays both sides, at its quickest level.
#[test]
fn the_machines_play_both_sides() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut RobotAdversary::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut RobotAdversary::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: written in the program's memory, it stays there; and
/// the quicker levels answer sooner (1: 5 s, 2: 10 s, 3: a minute a move).
#[test]
fn every_level_is_taken() {
    use shakmaty::{Piece, Square};
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &set);
        let mut times = Vec::new();
        for level in levels(model) {
            let n: u8 = level.parse().expect("a number");
            let mut m = fresh.clone();
            m.settle(30.0, &NEVER).expect("runs");
            m.set_level(n);
            m.run(0.5, &NEVER).expect("runs");
            // 1. h3, out of the book: the time until the arm takes a piece.
            let pawn = Piece::from_char('P');
            m.set_square(Square::H2, None, 0.5, &NEVER).expect("runs");
            m.set_square(Square::H3, pawn, 0.5, &NEVER).expect("runs");
            assert_eq!(m.level(), n, "{model:?} {level}");
            if n <= 3 {
                let start = m.seconds();
                let before = m.board();
                while m.board() == before && m.seconds() - start < 600.0 {
                    m.run(0.5, &NEVER).expect("runs");
                }
                eprintln!("{model:?} level {level}: {:.1} s", m.seconds() - start);
                times.push(m.seconds() - start);
            }
        }
        assert!(times.windows(2).all(|w| w[0] < w[1]), "{times:?}");
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = RobotAdversary::new(model, &set, levels(model)[0]);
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

/// The machine's speed: machine seconds per host second, thinking at a long level.
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        machine.settle(30.0, &NEVER).expect("runs");
        machine.set_level(6);
        let start = std::time::Instant::now();
        // The machine plays White, thinking.
        machine.press(Key::Go, 1.0, &NEVER).expect("runs");
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!(
            "{model:?}: 61 machine seconds in {host:.2} s: {:.1}× real time",
            61.0 / host
        );
    }
}
