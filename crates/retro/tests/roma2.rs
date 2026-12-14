//! The Roma II and Montreal, Lang's Roma program of 1987, with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::rom;
use femtochess_retro::roma2::{Machine, Model, Roma2};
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first, as
/// typed after LEV.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Roma2 => &[
            "03",
            "04",
            "50 00:00:30",
            "50 00:01:00",
            "50 00:02:00",
            "32",
            "34",
            "35",
            "37",
            "40",
        ],
        Model::Montreal => &[
            "nor2", "nor3", "nor5", "nor6", "nor7", "bli2", "bli4", "bli5", "bli7", "tou0",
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

fn game(machine: &mut Roma2, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut Roma2::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Roma2::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: the machine is back to its game (`PLAy`) once it is
/// typed.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &model.image(&set));
        for level in levels(model) {
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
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
    let Some(set) = set_of(Model::Roma2) else {
        eprintln!("no ROM for Roma II: skipped");
        return;
    };
    let mut machine = Roma2::new(Model::Roma2, &set, "03");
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
fn replay(machine: &mut Roma2, moves: &str) -> Move {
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

/// The machine's own promotion, asked on its display after INFO 1 (`Pr d`), as Ronco's
/// interfaces ask it: its c-pawn eats its way to a8.
#[test]
fn the_machines_promotion_is_read() {
    let Some(set) = set_of(Model::Roma2) else {
        eprintln!("no ROM for Roma II: skipped");
        return;
    };
    let game = "c2c4 d7d5 c4d5 c7c6 d5c6 g8f6 c6b7 e7e6";
    let last = replay(&mut Roma2::new(Model::Roma2, &set, "03"), game);
    assert_eq!(uci(last), "b7a8q");
}

/// Plays White's moves `white` (UCI) against the machine as Black, as long as they are legal;
/// the moves of the game.
fn against(machine: &mut Roma2, white: &str) -> Vec<String> {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for w in white.split_whitespace() {
        let Some(m) = UciMove::from_ascii(w.as_bytes())
            .ok()
            .and_then(|u| u.to_move(&position).ok())
        else {
            break;
        };
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
        if position.is_game_over() {
            break;
        }
        let m = machine
            .find(&position, &history, &NEVER)
            .expect("the machine's move");
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
    moves
}

/// The machine's speed while it thinks, over its first moves as Black at its second level:
/// machine seconds and instructions per second of this computer.
#[test]
#[ignore = "a measure: cargo test --release -- --ignored speed"]
fn speed() {
    use femtochess_retro::follow::Hands;
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut m = Machine::new(model, &model.image(&set));
        m.run(1.0, &NEVER).expect("runs");
        m.set_level(levels(model)[1], &NEVER).expect("runs");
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

/// Plays games against the machine until it promotes, the player's move the first legal one
/// in UCI order shifted by the ply and `$SHIFT`; prints the game.
#[test]
#[ignore = "exploration: MODEL, SHIFT"]
fn hunt_promotion() {
    let model =
        Model::of_set(&std::env::var("MODEL").unwrap_or_else(|_| "roma2".into())).expect("a model");
    let set = set_of(model).expect("its ROM");
    let shift: usize = std::env::var("SHIFT").map_or(0, |s| s.parse().expect("a shift"));
    let script = std::env::var("SCRIPT").unwrap_or_default();
    let mut script = script.split_whitespace();
    for white in [true, false] {
        let mut machine = Roma2::new(model, &set, levels(model)[0]);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        let mut moves = Vec::new();
        for ply in 0..200 {
            if position.is_game_over() {
                break;
            }
            let m = if (position.turn() == Color::White) == white {
                machine.find(&position, &history, &NEVER).expect("a move")
            } else {
                script
                    .next()
                    .and_then(|s| UciMove::from_ascii(s.as_bytes()).ok())
                    .and_then(|u| u.to_move(&position).ok())
                    .unwrap_or_else(|| player_move(&position, ply + shift))
            };
            moves.push(uci(m));
            position.play_unchecked(m);
            history.push(position.clone());
            if m.is_promotion() && (ply % 2 == 0) == white {
                break;
            }
        }
        eprintln!("white {white}: {}", moves.join(" "));
    }
}

#[test]
#[ignore = "exploration: MODEL, LEVEL, WHITE (the player's moves)"]
fn explore_against() {
    let model =
        Model::of_set(&std::env::var("MODEL").unwrap_or_else(|_| "roma2".into())).expect("a model");
    let set = set_of(model).expect("its ROM");
    let level = std::env::var("LEVEL").unwrap_or_else(|_| levels(model)[0].into());
    let white = std::env::var("WHITE").unwrap_or_default();
    let moves = against(&mut Roma2::new(model, &set, &level), &white);
    eprintln!("{}", moves.join(" "));
}

#[test]
#[ignore = "exploration: MODEL, KEYS (LEV ENT CL INFO 0-9, -e2 lifts, +e4 puts, W2 waits)"]
fn explore() {
    use femtochess_retro::mephisto::Key;
    let model =
        Model::of_set(&std::env::var("MODEL").unwrap_or_else(|_| "roma2".into())).expect("a model");
    let set = set_of(model).expect("its ROM");
    let mut m = Machine::new(model, &model.image(&set));
    m.run(1.0, &NEVER).expect("runs");
    eprintln!("{:6.2} {}", m.seconds(), m.display_text());
    for k in std::env::var("KEYS").unwrap_or_default().split_whitespace() {
        if let Some(seconds) = k.strip_prefix('W') {
            for _ in 0..seconds.parse::<u32>().expect("seconds") * 4 {
                m.run(0.25, &NEVER).expect("runs");
                let lit: Vec<String> = m.take_lit().into_iter().map(|s| s.to_string()).collect();
                eprintln!("{:6.2} {} {}", m.seconds(), m.display_text(), lit.join(","));
            }
            continue;
        }
        if let Some(square) = k.strip_prefix(['-', '+']) {
            let square: shakmaty::Square = square.parse().expect("a square");
            m.set_square(square, k.starts_with('+'), 0.6, &NEVER)
                .expect("runs");
        } else {
            let key = match k {
                "LEV" => Key::Lev,
                "ENT" => Key::Ent,
                "CL" => Key::Cl,
                "INFO" => Key::Info,
                "POS" => Key::Pos,
                "MEM" => Key::Mem,
                d => Key::digit(d.parse().expect("a digit")),
            };
            m.press(key, 0.5, &NEVER).expect("runs");
        }
        eprintln!(
            "{k:5} {:6.2} {} {:?}",
            m.seconds(),
            m.display_text(),
            m.display()
        );
    }
}
