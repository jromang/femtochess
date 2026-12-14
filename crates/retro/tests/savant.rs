//! Novag's Savant and Savant II with the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's
//! card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::rom;
use femtochess_retro::savant::{Key, Machine, Model, Savant};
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
    &["0", "2", "3", "6", "4", "5"]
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
fn game(machine: &mut Savant, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        let (_, moves) = game(&mut Savant::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Savant::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: the LEDs show it after Level.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &set);
        for level in levels(model) {
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            assert!(
                m.set_level(level, &NEVER).expect("runs"),
                "{model:?} {level}"
            );
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Savant::new(model, &set, levels(model)[0]);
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
        machine.set_level("6", &NEVER).expect("runs");
        let start = std::time::Instant::now();
        // The machine plays White, thinking.
        machine.press(Key::ChangeColor, 1.0, &NEVER).expect("runs");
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
    for model in [Model::Savant] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Savant::new(model, &set, levels(model)[0]);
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
fn replay(machine: &mut Savant, moves: &str) -> (Chess, Vec<Chess>) {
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

/// The Savant's own promotion, read on the LCD's drawing of the square (Ronco's interface): the
/// pawn runs to f1 and becomes a queen; the game goes on.
#[test]
fn the_machines_promotion_is_read() {
    let model = Model::Savant;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut machine = Savant::new(model, &set, "0");
    let (mut position, mut history) = replay(
        &mut machine,
        "b2b3 e7e5 e2e4 g8f6 f1e2 f6e4 a2a3 f8c5 e2a6 e4f2 d1h5 f2h1 d2d4 c5d4 c2c3 d4f2 e1d1 \
         b8c6 h5h6 g7h6 a6b7 c8b7 c1g5 d8g5 b1d2 f2g1 d2f1 g5g2 h2h4 g2f1 d1c2 f1a1 a3a4 a1a2 \
         c2d3 a2b3 d3e4 b3a4 e4d3 a4h4 c3c4 h4d4 d3c2 d4c4 c2b1 e5e4 b1a1 e8e7 a1b1 f7f5 b1a1 \
         f5f4 a1b1 f4f3 b1a1 f3f2 a1b1",
    );
    let promotion = machine
        .find(&position, &history, &NEVER)
        .expect("the machine's promotion");
    assert_eq!(uci(promotion), "f2f1q");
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
