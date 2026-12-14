//! Novag's Diablo 68000 and Scorpio 68000 with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say
//! so and pass.

use femtochess_retro::diablo::{Diablo, Key, Machine, Model};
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
/// after Set Level, quickest first.
const LEVELS: [&str; 11] = [
    "d2", "d3", "d5", "d6", "d8", "c1", "c2", "c3", "c4", "c5", "a6",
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

fn game(machine: &mut Diablo, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        let mut machine = Diablo::new(model, &set, LEVELS[0]);
        let (_, moves) = game(&mut machine, false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let mut machine = Diablo::new(model, &set, LEVELS[0]);
        let (_, moves) = game(&mut machine, true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The machine's speed: its seconds run in a second of this computer while it thinks, as
/// Black after 1.g4 at its slowest level (the LCD shows its move at the end if it found one).
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut m = Machine::new(model, &model.image(&set));
        m.run(1.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 0.6, &NEVER).expect("runs");
        m.run(3.0, &NEVER).expect("runs");
        m.set_level(LEVELS[LEVELS.len() - 1], &NEVER).expect("runs");
        for (square, occupied) in [("g2", false), ("g4", true)] {
            let square: shakmaty::Square = square.parse().expect("a square");
            if model == Model::Scorpio {
                m.press_square(square, 1.0, &NEVER).expect("runs");
            } else {
                m.set_square(square, occupied, 0.6, &NEVER).expect("runs");
            }
        }
        let start = std::time::Instant::now();
        let before = m.seconds();
        m.run(20.0, &NEVER).expect("runs");
        let ratio = (m.seconds() - before) / start.elapsed().as_secs_f64();
        eprintln!("{model:?}: {ratio:.1}× real time ({:?})", m.lcd_text());
    }
}

/// Each level of the table is taken: Set Level shows it on the LCD (`level 26` for d2: its
/// square's number, a1 to h8).
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &model.image(&set));
        for level in LEVELS {
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::NewGame, 0.6, &NEVER).expect("runs");
            m.run(3.0, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
            m.press(Key::SetLevel, 0.6, &NEVER).expect("runs");
            m.run(0.5, &NEVER).expect("runs");
            let text = m.lcd_text();
            let square: shakmaty::Square = level.parse().expect("a square");
            let number = u32::from(square.file()) * 8 + u32::from(square.rank()) + 1;
            eprintln!("{model:?} level {level}: {text:?}");
            assert!(
                text.contains(&format!("level {number:2}")),
                "{model:?} level {level}: {text:?}"
            );
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Diablo, Model::Scorpio] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Diablo::new(model, &set, LEVELS[0]);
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
fn promotes(machine: &mut Diablo, plies: usize) -> Option<String> {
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

/// The machine's own promotion: read on its LCD (the Diablo with Verify and its square), then followed on its board.
#[test]
fn the_machines_promotion_is_followed() {
    for model in [Model::Diablo, Model::Scorpio] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        match promotes(&mut Diablo::new(model, &set, LEVELS[0]), 90) {
            Some(m) => eprintln!("{model:?} promotes: {m}"),
            None => eprintln!("{model:?} did not promote"),
        }
    }
}
