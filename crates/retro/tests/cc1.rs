//! Fidelity's first Chess Challengers on an 8080 (the Chess Challenger, its upgraded version,
//! the UCC10) with the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::cc1::{FirstChallenger, Key, Machine, Model};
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

const NEVER: fn() -> bool = || false;

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Cc1 | Model::Cc1Modified => &[""],
        Model::Cc3 => &["1", "2", "3"],
        Model::Cc10c => &["1", "2", "3", "4", "5", "6", "7", "8"],
    }
}

fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

/// The player's move: the first legal one in UCI order, shifted by the ply; never an
/// underpromotion, which these machines cannot be given.
fn player_move(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position
        .legal_moves()
        .into_iter()
        .filter(|m| m.promotion().is_none_or(|r| r == shakmaty::Role::Queen))
        .collect();
    moves.sort_by_key(|m| uci(*m));
    moves[(ply * 5) % moves.len()]
}

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(
    machine: &mut FirstChallenger,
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

#[test]
fn the_two_cc1_programs_have_distinct_roms() {
    let modified = Model::of_set("cc1x").expect("modified Challenger");
    assert_eq!(modified, Model::Cc1Modified);
    let chip = rom::set_files(modified.set()).next().expect("modified ROM");
    let original = rom::set_files(Model::Cc1.set()).next().expect("CC1 ROM");
    assert_eq!(chip.name, modified.name());
    assert_eq!(chip.file, original.file);
    assert_eq!(chip.size, 2048);
    assert_ne!(chip.sha256, original.sha256);
}

/// The same 1.Na3 keypad input produces 1...d5 in two different notations.
#[test]
fn the_modified_challenger_displays_conventional_coordinates() {
    for (model, digits) in [
        (Model::Cc1, [0x66, 0x6f, 0x66, 0x79]),         // 4G4E
        (Model::Cc1Modified, [0x5e, 0x07, 0x5e, 0x6d]), // d7d5
    ] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        machine.run(0.5, &NEVER).expect("runs");
        machine.reset(1.0, &NEVER).expect("runs");
        machine.run(1.0, &NEVER).expect("runs");
        for key in [2, 1, 1, 3] {
            machine.press(Key::Number(key), 0.5, &NEVER).expect("runs");
        }
        machine.press(Key::Enter, 0.5, &NEVER).expect("runs");
        machine.run(4.0, &NEVER).expect("runs");
        machine.display();
        machine.run(1.0, &NEVER).expect("runs");
        assert_eq!(machine.display(), digits, "{model:?}");
    }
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
        let (_, moves) = game(&mut FirstChallenger::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut FirstChallenger::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: LV shows it on the last digit.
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
            m.run(0.5, &NEVER).expect("runs");
            m.reset(1.0, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            assert!(
                m.set_level(level, &NEVER).expect("runs"),
                "{model:?} {level}"
            );
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Cc1, Model::Cc1Modified, Model::Cc3] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = FirstChallenger::new(model, &set, "1");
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

/// The machine's speed: machine seconds per host second, thinking at a long level.
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        machine.run(1.0, &NEVER).expect("runs");
        machine.set_level("3", &NEVER).expect("runs");
        let start = std::time::Instant::now();
        // 1. h2h3 by the player, the machine thinks.
        for k in [8, 2, 8, 3] {
            machine.press(Key::Number(k), 0.5, &NEVER).expect("runs");
        }
        machine.press(Key::Enter, 0.5, &NEVER).expect("runs");
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!(
            "{model:?}: 62.5 machine seconds in {host:.2} s: {:.1}× real time",
            62.5 / host
        );
    }
}

/// The player castles kingside, then moves the rook from f1: the machine, playing Black,
/// follows (its board has the rook where it went).
#[test]
fn the_players_castling_is_followed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = FirstChallenger::new(model, &set, levels(model)[0]);
        let plan = [
            "e2e4", "g1f3", "f1c4", "f1e2", "f1d3", "f1b5", "e1g1", "f1e1",
        ];
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        let mut moves: Vec<String> = Vec::new();
        for ply in 0..16 {
            if position.is_game_over() || moves.iter().any(|m| m == "f1e1") {
                break;
            }
            let m = if position.turn() == Color::Black {
                let m = machine
                    .find(&position, &history, &NEVER)
                    .unwrap_or_else(|| {
                        panic!("{model:?}: the machine's move after {}", moves.join(" "))
                    });
                assert!(position.is_legal(m), "{}", uci(m));
                m
            } else {
                plan.iter()
                    .filter(|p| !moves.contains(&p.to_string()))
                    .find_map(|p| {
                        UciMove::from_ascii(p.as_bytes())
                            .ok()?
                            .to_move(&position)
                            .ok()
                    })
                    .unwrap_or_else(|| player_move(&position, ply))
            };
            moves.push(uci(m));
            position.play_unchecked(m);
            history.push(position.clone());
        }
        eprintln!("{model:?}: {}", moves.join(" "));
        assert!(moves.iter().any(|m| m == "e1g1"), "{model:?}: no castling");
        if moves.iter().any(|m| m == "f1e1") && !position.is_game_over() {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("{model:?}: no move after the rook's"));
            assert!(position.is_legal(m));
        }
    }
}
