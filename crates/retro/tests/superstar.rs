//! SciSys's Superstar 28K and Turbostar 432 with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so
//! and pass.

use femtochess_retro::rom;
use femtochess_retro::superstar::{Key, Machine, Model, Superstar, parse_level};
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

fn game(machine: &mut Superstar, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        Model::Superstar28k => &["a1", "b7", "a2", "a3", "a6", "a7", "b6", "b4", "b2"],
        _ => &["a1", "b7", "a3", "a4", "a7", "c1", "c2", "c3", "c4", "b3"],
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
        let (_, moves) = game(&mut Superstar::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Superstar::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of Randy's table is taken: Level shows its square afterwards.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut booted = Machine::new(model, &set);
        booted.run(10.0, &NEVER).expect("runs");
        booted.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        booted.run(1.0, &NEVER).expect("runs");
        for level in levels(model) {
            let square = parse_level(level).expect("a square");
            let mut m = booted.clone();
            m.set_level(square, &NEVER).expect("runs");
            let shown = m.shown_level(&NEVER).expect("runs");
            assert_eq!(shown, Some(square), "{model:?} level {level}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let model = Model::Turbostar432;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut machine = Superstar::new(model, &set, levels(model)[0]);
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
/// time (`cargo test --release --test superstar speed -- --ignored --nocapture`).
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
        m.run(10.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        m.go(&NEVER).expect("runs");
        let start = std::time::Instant::now();
        m.run(30.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!("{model:?}: {:.0}× real time", 30.0 / host);
    }
}

/// Plays the game `moves` (UCI) with the machine as White, its moves the game's: its next one
/// is returned, once the game has gone on one more move after it.
fn replay(machine: &mut Superstar, moves: &str) -> Move {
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
    let last = machine
        .find(&position, &history, &NEVER)
        .expect("the machine's last move");
    // The game goes on (#141), unless the move ended it: a move of the player's, and the
    // machine's answer.
    position.play_unchecked(last);
    history.push(position.clone());
    if position.is_game_over() {
        return last;
    }
    let ours = player_move(&position, history.len());
    position.play_unchecked(ours);
    history.push(position.clone());
    let next = machine
        .find(&position, &history, &NEVER)
        .expect("the machine's move after its last one");
    assert!(position.is_legal(next), "{}", uci(next));
    last
}

/// The machine's own promotion, read on its status LEDs (a queen when they show none), after a check it announces.
#[test]
fn the_machines_promotion_is_read() {
    for (model, game, last) in [
        // Found with `examples/promotion_search.rs` (sstar28k white a1, seed 1).
        (
            Model::Superstar28k,
            "d2d4 g7g5 c1g5 f7f6 g5f4 e7e6 g1f3 f8h6 f4h6 d8e7 h6d2 b7b6 e2e4 f6f5 e4f5 e7h4 \
             f3h4 e8d8 f5e6 b8c6 e6d7 a7a6",
            "d7c8q",
        ),
        // Found with `examples/promotion_search.rs` (tstar432 white a1, seed 3).
        (
            Model::Turbostar432,
            "e2e4 h7h6 d2d4 g7g5 f1c4 c7c5 d4c5 d8c7 d1h5 e7e6 b2b4 f8d6 c1b2 b8c6 c5d6 c7b8 \
             b2h8 c6e7 d6e7 b8f4 b1d2 b7b5 c4b5 f4f6 h8f6 e6e5 b5c4 d7d6 h5f7 e8d7",
            "e7e8q",
        ),
    ] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let m = replay(&mut Superstar::new(model, &set, levels(model)[0]), game);
        assert_eq!(uci(m), last, "{model:?}");
    }
}

/// The machine waits for its own promotion's piece on its key before it goes on (#141): the
/// game of a probe at a3, the machine Black.
#[test]
fn the_game_goes_on_after_the_machines_promotion() {
    let Some(set) = set_of(Model::Superstar28k) else {
        eprintln!("no ROM for Superstar28k: skipped");
        return;
    };
    let (_, moves) = game(
        &mut Superstar::new(Model::Superstar28k, &set, "a3"),
        false,
        12,
    );
    assert_eq!(
        moves.join(" "),
        "a2a3 d7d5 e2e4 d5e4 f2f4 e4f3 c2c3 f3g2 d2d4 g2h1q d1d2 h1g1"
    );
}
