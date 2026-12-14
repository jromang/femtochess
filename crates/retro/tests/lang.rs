//! The 68000 and 68020 Mephistos (Lang's Amsterdam, Dallas, Roma; Nitsche and Henne's Glasgow)
//! with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::mephisto68k::{Machine, Mephisto68k, Model};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

const MODELS: [Model; 10] = Model::ALL;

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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), as typed after LEV.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        // Nitsche and Henne's program: one digit after LEV (9 analyses for ever).
        Model::Glasgow => &["1", "2", "3", "4", "5", "6"],
        Model::Roma | Model::Roma32 | Model::RomaG => &[
            "03",
            "04",
            "50 00:00:30",
            "50 00:01:00",
            "50 00:05:00",
            "32",
            "34",
            "35",
            "37",
            "52 40/01:30",
        ],
        _ => &[
            "1",
            "2",
            "3",
            "4",
            "8 00:05:00",
            "7 00:05:00",
            "7 00:10:00",
            "7 00:15:00",
            "7 00:30:00",
            "6",
        ],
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

fn game(machine: &mut Mephisto68k, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
    for model in MODELS {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut Mephisto68k::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Mephisto68k::new(model, &set, first), true, 6);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

#[test]
fn every_level_is_taken() {
    for model in MODELS {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &model.image(&set));
        for level in levels(model) {
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
            // Back to PLAy once the level is taken (a look may catch the display mid-refresh).
            let mut seen = Vec::new();
            for _ in 0..8 {
                m.run(0.1, &NEVER).expect("runs");
                seen.push(m.display_text());
            }
            eprintln!("{model:?} level {level:12} → {}", seen.join(" "));
            assert!(
                seen.iter().any(|d| d == "PLAy"),
                "{model:?} level {level}: {seen:?}"
            );
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set_of(Model::Amsterdam) else {
        eprintln!("no ROM for Amsterdam: skipped");
        return;
    };
    let mut machine = Mephisto68k::new(Model::Amsterdam, &set, "1");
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

/// Plays the game `moves` (UCI) with the machine as White: its moves must be the game's, and
/// its last one is returned.
fn replay(machine: &mut Mephisto68k, moves: &str) -> Move {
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

/// The machine's own underpromotion, read on its display after INFO 1 (`Pr S`), as Ronco's
/// interface reads it: a knight taking on c8 with check, never a queen.
#[test]
fn the_machines_underpromotion_is_read() {
    let Some(set) = set_of(Model::Amsterdam) else {
        eprintln!("no ROM for Amsterdam: skipped");
        return;
    };
    let game = "e2e4 d7d5 e4d5 g8f6 f1b5 b8d7 b1c3 b7b6 b5c6 a7a6 c6a8 f6g4 d1g4 h7h6 a8c6 a6a5 \
                d2d3 h8g8 c1h6 e7e6 d5e6 d8h4 e6d7 e8e7";
    let last = replay(&mut Mephisto68k::new(Model::Amsterdam, &set, "1"), game);
    assert_eq!(uci(last), "d7c8n");
}
