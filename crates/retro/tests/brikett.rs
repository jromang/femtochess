//! The Brikett Mephistos (Nitsche and Henne's Mephisto I, 1X, II, ESB II, Junior and III) with
//! the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::brikett::{Brikett, Key, Machine, Model};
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first (the
/// III's analysis level, 9, left out); the first ESB II's are the ESB II's.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Mephisto | Model::MephistoA | Model::Mephisto1x | Model::Junior => {
            &["a1", "a2", "a3", "a4", "a5", "a6", "a7"]
        }
        Model::Mephisto3
        | Model::Mephisto3a
        | Model::Mephisto3b
        | Model::Mephisto3c
        | Model::Mephisto3d => &["1", "2", "3", "4", "5", "7", "6"],
        _ => &[
            "b8 0005", "b8 0010", "b8 0030", "b8 0100", "b8 0500", "b8 1000", "b5", "b6",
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

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut Brikett, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        let (_, moves) = game(&mut Brikett::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Brikett::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Mephisto, Model::Mephisto2, Model::Mephisto3] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Brikett::new(model, &set, levels(model)[0]);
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
        assert!(position.is_legal(m), "{model:?}");
    }
}

/// The LCD's patterns for the digits 0 to 9 and the files a to h.
const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
const FILES: [u8; 8] = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x3d, 0x76];

/// The pattern of a level's character.
fn pattern(c: char) -> u8 {
    match c {
        'a'..='h' => FILES[usize::from(c as u8 - b'a')],
        _ => DIGITS[usize::from(c as u8 - b'0')],
    }
}

/// Every level of the table is taken: LEV then shows it (`L a1`, `LE 3`), and ENT the time of
/// the II's time levels (`0005`).
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &set);
        for level in levels(model) {
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Cl, 0.5, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Lev, 0.5, &NEVER).expect("runs");
            let shown = m.display().map(|d| d & 0x7f);
            let chars: Vec<char> = level.chars().collect();
            if model.plays_on_board() {
                assert_eq!(
                    shown,
                    [0x38, 0x79, 0, pattern(chars[0])],
                    "{model:?} {level}"
                );
                continue;
            }
            assert_eq!(shown[0], 0x38, "{model:?} {level}: {shown:02x?}");
            assert_eq!(
                shown[2..],
                [pattern(chars[0]), pattern(chars[1])],
                "{model:?} {level}"
            );
            if chars.len() > 2 {
                m.press(Key::Ent, 0.5, &NEVER).expect("runs");
                let time = m.display().map(|d| d & 0x7f);
                let wanted: Vec<u8> = chars[3..].iter().map(|&c| pattern(c)).collect();
                assert_eq!(time[..], wanted[..], "{model:?} {level}");
            }
        }
    }
}

/// A tiny random number generator for the player's moves.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}

/// The player castles on the keypad machines, by the king's move, then moves the castled rook:
/// the machine took the rook's move too. The player develops towards castling.
#[test]
fn the_player_castles() {
    let plan = [
        "e2e4", "g1f3", "f1e2", "f1c4", "f1d3", "f1b5", "e1g1", "f1e1",
    ];
    for model in [
        Model::Mephisto,
        Model::Mephisto1x,
        Model::Junior,
        Model::Mephisto2,
        Model::Esb2o,
    ] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Brikett::new(model, &set, levels(model)[0]);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        let mut moves: Vec<String> = Vec::new();
        let mut castled = false;
        let mut dice = Dice(1);
        for _ in 0..40 {
            if position.is_game_over() {
                break;
            }
            let m = if position.turn() == Color::Black {
                machine
                    .find(&position, &history, &NEVER)
                    .unwrap_or_else(|| panic!("{model:?}: the machine's move after {moves:?}"))
            } else {
                let legal: Vec<Move> = position.legal_moves().into_iter().collect();
                let planned = plan.iter().find_map(|u| {
                    let m = UciMove::from_ascii(u.as_bytes())
                        .ok()?
                        .to_move(&position)
                        .ok()?;
                    let played = moves.iter().any(|p| p == u);
                    (!played && (castled || *u != "f1e1")).then_some(m)
                });
                planned.unwrap_or_else(|| legal[dice.roll(legal.len())])
            };
            if uci(m) == "e1g1" {
                castled = true;
            }
            moves.push(uci(m));
            position.play_unchecked(m);
            history.push(position.clone());
            if moves.iter().any(|p| p == "f1e1") && position.turn() == Color::White {
                break;
            }
        }
        eprintln!("{model:?}: {}", moves.join(" "));
        assert!(
            moves.iter().any(|p| p == "f1e1"),
            "{model:?}: the player could not castle"
        );
    }
}

/// The machine's own promotion: games against random moves until the machine promotes (the
/// keypad machines make a queen; the III tells its piece after INFO 1), then one more move.
#[test]
fn the_machines_promotion_is_read() {
    for model in [Model::Mephisto, Model::Mephisto2, Model::Mephisto3] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut found = false;
        'games: for seed in 0..20 {
            let machine_white = seed % 2 == 0;
            let mut machine = Brikett::new(model, &set, levels(model)[0]);
            let mut dice = Dice(seed * 7919 + 1);
            let mut position = Chess::default();
            let mut history = vec![position.clone()];
            let mut moves: Vec<String> = Vec::new();
            for _ in 0..160 {
                if position.is_game_over() {
                    break;
                }
                let m = if (position.turn() == Color::White) == machine_white {
                    let Some(m) = machine.find(&position, &history, &NEVER) else {
                        break;
                    };
                    assert!(position.is_legal(m), "{model:?}: {}", uci(m));
                    if found {
                        eprintln!("{model:?}: {} then {}", moves.join(" "), uci(m));
                        break 'games;
                    }
                    found = m.is_promotion();
                    m
                } else {
                    let legal: Vec<Move> = position.legal_moves().into_iter().collect();
                    legal[dice.roll(legal.len())]
                };
                moves.push(uci(m));
                position.play_unchecked(m);
                history.push(position.clone());
            }
            found = false;
        }
        assert!(found, "{model:?}: no promotion in 20 games");
    }
}

/// The other side's promotion told to the III on its board, each piece in turn: Mephisto II
/// plays the other side until it promotes; the machine answers, then plays once more.
#[test]
fn the_players_promotion_is_told() {
    let (Some(set), Some(other_set)) = (set_of(Model::Mephisto3), set_of(Model::Mephisto2)) else {
        eprintln!("no ROM for Mephisto3 or Mephisto2: skipped");
        return;
    };
    for (level, other_white) in [("b8 0030", false), ("b8 0030", true), ("b8 0100", true)] {
        let mut other = Brikett::new(Model::Mephisto2, &other_set, level);
        let mut machine = Brikett::new(Model::Mephisto3, &set, levels(Model::Mephisto3)[0]);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for _ in 0..300 {
            if position.is_game_over() {
                break;
            }
            let m = if (position.turn() == Color::White) == other_white {
                let Some(mut m) = other.find(&position, &history, &NEVER) else {
                    break;
                };
                if !m.is_promotion() {
                    m
                } else {
                    for role in [Role::Queen, Role::Knight, Role::Rook, Role::Bishop] {
                        if let Move::Normal { promotion, .. } = &mut m {
                            *promotion = Some(role);
                        }
                        let mut after = position.clone();
                        after.play_unchecked(m);
                        let mut back = history.clone();
                        back.push(after.clone());
                        let mut told = machine.clone();
                        let reply = told
                            .find(&after, &back, &NEVER)
                            .unwrap_or_else(|| panic!("a reply to {}", uci(m)));
                        assert!(after.is_legal(reply));
                        after.play_unchecked(reply);
                        back.push(after.clone());
                        let next = player_move(&after, 0);
                        after.play_unchecked(next);
                        back.push(after.clone());
                        let more = told
                            .find(&after, &back, &NEVER)
                            .unwrap_or_else(|| panic!("a move after {}", uci(m)));
                        assert!(after.is_legal(more));
                        eprintln!("{}: {} then {}", uci(m), uci(reply), uci(more));
                    }
                    return;
                }
            } else {
                let Some(m) = machine.find(&position, &history, &NEVER) else {
                    break;
                };
                m
            };
            position.play_unchecked(m);
            history.push(position.clone());
        }
    }
    panic!("Mephisto II did not promote");
}

/// The machine's speed: machine seconds per host second, thinking at the deepest level of the
/// table about the player's first move, 1. a3.
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        machine.run(1.0, &NEVER).expect("runs");
        machine.press(Key::Cl, 0.5, &NEVER).expect("runs");
        let deep = levels(model).last().copied().unwrap_or("a7");
        machine.set_level(deep, &NEVER).expect("runs");
        machine.run(1.0, &NEVER).expect("runs");
        if model.plays_on_board() {
            machine
                .set_square(Square::A2, false, 1.0, &NEVER)
                .expect("runs");
            machine
                .set_square(Square::A3, true, 1.0, &NEVER)
                .expect("runs");
        } else {
            for key in [Key::A1, Key::B2, Key::A1, Key::C3, Key::Info] {
                machine.press(key, 0.5, &NEVER).expect("runs");
            }
        }
        let start = std::time::Instant::now();
        let before = machine.seconds();
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!(
            "{model:?}: {:.0} machine seconds in {host:.2} s: {:.0}× real time ({})",
            machine.seconds() - before,
            (machine.seconds() - before) / host,
            machine.display_text()
        );
    }
}
