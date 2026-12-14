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

/// The player castles kingside, then moves the rook from f1: the machine, playing Black,
/// follows (its board has the rook where it went).
#[test]
fn the_players_castling_is_followed() {
    for model in [Model::RobotAdversary] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = RobotAdversary::new(model, &set, levels(model)[0]);
        let plan = [
            "e2e4", "g1f3", "f1c4", "f1e2", "f1d3", "f1b5", "e1g1", "f1e1",
        ];
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        let mut moves: Vec<String> = Vec::new();
        for ply in 0..16 {
            if position.is_game_over() || moves.iter().any(|m| m == "f1e1") {
                break;
            }
            let m = if position.turn() == Color::Black {
                let m = machine
                    .find(&position, &history, &NEVER)
                    .unwrap_or_else(|| {
                        panic!("{model:?}: the machine's move after {}", moves.join(" "))
                    });
                assert!(position.is_legal(m), "{}", uci(m));
                m
            } else {
                plan.iter()
                    .filter(|p| !moves.contains(&p.to_string()))
                    .find_map(|p| {
                        UciMove::from_ascii(p.as_bytes())
                            .ok()?
                            .to_move(&position)
                            .ok()
                    })
                    .unwrap_or_else(|| player_move(&position, ply))
            };
            moves.push(uci(m));
            position.play_unchecked(m);
            history.push(position.clone());
        }
        eprintln!("{model:?}: {}", moves.join(" "));
        assert!(moves.iter().any(|m| m == "e1g1"), "{model:?}: no castling");
        if moves.iter().any(|m| m == "f1e1") && !position.is_game_over() {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("{model:?}: no move after the rook's"));
            assert!(position.is_legal(m));
        }
    }
}

/// Plays the game `moves` (UCI) with the machine as Black: its moves must be the game's.
fn replay(machine: &mut RobotAdversary, moves: &str) -> (Chess, Vec<Chess>) {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for (ply, expected) in moves.split_whitespace().enumerate() {
        let m = if ply % 2 == 1 {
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
    (position, history)
}

/// The machine's own promotion, its arm leaving the pawn on e1, the piece asked with Verify and
/// read on the LEDs (Ronco's interface): the pawn becomes a queen; the game goes on.
#[test]
fn the_machines_promotion_is_read() {
    let model = Model::RobotAdversary;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut machine = RobotAdversary::new(model, &set, "1");
    let (mut position, mut history) = replay(
        &mut machine,
        "a2a4 g8f6 b1a3 b8c6 a4a5 c6a5 c2c3 e7e5 d1a4 a5c6 a4b5 f8e7 b5b7 c8b7 f2f4 e7a3 g2g3 \
         c6e7 g3g4 b7h1 h2h4 a3c5 a1a2 c5g1 a2a7 a8a7 h4h5 e5f4 e1d1 f6g4 e2e3 f4e3 h5h6 g7h6 \
         d1c2 e8g8 c2b3 a7a1 f1e2 a1c1 d2d4 f7f5 e2f3 h1f3 b3b4 c1c2 b4c5 c2b2 c5c4 e3e2 c4c5",
    );
    let promotion = machine
        .find(&position, &history, &NEVER)
        .expect("the machine's promotion");
    assert_eq!(uci(promotion), "e2e1q");
    position.play_unchecked(promotion);
    history.push(position.clone());
    let reply = position.legal_moves().into_iter().next().expect("a move");
    position.play_unchecked(reply);
    history.push(position.clone());
    if !position.is_game_over() {
        let next = machine
            .find(&position, &history, &NEVER)
            .expect("a move after the promotion");
        assert!(position.is_legal(next));
    }
}
