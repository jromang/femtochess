//! SciSys's President Chess and Sensor Chess with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so
//! and pass.

use femtochess_retro::rom;
use femtochess_retro::scisys::{Machine, Model, SciSys};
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

fn game(machine: &mut SciSys, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
fn levels(_model: Model) -> &'static [&'static str] {
    &["1", "2", "3", "4", "5", "6"]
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
        let (_, moves) = game(&mut SciSys::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut SciSys::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of Randy's table is taken: its LED on the h file lit.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.run(model.waking(), &NEVER).expect("runs");
        for level in levels(model) {
            let mut m = fresh.clone();
            let n = level.parse().expect("a number");
            assert!(
                m.set_level(n, &NEVER).expect("runs"),
                "{model:?} level {level}"
            );
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let model = Model::PresidentChess;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut machine = SciSys::new(model, &set, levels(model)[0]);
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
/// time (`cargo test --release --test scisys speed -- --ignored --nocapture`).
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
        m.run(model.waking(), &NEVER).expect("runs");
        m.go(&NEVER).expect("runs");
        let start = std::time::Instant::now();
        m.run(30.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!("{model:?}: {:.0}× real time", 30.0 / host);
    }
}

/// Plays the game `moves` (UCI) with the machine as White: its moves must be the game's, and
/// its next one is returned.
fn replay(machine: &mut SciSys, moves: &str) -> Move {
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

/// The machine's own promotion, read on its status LEDs or its keys' LEDs.
#[test]
fn the_machines_promotion_is_read() {
    for (model, game, last) in [
        (
            Model::PresidentChess,
            "d2d4 e7e5 d4e5 g8f6 e5f6 f8e7 f6e7 h8f8",
            "e7d8q",
        ),
        (
            Model::SensorChess,
            "e2e4 f7f5 e4f5 g7g6 f5g6 h7h6 d2d4 h8h7 g6h7 e7e5",
            "h7g8q",
        ),
    ] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let m = replay(&mut SciSys::new(model, &set, levels(model)[0]), game);
        assert_eq!(uci(m), last, "{model:?}");
    }
}

/// A check lights the king's square for two seconds, the board not read meanwhile: the
/// player's move is made once it is dark (#141; the game of a probe at level 4, the machine
/// Black).
#[test]
fn the_players_move_after_a_check_is_seen() {
    let Some(set) = set_of(Model::SensorChess) else {
        eprintln!("no ROM for SensorChess: skipped");
        return;
    };
    let (_, moves) = game(&mut SciSys::new(Model::SensorChess, &set, "4"), false, 14);
    assert_eq!(
        moves.join(" "),
        "a2a3 e7e5 e2e4 g8f6 f2f4 e5f4 b1c3 d7d5 c3b1 f6e4 h2h3 d8h4 e1e2 e4g3"
    );
}
