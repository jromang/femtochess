//! The Z8 and MCS-48 machines on a sensory board (Fidelity's Classic, Gambit Voice, both Mini Sensory versions and
//! Eldorado, Novag's Micro II) with the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's
//! card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::rom;
use femtochess_retro::sensory48::{Key, Machine, Model, Sensory48};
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first, his
/// analysis levels left out.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::MiniSensory | Model::MiniZ8 => &["1", "2", "3"],
        Model::OpeningsZ8 => &["1", "2", "3", "4"],
        Model::Sc6 | Model::Advanced | Model::AdvancedZ8 => &["1", "2", "3", "4", "5"],
        Model::Micro2 => &["2", "3", "4", "7", "8", "5", "6"],
        _ => &["1", "2", "3", "4", "5", "6", "7"],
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

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut Sensory48, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        let (_, moves) = game(&mut Sensory48::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Sensory48::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The machine switched on, its game new (as the engine does).
fn switched_on(model: Model, set: &[u8]) -> Machine {
    let mut m = Machine::new(model, set);
    m.run(1.0, &NEVER).expect("runs");
    if matches!(
        model,
        Model::MiniZ8
            | Model::AdvancedZ8
            | Model::OpeningsZ8
            | Model::MiniSensory
            | Model::Advanced
            | Model::Eldorado
    ) {
        m.press(Key::NewGame, 0.6, &NEVER).expect("runs");
        m.run(0.6, &NEVER).expect("runs");
        m.press(Key::Clear, 0.6, &NEVER).expect("runs");
        m.run(0.6, &NEVER).expect("runs");
    }
    m
}

/// Every level of the table is taken: Level then shows it (Fidelity's: its LED; the Micro II:
/// as many LEDs as its number, Level moving it on by one).
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = switched_on(model, &set);
        for level in levels(model) {
            let n: u8 = level.parse().expect("a number");
            let mut m = fresh.clone();
            m.set_level(n, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Level, 0.6, &NEVER).expect("runs");
            m.leds();
            m.run(0.25, &NEVER).expect("runs");
            let shown = m.level_leds();
            let wanted = if model == Model::Micro2 {
                ((1u16 << (n % 8 + 1)) - 1) as u8
            } else {
                1 << (n - 1)
            };
            assert_eq!(shown, wanted, "{model:?} level {level}: {shown:08b}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [
        Model::Classic,
        Model::MiniZ8,
        Model::AdvancedZ8,
        Model::OpeningsZ8,
    ] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Sensory48::new(model, &set, "1");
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

#[test]
fn z8_can_be_interrupted_and_reports_invalid_opcodes_separately() {
    use femtochess_retro::sensory48::Halt;

    let mut m = Machine::new(Model::MiniZ8, &[0xff; 2048]);
    assert_eq!(m.run(1.0, &|| true), Err(Halt::Stopped));
    assert!(m.seconds() < 1.0);
    m.run(0.01, &NEVER).expect("resumes");
    let mut bad = Machine::new(Model::MiniZ8, &[0x0f; 2048]);
    assert_eq!(bad.run(1.0, &NEVER), Err(Halt::Crashed));
}

/// The machine's own promotion, its piece read as Ronco's interface reads it (Verify, then the
/// queen's key until the promotion square's LEDs light): the pawn takes on g1 and becomes a
/// queen; the game goes on.
#[test]
fn the_machines_promotion_is_read() {
    let Some(set) = set_of(Model::Classic) else {
        eprintln!("no ROM for the Classic: skipped");
        return;
    };
    let mut machine = Sensory48::new(Model::Classic, &set, "1");
    let game = "a2a3 e7e5 e2e4 b8c6 f2f4 e5f4 g2g3 g8f6 b2b3 f4g3 c2c3 g3h2 d2d3 h2g1q a3a4";
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for (ply, expected) in game.split_whitespace().enumerate() {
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
    let next = machine
        .find(&position, &history, &NEVER)
        .expect("a move after the promotion");
    assert!(position.is_legal(next), "{}", uci(next));
}

/// Each machine's speed: machine seconds per host second, thinking on its first move.
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = switched_on(model, &set);
        let level = levels(model)[levels(model).len() - 1];
        machine
            .set_level(level.parse().expect("a number"), &NEVER)
            .expect("runs");
        machine.press(Key::Play, 0.6, &NEVER).expect("runs");
        let start = std::time::Instant::now();
        let before = machine.seconds();
        machine.run(120.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        let seconds = machine.seconds() - before;
        eprintln!(
            "{model:?}: {seconds:.0} machine seconds in {host:.2} s: {:.0}× real time",
            seconds / host
        );
    }
}
