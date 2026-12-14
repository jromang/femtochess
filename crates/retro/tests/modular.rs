//! The Mephistos with the two-line display (the 16 and 32 bit modules, the Genius, the
//! tournament machines, the Berlins) with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say
//! so and pass. `MODELS=van32,berl16` limits the tests to some sets.

use femtochess_retro::modular::{Button, Machine, Model, Modular};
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

/// The models to test: all, or those `$MODELS` names.
fn models() -> Vec<Model> {
    match std::env::var("MODELS") {
        Ok(sets) => sets.split(',').filter_map(Model::of_set).collect(),
        Err(_) => Model::ALL.to_vec(),
    }
}

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first, the
/// analysis level left out.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        // The Almeria and Portorose programs: blitz and tournament levels.
        Model::Alm16
        | Model::Port32
        | Model::Port32a
        | Model::Port32b
        | Model::Port16
        | Model::Port32t => &[
            "BLITZ 00", "BLITZ 01", "BLITZ 02", "BLITZ 04", "BLITZ 05", "BLITZ 06", "BLITZ 07",
            "BLITZ 09", "TURN 08",
        ],
        _ => &[
            "NORML 01", "NORML 02", "NORML 04", "NORML 05", "NORML 07", "BLITZ 02", "BLITZ 04",
            "BLITZ 05", "BLITZ 07", "TURN 00",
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

fn game(machine: &mut Modular, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        if std::env::var_os("VERBOSE").is_some() {
            eprintln!("{}", moves.join(" "));
        }
        position.play_unchecked(m);
        history.push(position.clone());
    }
    (history, moves)
}

/// Every model plays both sides at its quickest level.
#[test]
fn the_machines_play_games() {
    for model in models() {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut Modular::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Modular::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: the menu shows it once set.
#[test]
fn every_level_is_taken() {
    for model in models() {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &model.image(&set));
        for &level in levels(model) {
            let mut m = fresh.clone();
            m.wait_ready(&NEVER).expect("runs");
            assert!(
                m.set_level(level, &NEVER).expect("runs"),
                "{model:?} {level}"
            );
            let shown = m.level(&NEVER).expect("runs");
            assert_eq!(shown.as_deref(), Some(level), "{model:?}");
        }
        eprintln!("{model:?}: every level taken");
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Van16, Model::Berl16] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Modular::new(model, &set, levels(model)[0]);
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

/// The machine's own promotion, read on its display with its move (the program's character
/// for the queen), on the magnet board and on the Berlin's board of buttons: its c-pawn eats
/// its way to a8.
#[test]
fn the_machines_promotion_is_read() {
    for model in [Model::Lond16, Model::Berl16] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let game = "c2c4 d7d5 c4d5 c7c6 d5c6 g8f6 c6b7 e7e6";
        let mut machine = Modular::new(model, &set, levels(model)[0]);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for (ply, expected) in game.split_whitespace().enumerate() {
            let m = if ply % 2 == 0 {
                let m = machine
                    .find(&position, &history, &NEVER)
                    .unwrap_or_else(|| panic!("{model:?}: the machine's move at ply {ply}"));
                assert_eq!(uci(m), expected, "{model:?}: ply {ply}");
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
        assert_eq!(uci(last), "b7a8q", "{model:?}");
    }
}

/// Plays a game against the machine as White until it promotes, the player's moves `$SCRIPT`
/// (UCI) while they are legal, then the first legal one in UCI order shifted by the ply;
/// prints the game.
#[test]
#[ignore = "exploration: MODELS, SCRIPT"]
fn hunt_promotion() {
    let script = std::env::var("SCRIPT").unwrap_or_default();
    for model in models() {
        let Some(set) = set_of(model) else {
            continue;
        };
        let mut script = script.split_whitespace();
        let mut machine = Modular::new(model, &set, levels(model)[0]);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        let mut moves = Vec::new();
        for ply in 0..120 {
            if position.is_game_over() {
                break;
            }
            let m = if ply % 2 == 0 {
                machine.find(&position, &history, &NEVER).expect("a move")
            } else {
                script
                    .next()
                    .and_then(|s| UciMove::from_ascii(s.as_bytes()).ok())
                    .and_then(|u| u.to_move(&position).ok())
                    .unwrap_or_else(|| player_move(&position, ply))
            };
            moves.push(uci(m));
            position.play_unchecked(m);
            history.push(position.clone());
            if m.is_promotion() && ply % 2 == 0 {
                break;
            }
        }
        eprintln!("{model:?}: {}", moves.join(" "));
    }
}

/// Longer games, the player's moves shifted by `$SHIFTS` (`0,1,2`): how far each one goes.
#[test]
#[ignore = "a measure: MODELS, SHIFTS, PLIES, LEVEL"]
fn long_games() {
    let shifts = std::env::var("SHIFTS").unwrap_or_else(|_| "0,1,2".into());
    let plies: usize = std::env::var("PLIES").map_or(60, |p| p.parse().expect("plies"));
    for model in models() {
        let Some(set) = set_of(model) else {
            continue;
        };
        let level = std::env::var("LEVEL").unwrap_or_else(|_| levels(model)[0].into());
        for shift in shifts
            .split(',')
            .map(|s| s.parse::<usize>().expect("a shift"))
        {
            for white in [false, true] {
                let mut machine = Modular::new(model, &set, &level);
                let mut position = Chess::default();
                let mut history = vec![position.clone()];
                let mut moves = Vec::new();
                for ply in 0..plies {
                    if position.is_game_over() {
                        break;
                    }
                    let m = if (position.turn() == Color::White) == white {
                        match machine.find(&position, &history, &NEVER) {
                            Some(m) => m,
                            None => {
                                eprintln!(
                                    "{model:?} {shift} {white}: NO MOVE after {}",
                                    moves.join(" ")
                                );
                                break;
                            }
                        }
                    } else {
                        player_move(&position, ply + shift)
                    };
                    moves.push(uci(m));
                    position.play_unchecked(m);
                    history.push(position.clone());
                }
                eprintln!("{model:?} {shift} {white}: {} plies", moves.len());
            }
        }
    }
}

/// The machine's speed while it thinks, over its first moves as Black at its second level:
/// machine seconds and instructions per second of this computer.
#[test]
#[ignore = "a measure: cargo test --release -- --ignored speed"]
fn speed() {
    use femtochess_retro::follow::Hands;
    for model in models() {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut m = Machine::new(model, &model.image(&set));
        m.wait_ready(&NEVER).expect("runs");
        assert!(m.set_level(levels(model)[1], &NEVER).expect("runs"));
        let mut position = Chess::default();
        let (mut host, mut machine, mut instructions) = (0.0, 0.0, 0);
        for ply in 0..16 {
            let mv = if ply % 2 == 0 {
                let mv = player_move(&position, ply);
                m.play(&position, mv, &NEVER).expect("runs");
                mv
            } else {
                let (seconds, count) = (m.seconds(), m.instructions());
                let start = std::time::Instant::now();
                let mv = m.answer(&position, &NEVER).expect("a move");
                host += start.elapsed().as_secs_f64();
                machine += m.seconds() - seconds;
                instructions += m.instructions() - count;
                mv
            };
            position.play_unchecked(mv);
        }
        eprintln!(
            "{model:?}: {:.1}× real time, {:.1} M instructions/s ({machine:.0} s of the machine)",
            machine / host,
            instructions as f64 / host / 1e6
        );
    }
}

/// A game played by hand on one machine, its display shown after each move; the machine's
/// move given up on after `$PATIENCE` seconds of this computer.
#[test]
#[ignore = "exploration: MODEL, LEVEL, PLIES, PATIENCE"]
fn explore_game() {
    use femtochess_retro::follow::Hands;
    let model = Model::of_set(&std::env::var("MODEL").unwrap_or_else(|_| "lyon16".into()))
        .expect("a model");
    let set = set_of(model).expect("its ROM");
    let level = std::env::var("LEVEL").unwrap_or_else(|_| levels(model)[0].into());
    let plies: usize = std::env::var("PLIES").map_or(12, |p| p.parse().expect("plies"));
    let patience: f64 = std::env::var("PATIENCE").map_or(20.0, |p| p.parse().expect("seconds"));
    let mut m = Machine::new(model, &model.image(&set));
    m.wait_ready(&NEVER).expect("runs");
    assert!(m.set_level(&level, &NEVER).expect("runs"));
    let mut position = Chess::default();
    for ply in 0..plies {
        let mv = if ply % 2 == 0 {
            let mv = player_move(&position, ply);
            m.play(&position, mv, &NEVER).expect("runs");
            mv
        } else {
            let start = std::time::Instant::now();
            let given_up = || start.elapsed().as_secs_f64() > patience;
            match m.answer(&position, &given_up) {
                Some(mv) => mv,
                None => {
                    for _ in 0..8 {
                        m.run(0.25, &NEVER).expect("runs");
                        let lit: Vec<String> =
                            m.take_lit().into_iter().map(|s| s.to_string()).collect();
                        eprintln!("{:6.2} {} {}", m.seconds(), m.text(), lit.join(","));
                    }
                    panic!("no move at ply {ply}");
                }
            }
        };
        eprintln!("{} {:6.2} {}", uci(mv), m.seconds(), m.text());
        position.play_unchecked(mv);
    }
    let watch: u32 = std::env::var("WATCH").map_or(0, |w| w.parse().expect("seconds"));
    for _ in 0..watch {
        m.wait_ready(&NEVER).expect("runs");
        let lit: Vec<String> = m.take_lit().into_iter().map(|s| s.to_string()).collect();
        eprintln!("{:6.2} {} {}", m.seconds(), m.text(), lit.join(","));
    }
}

#[test]
#[ignore = "exploration: MODEL, KEYS (E C U D L R, -e2 lifts, +e4 puts, *e2 presses, W2 waits), WATCH"]
fn explore() {
    let which = std::env::var("MODEL").unwrap_or_else(|_| "lyon16".into());
    let model = Model::of_set(&which).expect("a model");
    let set = set_of(model).expect("its ROM");
    let mut m = Machine::new(model, &model.image(&set));
    for _ in 0..10 {
        m.run(0.2, &NEVER).expect("runs");
        eprintln!("{:6.2} {}", m.seconds(), m.text());
    }
    let keys = std::env::var("KEYS").unwrap_or_default();
    for k in keys.split_whitespace() {
        if let Some(level) = k.strip_prefix("L:") {
            let taken = m.set_level(&level.replace('_', " "), &NEVER).expect("runs");
            eprintln!("{k} {:6.2} {} {taken}", m.seconds(), m.text());
            continue;
        }
        if let Some(seconds) = k.strip_prefix('W') {
            for _ in 0..seconds.parse::<u32>().expect("seconds") {
                m.run(1.0, &NEVER).expect("runs");
                let lit: Vec<String> = m.take_lit().into_iter().map(|s| s.to_string()).collect();
                eprintln!("{k} {:6.2} {} {}", m.seconds(), m.text(), lit.join(","));
            }
            continue;
        }
        if let Some(square) = k.strip_prefix(['-', '+', '*']) {
            let square: shakmaty::Square = square.parse().expect("a square");
            if k.starts_with('*') {
                m.press_square(square, 1.0, &NEVER).expect("runs");
            } else {
                m.set_square(square, k.starts_with('+'), 0.6, &NEVER)
                    .expect("runs");
            }
            let lit: Vec<String> = m.take_lit().into_iter().map(|s| s.to_string()).collect();
            eprintln!("{k} {:6.2} {} {}", m.seconds(), m.text(), lit.join(","));
            continue;
        }
        let b = match k {
            "E" => Button::Ent,
            "C" => Button::Cl,
            "U" => Button::Up,
            "D" => Button::Down,
            "L" => Button::Left,
            "R" => Button::Right,
            _ => continue,
        };
        m.press(
            b,
            std::env::var("PRESS").map_or(0.5, |p| p.parse().expect("seconds")),
            &NEVER,
        )
        .expect("runs");
        eprintln!("{k} {:6.2} {} {:?}", m.seconds(), m.text(), m.lines());
    }
    let watch: f64 = std::env::var("WATCH")
        .ok()
        .and_then(|w| w.parse().ok())
        .unwrap_or(0.0);
    m.take_lit();
    while watch > 0.0 && m.seconds() < watch {
        m.run(0.25, &NEVER).expect("runs");
        let lit = m.take_lit();
        let squares: Vec<String> = lit.into_iter().map(|s| s.to_string()).collect();
        eprintln!(
            "{:6.2} {} {:?} {}",
            m.seconds(),
            m.text(),
            m.lines()[1],
            squares.join(",")
        );
    }
}
