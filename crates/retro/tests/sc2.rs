//! The SC 2 and the SLC 1 with the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::rom;
use femtochess_retro::sc2::{Key, Machine, Model, Sc2};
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
        Model::Lc80E => &["0", "1", "2", "3", "4", "5"],
        Model::Poly880S => &["1", "2", "4", "3", "8", "5", "7"],
        Model::Slc1 | Model::Slc1A => &["1", "2", "3", "4", "8", "7", "5"],
        _ => &["1", "2", "3", "4", "5", "6", "7"],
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
fn game(machine: &mut Sc2, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        let (_, moves) = game(&mut Sc2::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Sc2::new(model, &set, first), true, 8);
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
            m.start(&NEVER).expect("starts");
            assert!(
                m.set_level(level, &NEVER).expect("runs"),
                "{model:?} {level}"
            );
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Sc2, Model::Slc1A, Model::Lc80E, Model::Poly880S] {
        let Some(set) = set_of(model) else {
            continue;
        };
        let mut machine = Sc2::new(model, &set, levels(model)[0]);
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
fn archive_aliases_resolve_to_one_machine_and_one_set_of_chips() {
    for (alias, model) in [
        ("sc80", Model::Lc80E),
        ("sc880", Model::Poly880S),
        ("slc10", Model::Poly880S),
    ] {
        assert_eq!(Model::of_set(alias), Some(model));
        let chips = |s| rom::set_files(s).map(|r| r.sha256).collect::<Vec<_>>();
        assert_eq!(chips(alias), chips(model.set()));
        assert!(!chips(alias).is_empty());
    }
    let bios = |s| rom::set_files(s).map(|r| r.crc32).collect::<Vec<_>>();
    assert_eq!(bios("slc1"), [0x06d3_2967]);
    assert_eq!(bios("slc1a"), [0x1f12_2a85]);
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
        machine.start(&NEVER).expect("starts");
        machine.set_level("5", &NEVER).expect("runs");
        let before = machine.seconds();
        let start = std::time::Instant::now();
        // 1. h2h3 by the player, the machine thinks.
        for k in [8, 2, 8, 3] {
            machine.press(Key::Number(k), 1.0, &NEVER).expect("runs");
        }
        machine.press(Key::Enter, 1.0, &NEVER).expect("runs");
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        let seconds = machine.seconds() - before;
        eprintln!(
            "{model:?}: {seconds:.0} machine seconds in {host:.2} s: {:.1}× real time",
            seconds / host
        );
    }
}

/// The player castles kingside, then moves the rook from f1: the machine, playing Black,
/// follows (its board has the rook where it went).
#[test]
fn the_players_castling_is_followed() {
    for model in [
        Model::Sc2,
        Model::Slc1,
        Model::Slc1A,
        Model::Lc80E,
        Model::Poly880S,
    ] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Sc2::new(model, &set, levels(model)[0]);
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
