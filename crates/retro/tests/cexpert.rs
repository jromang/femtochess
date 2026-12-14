//! Novag's Constellation Expert and Constellation Forte with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::cexpert::{Constellation, Key, Machine, Model};
use femtochess_retro::follow::Hands;
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position, Role, Square};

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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first: the
/// Expert's numbers; the Forte's squares after Set Level, with time controls after `b8` (his
/// table for `cfortea` and `cforteb`, used for their second sets too).
fn levels(model: Model) -> &'static [&'static str] {
    if model.forte() {
        &[
            "a1",
            "b8 60/00:10",
            "a3",
            "a4",
            "a5",
            "b8 12/01:00",
            "b8 99/00:03",
            "b8 99/00:05",
            "b8 99/00:10",
            "b8 99/00:15",
            "a6",
        ]
    } else {
        &["1", "10", "3", "4", "12", "5", "13", "6", "7"]
    }
}

fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

fn parse(position: &Chess, m: &str) -> Move {
    UciMove::from_ascii(m.as_bytes())
        .expect("UCI")
        .to_move(position)
        .expect("legal")
}

/// The player's move: the first legal one in UCI order, shifted by the ply.
fn player_move(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    moves[(ply * 5) % moves.len()]
}

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(
    machine: &mut Constellation,
    machine_white: bool,
    plies: usize,
) -> (Vec<Chess>, Vec<String>) {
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

/// Every model plays both sides, at its quickest level (5 s a move).
#[test]
fn every_model_plays() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let quickest = levels(model)[0];
        let (_, moves) = game(&mut Constellation::new(model, &set, quickest), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Constellation::new(model, &set, quickest), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The ranks of the a-file LEDs lit (the Expert shows its level there after Set Level).
fn a_file(m: &mut Machine) -> Vec<u32> {
    m.leds();
    m.run(2.0, &NEVER).expect("runs");
    let leds = m.leds();
    (1..=8u32)
        .filter(|&rank| leds.duty(0, 8 - rank as usize) > 0.01)
        .collect()
}

/// A digit the Forte shows, from its display buffer in RAM: looked at until it is not blank
/// (it flashes while it is being set).
fn shown_digit(m: &mut Machine, position: u16) -> u8 {
    for _ in 0..20 {
        let d = m.ram(0x0c20 + position) & 0x7f;
        if d != 0x20 {
            return d;
        }
        m.run(0.1, &NEVER).expect("runs");
    }
    0x20
}

/// Every level of the table is taken. The Expert, after Set Level, lights the a-file up to its
/// level (a8 and a1 up for 9 and more); the Forte shows `level n`, or for `b8` `user set` and
/// its time control: the moves, then (after Yes) hours and minutes.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &set);
        for &level in levels(model) {
            let mut m = fresh.clone();
            m.run(2.0, &NEVER).expect("runs");
            m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::SetLevel, 1.0, &NEVER).expect("runs");
            if !model.forte() {
                let n: u32 = level.parse().expect("a number");
                let expected: Vec<u32> = if n > 8 {
                    (1..=n - 8).chain([8]).collect()
                } else {
                    (1..=n).collect()
                };
                assert_eq!(a_file(&mut m), expected, "{model:?} level {level}");
                continue;
            }
            let text: String = (1..9).map(|i| m.ram(0x0c20 + i) as char).collect();
            let Some(controls) = level.strip_prefix("b8 ") else {
                let n = level.as_bytes()[1] - b'0';
                assert!(
                    text.starts_with("level"),
                    "{model:?} level {level}: {text:?}"
                );
                assert_eq!(m.ram(0x0c28), n, "{model:?} level {level}");
                continue;
            };
            assert!(
                text.starts_with("user set"),
                "{model:?} level {level}: {text:?}"
            );
            let digit = |c: u8| c - b'0';
            let c = controls.as_bytes();
            m.press(Key::ChangeColor, 0.5, &NEVER).expect("runs");
            let moves = [shown_digit(&mut m, 4), shown_digit(&mut m, 5)];
            assert_eq!(moves, [digit(c[0]), digit(c[1])], "{model:?} level {level}");
            m.press(Key::Hint, 0.5, &NEVER).expect("runs");
            m.press(Key::Hint, 0.5, &NEVER).expect("runs");
            let time = [5, 6, 7].map(|p| shown_digit(&mut m, p));
            assert_eq!(
                time,
                [digit(c[4]), digit(c[6]), digit(c[7])],
                "{model:?} level {level}"
            );
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Expert, Model::ForteB] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Constellation::new(model, &set, levels(model)[0]);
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

/// Plays the game `moves` (UCI) with the machine as White if `white`: its moves must be the
/// game's, and its last one is returned.
fn replay(machine: &mut Constellation, white: bool, moves: &str) -> Move {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let moves: Vec<&str> = moves.split_whitespace().collect();
    for (ply, &expected) in moves.iter().enumerate() {
        let m = if (ply % 2 == 0) == white {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("the machine's move at ply {ply}"));
            assert_eq!(uci(m), expected, "ply {ply}");
            m
        } else {
            parse(&position, expected)
        };
        position.play_unchecked(m);
        history.push(position.clone());
    }
    machine
        .find(&position, &history, &NEVER)
        .expect("the machine's last move")
}

/// The machine's own promotion: the Expert's piece read in its board in RAM, the Forte's on
/// its LCD (Ronco's interfaces).
#[test]
fn the_machines_promotion_is_read() {
    let games = [
        (
            Model::Expert,
            "f2f3 e7e5 d2d4 d8h4 e1d2 h4d4 d2e1 d4d1 e1d1 d7d5 b1a3 f8a3 c2c4 a3c5 g2g3 d5c4 \
             d1c2 g8f6 f1h3 c8h3 a2a4 h3g2 c1f4 e5f4 a1a2 g2h1 g3f4 c5g1 c2d1 g1h2 e2e4 h1f3 \
             d1c1 h2f4 c1b1 f3e4 b1a1 f4d6 b2b3 d6e5 a2b2 c4c3 b2d2 c3d2 a1a2",
            "d2d1q",
        ),
        (
            Model::ForteB,
            "b2b4 e7e5 g1h3 f8b4 b1c3 d7d5 h3f4 e5f4 a2a3 b4c3 e2e3 c3a1 d1f3 f4e3 h2h3 e3f2 \
             e1e2 d8e7 e2d3 e7e1 h1h2 c8f5 f3f5 e1f1 d3e3 f1e1 e3f3",
            "f2f1q",
        ),
    ];
    for (model, game, promotion) in games {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let last = replay(
            &mut Constellation::new(model, &set, levels(model)[0]),
            false,
            game,
        );
        assert_eq!(uci(last), promotion, "{model:?}");
    }
}

/// The player's underpromotion, told with the knight's key: the Expert's board has a knight.
#[test]
fn the_players_underpromotion_is_told() {
    let model = Model::Expert;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut machine = Machine::new(model, &set);
    machine.run(2.0, &NEVER).expect("runs");
    machine.press(Key::NewGame, 1.0, &NEVER).expect("runs");
    machine.run(1.0, &NEVER).expect("runs");
    machine.set_level("1", &NEVER).expect("runs");
    machine.run(1.0, &NEVER).expect("runs");
    machine.go(&NEVER).expect("runs");
    let game = "e2e4 h7h5 d2d4 b7b5 f1b5 h5h4 b1d2 h4h3 g1h3 b8a6 e1g1 g7g5 h3g5 f7f5 g5e6 \
                f8g7 e6d8 f5f4 d8e6 f4f3 e6g7 e8f8 g7f5 f3g2 f1e1 e7e5 d4e5 h8h2 g1h2 g2g1n";
    let mut position = Chess::default();
    for (ply, expected) in game.split_whitespace().enumerate() {
        let m = if ply % 2 == 1 {
            let m = parse(&position, expected);
            machine.play(&position, m, &NEVER).expect("runs");
            m
        } else {
            let m = machine
                .answer(&position, &NEVER)
                .expect("the machine's move");
            assert_eq!(uci(m), expected, "ply {ply}");
            m
        };
        position.play_unchecked(m);
    }
    machine.run(1.0, &NEVER).expect("runs");
    assert_eq!(machine.program_piece(Square::G1), Some(Role::Knight));
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
fn speed() {
    for model in [Model::Expert, Model::ForteB] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        let start = std::time::Instant::now();
        machine.run(2.0, &NEVER).expect("runs");
        machine.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        machine.run(1.0, &NEVER).expect("runs");
        machine.set_level(levels(model)[0], &NEVER).expect("runs");
        machine.run(1.0, &NEVER).expect("runs");
        machine.press(Key::Go, 1.0, &NEVER).expect("runs");
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!(
            "{model:?}: {:.0} machine seconds in {host:.2} s: {:.1}× real time",
            machine.seconds(),
            machine.seconds() / host
        );
    }
}
