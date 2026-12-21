//! The Mephistos with the two-line display (the 16 and 32 bit modules, the Genius, the
//! tournament machines, the Berlins) with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say
//! so and pass. `MODELS=van32,berl16` limits the tests to some sets.

use femtochess_retro::modular::{Machine, Model, Modular};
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
    let zip = std::fs::read(dir.join(format!("{}.zip", rom::archive_set(model.set())))).ok()?;
    rom::load_set(&zip, model.set())
}

#[test]
fn the_24_mhz_berlins_only_share_the_london_archive() {
    for (original, set, archive) in [
        (Model::Berl16, "berl16_oc", "berl16_oc"),
        (Model::Berl16a, "berl16a_oc", "berl16a_oc"),
        (Model::Berl16l, "berl16l_oc", "berl16l"),
    ] {
        let model = Model::of_set(set).expect(set);
        assert_eq!(model.clock(), 2 * original.clock());
        assert!(model.name().contains("24 MHz"));
        assert_eq!(rom::archive_set(set), archive);
        let chips = |id: &str| {
            rom::set_files(id)
                .map(|chip| chip.sha256)
                .collect::<Vec<_>>()
        };
        assert_eq!(chips(set).len(), 2);
        assert_eq!(
            chips(set) == chips(original.set()),
            original == Model::Berl16l
        );
    }
}

const MODULES_24: [(Model, Model); 6] = [
    (Model::Port32, Model::Port32Oc),
    (Model::Port32a, Model::Port32aOc),
    (Model::Port32b, Model::Port32bOc),
    (Model::Lyon32, Model::Lyon32Oc),
    (Model::Van32, Model::Van32Oc),
    (Model::Lond32, Model::Lond32Oc),
];

#[test]
fn the_24_mhz_modules_require_their_own_programs() {
    for (original, fast) in MODULES_24 {
        assert_eq!(Model::of_set(fast.set()), Some(fast));
        assert_eq!(fast.clock(), 2 * original.clock());
        assert_eq!(rom::archive_set(fast.set()), fast.set());
        let old = rom::set_files(original.set()).next().expect("standard ROM");
        let new = rom::set_files(fast.set()).next().expect("24 MHz ROM");
        assert_eq!(old.file, new.file);
        assert_ne!(old.sha256, new.sha256);
        assert_eq!(fast.name(), new.name);
    }
}

const GENIUS_66: [(Model, Model); 3] = [
    (Model::Gen32, Model::Gen32Oc),
    (Model::Gen32a, Model::Gen32aOc),
    (Model::Gen32l, Model::Gen32lOc),
];

#[test]
fn the_66_mhz_genius_modules_share_their_original_programs() {
    for (original, fast) in GENIUS_66 {
        assert_eq!(Model::of_set(fast.set()), Some(fast));
        assert_eq!(fast.clock(), 2 * original.clock());
        assert_eq!(rom::archive_set(fast.set()), original.set());
        assert!(fast.name().contains("66 MHz"));
    }
}

#[test]
fn accelerated_module_clocks_tick_once_per_second() {
    use femtochess_retro::follow::Hands;
    use femtochess_retro::modular::Button::{Cl, Down, Ent, Right};
    for (_, model) in MODULES_24.into_iter().chain(GENIUS_66) {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &model.image(&set));
        machine.wait_ready(&NEVER).expect("boot");
        for key in [Cl, Cl, Ent, Right, Right, Right, Down] {
            machine.press(key, 0.6, &NEVER).expect("clock display");
        }
        let mut position = Chess::default();
        let mv = UciMove::from_ascii(b"e2e4")
            .expect("e4")
            .to_move(&position)
            .expect("legal");
        machine.play(&position, mv, &NEVER).expect("1.e4");
        position.play_unchecked(mv);
        let reply = machine.answer(&position, &NEVER).expect("book reply");
        assert!(position.is_legal(reply));
        // Portorose counts down from five minutes. Later modules count up.
        let (before, after) = if model.set().starts_with("port") {
            ("S: 59 Z/00:04;59", "S: 59 Z/00:04;51")
        } else {
            ("S1 00;01 00;01", "S1 00;09 00;09")
        };
        assert!(
            machine.text().contains(before),
            "{model:?} {}",
            machine.text()
        );
        machine.run(8.0, &NEVER).expect("player clock");
        assert!(
            machine.text().contains(after),
            "{model:?} {}",
            machine.text()
        );
    }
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
        | Model::Port32Oc
        | Model::Port32aOc
        | Model::Port32bOc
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
        position.play_unchecked(m);
        history.push(position.clone());
    }
    (history, moves)
}

/// Check the ROM's own clock. Matching CPU cycles alone cannot tell
/// whether its timer divisors and the board interrupt rate agree.
#[test]
fn the_24_mhz_berlins_count_real_seconds_on_the_lcd() {
    use femtochess_retro::modular::Button::{Cl, Down, Ent, Right};
    use shakmaty::Square::{A3, B1, E5, E7};

    for model in [Model::Berl16Oc, Model::Berl16aOc, Model::Berl16lOc] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut m = Machine::new(model, &model.image(&set));
        m.wait_ready(&NEVER).expect("boot");
        assert!(m.set_level("NORML 05", &NEVER).expect("level"));
        // Select the clocks, then enter 1.Na3 and acknowledge 1...e5.
        for key in [Cl, Cl, Ent, Right, Right, Right, Down] {
            m.press(key, 0.6, &NEVER).expect("clock display");
        }
        for square in [B1, A3] {
            m.press_square(square, 0.55, &NEVER).expect("1.Na3");
        }
        m.run(1.0, &NEVER).expect("book reply");
        for square in [E7, E5] {
            m.press_square(square, 0.55, &NEVER).expect("1...e5");
        }
        m.run(14.0, &NEVER).expect("player clock");
        assert!(
            m.text().contains("S1 00;14 00;14"),
            "{model:?} {}",
            m.text()
        );
    }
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
    for model in [
        Model::Van16,
        Model::Port32Oc,
        Model::Lyon32Oc,
        Model::Van32Oc,
        Model::Lond32Oc,
        Model::Gen32Oc,
        Model::Gen32aOc,
        Model::Gen32lOc,
        Model::Berl16,
        Model::Berl16Oc,
        Model::Berl16aOc,
        Model::Berl16lOc,
    ] {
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

/// The player castles (king and rook moved on the magnet board, their four squares pressed on
/// the Berlin's), and the machine answers.
#[test]
fn the_players_castling_is_followed() {
    for model in [
        Model::Van16,
        Model::Port32Oc,
        Model::Lyon32Oc,
        Model::Van32Oc,
        Model::Lond32Oc,
        Model::Gen32Oc,
        Model::Gen32aOc,
        Model::Gen32lOc,
        Model::Berl16,
        Model::Berl16Oc,
        Model::Berl16aOc,
        Model::Berl16lOc,
    ] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Modular::new(model, &set, levels(model)[0]);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        let mut moves = Vec::new();
        for white in ["g1f3", "g2g3", "f1g2", "e1g1", "d2d3"] {
            let m = UciMove::from_ascii(white.as_bytes())
                .ok()
                .and_then(|u| u.to_move(&position).ok())
                .unwrap_or_else(|| player_move(&position, 0));
            moves.push(uci(m));
            position.play_unchecked(m);
            history.push(position.clone());
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| {
                    panic!("{model:?}: the machine's move after {}", moves.join(" "))
                });
            moves.push(uci(m));
            position.play_unchecked(m);
            history.push(position.clone());
        }
        eprintln!("{model:?}: {}", moves.join(" "));
        assert!(moves.contains(&"e1g1".to_string()), "{model:?}: {moves:?}");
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
