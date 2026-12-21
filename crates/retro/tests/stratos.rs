//! Saitek's Stratos family (Stratos, Turbo King, Simultano, 2150, Corona) with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so
//! and pass.

use femtochess_retro::rom;
use femtochess_retro::stratos::{Key, Machine, Model, Stratos, parse_level};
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): squares of the board,
/// quickest first.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Cc2150 => &["a3", "a4", "a5", "a6", "a7", "a8"],
        Model::Corona2 | Model::Corona2Dpp | Model::Corona | Model::CoronaB => {
            &["a3", "b6", "a5", "a6", "a8", "c1", "c3", "c4", "c6", "g1"]
        }
        _ => &["a3", "b6", "a5", "a6", "a8", "c1", "c3", "c6", "b2"],
    }
}

#[test]
fn dpp_profiles_share_only_the_second_rom_with_the_original() {
    for (set, original, magnets) in [
        ("coronax", Model::Corona2, true),
        ("tkingx", Model::TurboKing2, false),
    ] {
        let model = Model::of_set(set).expect("Saitek D++ profile");
        assert_eq!(model.magnets(), magnets);
        assert_eq!(model.clock(), 5_000_000);
        let files: Vec<_> = rom::set_files(set).collect();
        let base: Vec<_> = rom::set_files(original.set()).collect();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].name, model.name());
        assert_ne!(files[0].sha256, base[0].sha256);
        assert_eq!(files[1].sha256, base[1].sha256);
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

/// Every level of Randy's table is taken: Level shows its square (one rank and one file lit, or
/// the square's LED) once set.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut booted = Machine::new(model, &set);
        booted.run(25.0, &NEVER).expect("runs");
        booted.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        booted.run(1.0, &NEVER).expect("runs");
        for level in levels(model) {
            let square = parse_level(level).expect("a square");
            let mut m = booted.clone();
            assert!(
                m.set_level(square, &NEVER).expect("runs"),
                "{model:?} level {level}"
            );
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Stratos, Model::Corona2Dpp, Model::TurboKing2Dpp] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Stratos::new(model, &set, levels(model)[0]);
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

/// The emulation's speed, in release mode: the machine thinking as White for 30 seconds of its
/// time (`cargo test --release --test stratos speed -- --ignored --nocapture`).
#[test]
#[ignore]
fn speed() {
    use femtochess_retro::follow::Hands;
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut m = Machine::new(model, &set);
        m.run(25.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        m.go(&NEVER).expect("runs");
        let start = std::time::Instant::now();
        m.run(30.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!("{model:?}: {:.0}× real time", 30.0 / host);
    }
}

/// Checks the machine's moves in the supplied UCI game and returns its next move.
fn replay(machine: &mut Stratos, color: Color, moves: &str) -> Move {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let moves: Vec<&str> = moves.split_whitespace().collect();
    for (ply, &expected) in moves.iter().enumerate() {
        let m = if position.turn() == color {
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

#[test]
fn turbo_king_dpp_plays_a_different_second_move_at_a1() {
    for (model, expected) in [(Model::TurboKing2, "f8b4"), (Model::TurboKing2Dpp, "b8c6")] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Stratos::new(model, &set, "a1");
        let reply = replay(&mut machine, Color::Black, "b1a3 e7e5 d2d4");
        assert_eq!(uci(reply), expected, "{model:?}");
    }
}

/// The machine's own promotion, read on its keys' LEDs (the Simultano's on its LCD), as Ronco's interface reads it: the Simultano takes a rook.
#[test]
fn the_machines_promotion_is_read() {
    for (model, game, last) in [
        (
            Model::Stratos,
            "e2e4 f7f5 e4f5 g7g6 f1d3 e7e6 f5g6 f8a3 g6g7 a3f8 d1h5 e8e7",
            "g7h8q",
        ),
        // Found with `examples/promotion_search.rs` (tking white a3).
        (
            Model::TurboKing2,
            "c2c4 c7c5 g1f3 f7f5 d2d4 g7g5 c1g5 e7e6 g5d8 b8c6 d8c7 a7a6 d4d5 b7b6 d5c6 f8e7 \
             c6d7 e8f7",
            "d7c8q",
        ),
        // Found with `examples/promotion_search.rs` (simultano white a3): a rook.
        (
            Model::Simultano,
            "g1f3 e7e6 d2d4 f8a3 b1a3 h7h6 e2e4 e6e5 d4e5 g8e7 c1e3 e8f8 f1c4 f7f5 e5f6 e7d5 \
             f6g7 f8f7 d1d5 f7g6 d5f7 g6h7",
            "g7g8r",
        ),
        (
            Model::Cc2150,
            "d2d4 e7e5 d4e5 g8f6 e5f6 f8e7 f6e7 h8f8",
            "e7d8q",
        ),
        // Found with `examples/promotion_search.rs` (corona white a3).
        (
            Model::Corona2,
            "e2e4 b7b6 d2d4 d7d5 e4d5 a7a5 c1f4 c8d7 f1d3 d8c8 g1f3 b8c6 d5c6 g8f6 c6d7 e8d8",
            "d7c8q",
        ),
        // Found with `examples/promotion_search.rs` (coronaa white a3; no other piece than a
        // queen in 40 games).
        (
            Model::Corona,
            "e2e4 b7b6 d2d4 d7d5 e4d5 a7a5 d1f3 c8d7 f1d3 d8c8 c2c4 b8c6 d5c6 g8f6 c6d7 e8d8",
            "d7c8q",
        ),
    ] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let m = replay(
            &mut Stratos::new(model, &set, levels(model)[0]),
            Color::White,
            game,
        );
        assert_eq!(uci(m), last, "{model:?}");
    }
}
