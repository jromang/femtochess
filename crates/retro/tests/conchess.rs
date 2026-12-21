//! The Conchess modules with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so
//! and pass.

use femtochess_retro::conchess::{Conchess, Level, Machine, Model};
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

fn game(machine: &mut Conchess, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Standard | Model::StandardB => &["T1", "P2", "P3", "T3", "T4", "P4", "P5"],
        Model::Glasgow => &["T1", "T2", "T3", "T4", "T5"],
        _ => &["L2", "L3", "L4", "L5", "L6", "L7", "L8", "L10"],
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
        let (_, moves) = game(&mut Conchess::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Conchess::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of Randy's table is taken: Level shows it afterwards (its digit's LED, flashing
/// for P, steady for T).
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.run(1.0, &NEVER).expect("runs");
        for text in levels(model) {
            let level = Level::parse(text).expect("a level");
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            let shown = m.shown_level(&NEVER).expect("runs");
            assert_eq!(shown, Some(level), "{model:?} level {text}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Standard, Model::Amsterdam8] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Conchess::new(model, &set, levels(model)[0]);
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
/// time (`cargo test --release --test conchess speed -- --ignored --nocapture`).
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
fn replay(machine: &mut Conchess, moves: &str) -> Move {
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

/// The machine's own promotion, read on its status LEDs.
#[test]
fn the_machines_promotion_is_read() {
    for (model, game, last) in [
        (
            Model::Glasgow,
            "e2e4 f7f5 e4f5 g7g6 f1d3 e7e6 f5g6 f8a3 g6g7 a3f8 d1h5 e8e7",
            "g7h8q",
        ),
        (
            Model::Victoria,
            "g1f3 c7c6 d2d4 e7e5 d4e5 g8f6 e5f6 f8e7 f6e7 h8f8",
            "e7d8q",
        ),
    ] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let m = replay(&mut Conchess::new(model, &set, levels(model)[0]), game);
        assert_eq!(uci(m), last, "{model:?}");
    }
}

/// The machine waits for its own promotion's piece on its key before it goes on (#141): the
/// game of a probe at L6, the machine Black.
#[test]
fn the_game_goes_on_after_the_machines_promotion() {
    let Some(set) = set_of(Model::GlasgowPlus) else {
        eprintln!("no ROM for GlasgowPlus: skipped");
        return;
    };
    let (_, moves) = game(
        &mut Conchess::new(Model::GlasgowPlus, &set, "L6"),
        false,
        20,
    );
    assert_eq!(
        moves.join(" "),
        "a2a3 e7e5 e2e4 g8f6 f2f4 e5f4 b1c3 d7d5 c3b1 d5e4 g2g3 f4g3 c2c4 f8d6 f1g2 g3h2 b1c3 \
         h2g1q e1e2 c8g4"
    );
}
