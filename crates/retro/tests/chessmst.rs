//! The Chess-Master and Chess-Master Diamond with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say
//! so and pass.

use femtochess_retro::chessmst::{ChessMaster, Key, Machine, Model};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position, Role};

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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first (the
/// analysis levels left out).
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Diamond => &["1", "2", "3", "4", "5", "6", "7", "8"],
        _ => &["0", "1", "2", "3", "4", "5"],
    }
}

fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

/// The player's move: the first legal one in UCI order, shifted by the ply; never an
/// underpromotion, which the Chess-Master cannot be given.
fn player_move(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position
        .legal_moves()
        .into_iter()
        .filter(|m| m.promotion().is_none_or(|r| r == Role::Queen))
        .collect();
    moves.sort_by_key(|m| uci(*m));
    moves[(ply * 5) % moves.len()]
}

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut ChessMaster, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        let (_, moves) = game(&mut ChessMaster::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut ChessMaster::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the Diamond's table is taken: its first digit shows it.
#[test]
fn every_level_is_taken() {
    let model = Model::Diamond;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let fresh = Machine::new(model, &set);
    for level in levels(model) {
        let mut m = fresh.clone();
        m.run(1.0, &NEVER).expect("runs");
        assert!(m.set_level(level, &NEVER).expect("runs"), "{level}");
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::ChessMaster, Model::Diamond] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = ChessMaster::new(model, &set, levels(model)[0]);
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
        machine.run(1.0, &NEVER).expect("runs");
        machine.set_level("5", &NEVER).expect("runs");
        let start = std::time::Instant::now();
        // The machine plays White, thinking.
        let key = if model == Model::Diamond {
            Key::Enter
        } else {
            Key::Color
        };
        machine.press(key, 1.0, &NEVER).expect("runs");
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
    for model in [Model::ChessMaster, Model::Diamond] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = ChessMaster::new(model, &set, levels(model)[0]);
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
fn replay(machine: &mut ChessMaster, moves: &str) -> (Chess, Vec<Chess>) {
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

/// The Diamond's own promotion, its piece read on the first digit, the pawn swapped for it with
/// Enter (Ronco's interface): the pawn takes on h1 and becomes a queen; the game goes on.
#[test]
fn the_machines_promotion_is_read() {
    let model = Model::Diamond;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut machine = ChessMaster::new(model, &set, "1");
    let (mut position, mut history) =
        replay(&mut machine, "a2a3 d7d5 e2e4 d5e4 f2f4 e4f3 c2c3 f3g2 d2d4");
    let promotion = machine
        .find(&position, &history, &NEVER)
        .expect("the machine's promotion");
    assert_eq!(uci(promotion), "g2h1q");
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

/// The Chess-Master does not show its level: the quicker levels answer sooner (Randy's 0 to 3:
/// 5, 12, 23 and 70 s a move), out of the book after 1. h3.
#[test]
fn the_chess_masters_levels_are_taken() {
    use shakmaty::Square;
    let model = Model::ChessMaster;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut times = Vec::new();
    for level in ["0", "1", "2", "3"] {
        let mut m = Machine::new(model, &set);
        m.run(1.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        assert!(m.set_level(level, &NEVER).expect("runs"));
        m.run(0.5, &NEVER).expect("runs");
        m.set_square(Square::H2, false, 1.0, &NEVER).expect("runs");
        m.set_square(Square::H3, true, 1.0, &NEVER).expect("runs");
        m.leds();
        let start = m.seconds();
        while m.seconds() - start < 900.0 {
            m.run(0.5, &NEVER).expect("runs");
            if !m.leds().is_empty() {
                break;
            }
        }
        eprintln!("level {level}: {:.1} s", m.seconds() - start);
        times.push(m.seconds() - start);
    }
    assert!(times.windows(2).all(|w| w[0] < w[1]), "{times:?}");
}
