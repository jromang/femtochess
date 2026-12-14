//! Applied Concepts' Boris and Boris Diplomat with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say
//! so and pass.

mod keyed;

use std::time::Duration;

use femtochess_engines::{Engine, Limits};
use femtochess_retro::boris::{Boris, Key, Machine, Model};
use keyed::{NEVER, game, player_move, set_of};
use shakmaty::{Chess, Position};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first: the
/// time a move, `HHMMSS` (his analysis level left out).
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::BorisRev00 => &["5", "15", "30", "100", "200", "300", "500", "1000"],
        _ => &[
            "000005", "000010", "000015", "000030", "000100", "000300", "000500", "001000",
        ],
    }
}

fn engine(model: Model, set: &[u8]) -> Boris {
    Boris::new(model, set, levels(model)[0])
}

/// Every model plays both sides, at its quickest level (5 s a move).
#[test]
fn the_machines_play_both_sides() {
    for model in Model::ALL {
        let Some(set) = set_of(model.set()) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let mut machine = engine(model, &set);
        let (_, moves) = game(
            &mut |p, h| machine.find(p, h, &NEVER),
            false,
            12,
            player_move,
        );
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let mut machine = engine(model, &set);
        let (_, moves) = game(&mut |p, h| machine.find(p, h, &NEVER), true, 8, player_move);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The 16-segment digits 0 to 8 of Boris, the 7-segment ones of the Diplomat.
fn digit(model: Model, n: u8) -> u16 {
    let boris = [
        0x00ff, 0x0c31, 0x0377, 0x023f, 0x038c, 0x03bb, 0x03fb, 0x4803, 0x03ff,
    ];
    let seven = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];
    match model {
        Model::Diplomat => seven[usize::from(n)],
        _ => boris[usize::from(n)],
    }
}

/// Every level of the table is taken: Set shows it again, hours, minutes and seconds.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model.set()) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &set);
        for level in levels(model) {
            let mut m = fresh.clone();
            m.run(12.0, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
            m.press(Key::Set9, 0.5, &NEVER).expect("runs");
            m.display();
            m.run(0.5, &NEVER).expect("runs");
            let shown = m.display();
            let digits: Vec<u8> = format!("{level:0>6}").bytes().map(|b| b - b'0').collect();
            // Left to right: Boris's digits 7 to 0, the Diplomat's 0 to 7, a mark between pairs.
            let places = match model {
                Model::Diplomat => [0, 1, 3, 4, 6, 7],
                _ => [7, 6, 4, 3, 1, 0],
            };
            for (place, &d) in places.iter().zip(&digits) {
                assert_eq!(
                    shown[*place],
                    digit(model, d),
                    "{model:?} level {level}: {shown:04x?}"
                );
            }
            m.press(Key::Enter, 0.5, &NEVER).expect("runs");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in Model::ALL {
        let Some(set) = set_of(model.set()) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = engine(model, &set);
        keyed::takeback(&mut |p, h| machine.find(p, h, &NEVER));
    }
}

/// The machine's own promotion, read on its display (a queen: Boris knows no other), the game
/// going on after it.
#[test]
fn the_machines_promotion_is_read() {
    for model in Model::ALL {
        let Some(set) = set_of(model.set()) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = engine(model, &set);
        let (promoted, moves) = keyed::promotion(&mut |p, h| machine.find(p, h, &NEVER), 200);
        eprintln!("{model:?}: {}", moves.join(" "));
        assert!(promoted.is_some(), "{model:?} did not promote");
    }
}

/// The engine gives up on a machine that thinks longer than the game's clocks allow: Boris at
/// ten minutes a move, the game at five seconds a move (170 s of the machine's time at most), has
/// no move; without clocks, it thinks its ten minutes and answers.
#[test]
fn the_engine_gives_up_past_the_clocks() {
    let quick = Limits {
        movetime: Some(Duration::from_secs(5)),
        ..Limits::default()
    };
    let start = Chess::default();
    let mut position = start.clone();
    position.play_unchecked(player_move(&start, 0));
    let history = [start, position.clone()];
    for model in Model::ALL {
        let Some(set) = set_of(model.set()) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let slowest = levels(model)[levels(model).len() - 1];
        let mut machine = Boris::new(model, &set, slowest);
        let host = std::time::Instant::now();
        assert!(
            machine.go(&position, &history, &quick).is_none(),
            "{model:?}"
        );
        eprintln!("{model:?}: gave up in {:.2?}", host.elapsed());
        let mut machine = Boris::new(model, &set, slowest);
        let host = std::time::Instant::now();
        let found = machine.go(&position, &history, &Limits::default());
        assert!(found.is_some(), "{model:?}");
        eprintln!("{model:?}: answered in {:.2?}", host.elapsed());
    }
}

/// The machines' speed: machine seconds per host second, thinking at 5 s a move.
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model.set()) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut m = Machine::new(model, &set);
        m.run(12.0, &NEVER).expect("runs");
        m.set_level(levels(model)[0], &NEVER).expect("runs");
        let start = std::time::Instant::now();
        let before = m.seconds();
        m.press(Key::BlackWhite, 0.5, &NEVER).expect("runs");
        m.press(Key::Enter, 0.5, &NEVER).expect("runs");
        m.run(600.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        let machine = m.seconds() - before;
        eprintln!(
            "{model:?}: {machine:.0} machine seconds in {host:.2} s: {:.0}× real time",
            machine / host
        );
    }
}
