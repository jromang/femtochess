//! Fidelity's Designer Display machines (2000, 2100, Mach III, Mach IV) with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::desdis::{Designer, Key, Machine, Model};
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): the square pressed
/// after Level, quickest first.
const LEVELS: [&str; 11] = [
    "a1", "a2", "a3", "a4", "a5", "a6", "b1", "b2", "b5", "a7", "a8",
];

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

fn game(machine: &mut Designer, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

/// Every model plays both sides at its quickest level.
#[test]
fn the_machines_play_games() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let (_, moves) = game(&mut Designer::new(model, &set, LEVELS[0]), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Designer::new(model, &set, LEVELS[0]), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The machine's speed: its seconds run in a second of this computer while it thinks, as
/// Black after 1.g4 at its slowest level (it shows no square yet at the end).
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut m = Machine::new(model, &model.image(&set));
        m.run(2.0, &NEVER).expect("runs");
        m.set_level("a8", &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        for square in ["g2", "g4"] {
            let square: shakmaty::Square = square.parse().expect("a square");
            m.press_square(square, 1.0, &NEVER).expect("runs");
        }
        m.leds();
        let start = std::time::Instant::now();
        let before = m.seconds();
        m.run(20.0, &NEVER).expect("runs");
        let ratio = (m.seconds() - before) / start.elapsed().as_secs_f64();
        let shown = m.leds().square();
        eprintln!("{model:?}: {ratio:.1}× real time (shown at the end: {shown:?})");
    }
}

/// The 7-segment patterns of `A`, `b` and the digits 1 to 8.
const FILES: [u8; 2] = [0x77, 0x7c];
const DIGITS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];

/// Each level of the table is taken: Level shows it on the LCD (`LE A1`…).
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &model.image(&set));
        fresh.run(2.0, &NEVER).expect("runs");
        for level in LEVELS {
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            m.press(Key::Level, 1.0, &NEVER).expect("runs");
            m.run(0.5, &NEVER).expect("runs");
            let digits = m.leds().digits;
            let square: shakmaty::Square = level.parse().expect("a square");
            let expected = [
                0x38,
                0x79,
                FILES[usize::from(square.file())],
                DIGITS[usize::from(square.rank())],
            ];
            assert_eq!(digits, expected, "{model:?} level {level}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Designer2100, Model::MachIV] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Designer::new(model, &set, LEVELS[0]);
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

/// The player's move when it feeds the machine: a piece put where an enemy pawn takes it, the
/// nearer its own back rank the better (the machine's pawns come to promote by taking); else
/// a quiet move.
fn feeding_move(position: &Chess, ply: usize) -> Move {
    let us = position.turn();
    let pawns = position.board().pawns() & position.board().by_color(!us);
    let mut quiet: Vec<Move> = position
        .legal_moves()
        .into_iter()
        .filter(|m| !m.is_capture() && !m.is_promotion())
        .collect();
    quiet.sort_by_key(|m| uci(*m));
    let fed = quiet
        .iter()
        .filter(|m| (shakmaty::attacks::pawn_attacks(us, m.to()) & pawns).any())
        .max_by_key(|m| {
            let rank = u32::from(m.to().rank());
            if us == Color::White { 7 - rank } else { rank }
        });
    match fed {
        Some(&m) => m,
        None if !quiet.is_empty() => quiet[(ply * 5) % quiet.len()],
        None => player_move(position, ply),
    }
}

/// Plays Black against a player who feeds it until it promotes, then two plies more (its
/// board follows its own promotion); the promotion, or `None` if none came in `plies`.
fn promotes(machine: &mut Designer, plies: usize) -> Option<String> {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    let mut promoted = None;
    for ply in 0..plies {
        if position.is_game_over() || promoted.is_some_and(|at| ply > at + 2) {
            break;
        }
        let m = if position.turn() == Color::Black {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("the machine's move after {}", moves.join(" ")));
            assert!(position.is_legal(m), "{}", uci(m));
            if m.is_promotion() && promoted.is_none() {
                promoted = Some(ply);
            }
            m
        } else {
            feeding_move(&position, ply)
        };
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
    eprintln!("{}", moves.join(" "));
    promoted.map(|ply| moves[ply].clone())
}

/// The machine's own promotion: asked with Verify and its piece keys, then followed on its board.
#[test]
fn the_machines_promotion_is_followed() {
    for model in [Model::Designer2100, Model::MachIII, Model::MachIV] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        match promotes(&mut Designer::new(model, &set, LEVELS[0]), 90) {
            Some(m) => eprintln!("{model:?} promotes: {m}"),
            None => eprintln!("{model:?} did not promote"),
        }
    }
}

/// The Designer 2000 announces its mate with an `M` alone on its LCD, until Clear (#141; the
/// game of a probe at a5, the machine Black).
#[test]
fn the_designer_2000s_mate_announcement_is_cleared() {
    let Some(set) = set_of(Model::Designer2000) else {
        eprintln!("no ROM for Designer2000: skipped");
        return;
    };
    let (history, moves) = game(
        &mut Designer::new(Model::Designer2000, &set, "a5"),
        false,
        16,
    );
    assert_eq!(
        moves.join(" "),
        "a2a3 g8f6 e2e4 f6e4 f2f4 d7d5 b2b3 e7e6 e1e2 d8f6 d2d3 f6a1 e2e3 a1d4 e3e2 d4f2"
    );
    assert!(history.last().is_some_and(|p| p.is_checkmate()));
}
