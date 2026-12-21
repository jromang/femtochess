//! Fidelity's 68000-family machines (Excel 68000, Elite Avant Garde, Elite Premiere) with the
//! user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.
//! `EAG_MODELS=feagv7,fex68k` limits them to some sets.

use femtochess_retro::eag68k::{Fidelity68k, Key, LINK_SLICE, Machine, Model};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

fn models() -> Vec<Model> {
    let only = std::env::var("EAG_MODELS").ok();
    Model::ALL
        .into_iter()
        .filter(|m| {
            only.as_deref()
                .is_none_or(|o| o.split(',').any(|s| s == m.set()))
        })
        .collect()
}

fn set_of(model: Model) -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    let set = model.set();
    let archive = rom::archive_set(set);
    rom::load_set(
        &std::fs::read(dir.join(format!("{archive}.zip"))).ok()?,
        set,
    )
}

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): the square pressed
/// after Level, quickest first.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Premiere => &[
            "a2", "a3", "a4", "a5", "a6", "a7", "a8", "c2", "c3", "c6", "b1",
        ],
        _ => &[
            "a1", "a2", "a3", "a4", "a5", "a6", "b1", "b2", "b5", "a7", "a8",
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

fn game(machine: &mut Fidelity68k, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

/// Every model plays both sides at its quickest level; its speed is measured.
#[test]
fn the_machines_play_games() {
    for model in models() {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let mut machine = Fidelity68k::new(model, &set, first);
        let (_, moves) = game(&mut machine, false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let mut machine = Fidelity68k::new(model, &set, first);
        let (_, moves) = game(&mut machine, true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The machine's speed: its seconds run in a second of this computer while it thinks, as
/// Black after 1.g4 at its slowest level (it shows no move yet at the end).
#[test]
fn speed() {
    for model in models() {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut m = started(model, &set);
        let slowest = levels(model)[levels(model).len() - 1];
        m.set_level(slowest, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        for (square, put) in [("g2", false), ("g4", true)] {
            let square: shakmaty::Square = square.parse().expect("a square");
            if model.set().starts_with("fex") {
                m.press_square(square, 1.0, &NEVER).expect("runs");
            } else {
                m.set_square(square, put, 0.6, &NEVER).expect("runs");
            }
        }
        m.leds();
        let start = std::time::Instant::now();
        let before = m.seconds();
        m.run(20.0, &NEVER).expect("runs");
        let ratio = (m.seconds() - before) / start.elapsed().as_secs_f64();
        let shown = m.leds().squares();
        eprintln!(
            "{model:?}: {ratio:.1}× real time (LEDs at the end: {:x})",
            shown.0
        );
    }
}

/// The machine as `Fidelity68k` starts it (Ronco's interfaces).
fn started(model: Model, set: &[u8]) -> Machine {
    let mut m = Machine::new(model, &model.image(set));
    if matches!(model, Model::MachIV | Model::MachIVB) {
        m.run(0.5, &NEVER).expect("runs");
        m.press(Key::Clear, 2.0, &NEVER).expect("runs");
        m.run(0.5, &NEVER).expect("runs");
    } else if model.set().starts_with("fex") {
        m.run(1.0, &NEVER).expect("runs");
    } else {
        m.run(1.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        m.run(3.0, &NEVER).expect("runs");
    }
    m
}

/// The 7-segment patterns of the files' letters and the ranks' digits.
const FILES: [&[u8]; 8] = [
    &[0x77],
    &[0x7c],
    &[0x39, 0x58],
    &[0x5e],
    &[0x79],
    &[0x71],
    &[0x3d, 0x6f],
    &[0x76, 0x74],
];
const RANKS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];

/// Each level of the table is taken: Level, pressed again once it is set, shows it (`LEb5`);
/// the Premiere's Vancouver shows its own way.
#[test]
fn every_level_is_taken() {
    for model in models() {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = started(model, &set);
        for level in levels(model) {
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            m.press(Key::Level, 1.0, &NEVER).expect("runs");
            m.leds();
            m.run(0.5, &NEVER).expect("runs");
            let panels = m.leds().panels();
            let square: shakmaty::Square = level.parse().expect("a square");
            let rank = RANKS[usize::from(square.rank())];
            let shows = if model == Model::Premiere {
                // `LEvL` and the level's kind and number: `no 2`, `bL 2`, `to 1`.
                panels[1] == [0x38, 0x79, 0x3e, 0x38] && panels[0][3] == rank
            } else {
                panels.iter().any(|p| {
                    p[0] == 0x38
                        && p[1] == 0x79
                        && FILES[usize::from(square.file())].contains(&p[2])
                        && p[3] == rank
                })
            };
            eprintln!("{model:?} level {level}: {panels:02x?}");
            assert!(shows, "{model:?} level {level}");
        }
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
fn promotes(machine: &mut Fidelity68k, plies: usize) -> Option<String> {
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

/// The machine's own promotion: shown on its LEDs (Elite Avant Garde) or asked with Verify
/// (Excel), then followed on its board.
#[test]
fn the_machines_promotion_is_followed() {
    for model in [Model::Eag2265, Model::Excel68k] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        match promotes(&mut Fidelity68k::new(model, &set, "a1"), 90) {
            Some(m) => eprintln!("{model:?} promotes: {m}"),
            None => eprintln!("{model:?} did not promote"),
        }
    }
}

/// The V5's two CPUs, meeting every `LINK_SLICE` cycles, play as they do meeting more often
/// (closer to MAME's 4 cycles).
#[test]
fn the_v5s_cpus_meet_often_enough() {
    let model = Model::EagV5;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut games = Vec::new();
    for slice in [LINK_SLICE, LINK_SLICE / 4] {
        let start = std::time::Instant::now();
        let mut machine = Fidelity68k::new(model, &set, "a1");
        machine.set_link_slice(slice);
        let (_, moves) = game(&mut machine, false, 16);
        eprintln!(
            "slice {slice}: {} ({:.1?})",
            moves.join(" "),
            start.elapsed()
        );
        games.push(moves);
    }
    assert_eq!(games[0], games[1]);
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::EagV2, Model::EagV3, Model::Eag2325, Model::Excel68k] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Fidelity68k::new(model, &set, "a1");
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

/// The Premiere shows a move that mates on the board, ` MAt` on its digits: not an
/// announcement to clear (#141; a mate in one at its first level, as Black then as White).
#[test]
fn the_premiere_mates() {
    let Some(set) = set_of(Model::Premiere) else {
        eprintln!("no ROM for Premiere: skipped");
        return;
    };
    for game in ["f2f3 e7e5 g2g4 d8h4", "e2e4 f7f6 f1c4 g7g5 d1h5"] {
        let machine_white = game.split_whitespace().count() % 2 == 1;
        let mut machine = Fidelity68k::new(Model::Premiere, &set, "");
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for (ply, expected) in game.split_whitespace().enumerate() {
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
        assert!(position.is_checkmate(), "{game}");
    }
}
