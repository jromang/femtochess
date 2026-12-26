//! DataCash's CompuChess and Second Edition, Novag's MK I and Conic's Computer Chess.

use crate::support::play::{Find, engine_at};
use crate::support::{keyed, roms};
use femtochess_engines::Engine;
use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::other::compuchess::{Key, Machine, Model};
use femtochess_retro::rom::VerifiedSet;
use keyed::{NEVER, game, player_move};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::SecondEdition => &["2", "3", "4", "5"],
        Model::Conic => &["1", "2", "3", "4"],
        _ => &["1", "2", "3", "4", "5"],
    }
}

fn engine(model: Model, set: &VerifiedSet) -> Box<dyn Engine> {
    engine_at(set, levels(model)[0])
}

/// Every model plays both sides, at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_play_both_sides() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let mut machine = engine(model, &set);
        let (_, moves) = game(&mut |p, h| machine.find(p, h), false, 12, player_move);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let mut machine = engine(model, &set);
        let (_, moves) = game(&mut |p, h| machine.find(p, h), true, 8, player_move);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The digits 1 to 8.
const DIGITS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];

/// Every level of the table is taken: the machine shows it while it thinks.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let fresh = Machine::new(model, &set);
        let play = if model == Model::Conic {
            Key::H
        } else {
            Key::D
        };
        for level in levels(model) {
            let n: u8 = level.parse().expect("a number");
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.set_level(n, &NEVER).expect("runs");
            // a2a3, Play; the level shows while the machine thinks.
            for key in [Key::A, Key::Two, Key::A, Key::Three] {
                m.press(key, 0.5, &NEVER).expect("runs");
            }
            m.press(play, 0.15, &NEVER).expect("runs");
            m.display();
            let mut seen = Vec::new();
            for _ in 0..50 {
                m.run(0.01, &NEVER).expect("runs");
                seen.push(m.display()[0] & 0x7f);
            }
            assert!(
                seen.contains(&DIGITS[usize::from(n - 1)]),
                "{model:?} level {level}: {seen:02x?}"
            );
        }
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut machine = engine(model, &set);
        keyed::takeback(&mut |p, h| machine.find(p, h));
    }
}

/// The machine's own promotion, read on its display (a queen), the game going on after it.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_read() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut machine = engine(model, &set);
        let (promoted, moves) = keyed::promotion(&mut |p, h| machine.find(p, h), 200);
        eprintln!("{model:?}: {}", moves.join(" "));
        assert!(promoted.is_some(), "{model:?} did not promote");
    }
}

/// The machines' speed: machine seconds per host second, thinking at the quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn speed() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let mut m = Machine::new(model, &set);
        m.run(1.0, &NEVER).expect("runs");
        m.set_level(levels(model)[0].parse().expect("a number"), &NEVER)
            .expect("runs");
        let play = if model == Model::Conic {
            Key::H
        } else {
            Key::D
        };
        let start = std::time::Instant::now();
        let before = m.seconds();
        for key in [Key::E, Key::Two, Key::E, Key::Four, play] {
            m.press(key, 0.5, &NEVER).expect("runs");
        }
        m.run(600.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        let machine = m.seconds() - before;
        eprintln!(
            "{model:?}: {machine:.0} machine seconds in {host:.2} s: {:.0}× real time",
            machine / host
        );
    }
}
