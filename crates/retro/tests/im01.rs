//! Svetlana's Elektronika IM-01, IM-01T and IM-05 with the user's ROMs: `$FEMTOCHESS_ROMS`,
//! else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the
//! tests say so and pass.

use femtochess_retro::im01::{Im01, Key, Machine, Model};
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0).
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Im01 => &["1", "2", "3"],
        Model::Im01t => &["1", "2", "3", "4", "5", "6", "7"],
        Model::Im05 => &["1", "2", "3", "4", "5", "6"],
    }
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

fn game(machine: &mut Im01, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
fn the_machines_play_games() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut Im01::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Im01::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The level shown in the display's last digit: on the IM-01 and IM-01T while the level key is
/// held, on the IM-05 once it is set.
#[test]
fn every_level_is_taken() {
    const DIGITS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &set);
        for level in levels(model) {
            let mut m = fresh.clone();
            m.run(2.0, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
            if model != Model::Im05 {
                m.hold(Key::Level, true);
            }
            m.run(0.5, &NEVER).expect("runs");
            m.display();
            m.run(0.25, &NEVER).expect("runs");
            let shown = m.display();
            m.hold(Key::Level, false);
            let n: usize = level.parse().expect("a number");
            eprintln!("{model:?} level {level} → {shown:02x?}");
            assert_eq!(shown[0], DIGITS[n - 1], "{model:?} level {level}");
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
        let mut machine = Im01::new(model, &set, "1");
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

/// Plays `moves` (UCI) from the start, the machine on the side of `machine_white`; its moves
/// must be the game's. The machine's move after them.
fn replay(machine: &mut Im01, machine_white: bool, moves: &str) -> Move {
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
    machine
        .find(&position, &history, &NEVER)
        .expect("the machine's last move")
}

/// The machine's own promotion, read on its display (the file it comes from, the square, the
/// piece). The games were found by playing each machine at level 1 against moves that give it
/// everything.
#[test]
fn the_machines_promotion_is_read() {
    let games = [
        (
            Model::Im01,
            "e2e4 e7e5 f1d3 d7d5 d3b5 c7c6 c2c3 c6b5 d1c2 b8c6 d2d4 e5d4 c1d2 d5e4 e1d1 d4d3 \
             d2e1 c8g4 f2f3 d3c2 d1e2",
            "c2c1q",
        ),
        (
            Model::Im01t,
            "a2a3 e7e5 e2e3 d7d5 d2d4 b8c6 f2f4 e5f4 b1d2 f4e3 g1h3 c8h3 b2b3 e3d2 e1e2 h3g4 \
             e2d3 g4d1 a3a4",
            "d2c1q",
        ),
        (
            Model::Im05,
            "g1f3 d7d5 b2b4 e7e5 b4b5 f8d6 b5b6 a7b6 f3d4 e5d4 h2h4 b8c6 c2c3 c8g4 d2d3 g8f6 \
             g2g3 e8g8 f2f4 f8e8 b1d2 d4c3 d2c4 d5c4 d1d2 c3d2 e1d1",
            "d2c1q",
        ),
    ];
    for (model, game, promotion) in games {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let last = replay(&mut Im01::new(model, &set, "1"), false, game);
        assert_eq!(uci(last), promotion, "{model:?}");
    }
}

/// The player's underpromotion typed with the piece's key under the prefix (promotion) key:
/// the machine goes on with the game, a knight on h8.
#[test]
fn the_players_underpromotion_is_typed() {
    let game = "c2c3 e7e5 f2f3 d7d5 h2h4 b8c6 d1c2 f8c5 h4h5 c5g1 h5h6 f7f5 h6g7 c8e6 g7h8n \
                g1c5 h1g1 c5g1 e2e4";
    for model in [Model::Im01t, Model::Im05] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        // The IM-05 opens 1...d5 2.f3 e5 rather than 1...e5 2.f3 d5: the same position.
        let game = if model == Model::Im05 {
            game.replacen("e7e5 f2f3 d7d5", "d7d5 f2f3 e7e5", 1)
        } else {
            game.to_string()
        };
        let m = replay(&mut Im01::new(model, &set, "1"), false, &game);
        eprintln!("{model:?} after the knight: {}", uci(m));
    }
}

/// Machine seconds per host second while the machine thinks (`--release -- --nocapture`).
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        machine.run(2.0, &NEVER).expect("runs");
        machine.set_level("6", &NEVER).expect("runs");
        for key in [8, 2, 8, 4] {
            machine.press(Key::Digit(key), 0.5, &NEVER).expect("runs");
        }
        machine.press(Key::Enter, 0.5, &NEVER).expect("runs");
        let (from, start) = (machine.seconds(), std::time::Instant::now());
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!(
            "{model:?}: 60 machine seconds in {host:.3} s: {:.0}× real time",
            (machine.seconds() - from) / host
        );
    }
}
