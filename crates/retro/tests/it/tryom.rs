//! Tryom's Electronic Chess.

use crate::support::play::{Find, engine_at};
use crate::support::{keyed, roms};
use femtochess_engines::Engine;
use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::other::tryom::{Key, Machine, Model};
use femtochess_retro::rom::VerifiedSet;
use keyed::{NEVER, game, player_move};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 3] = ["1", "6", "7"];

fn engine(set: &VerifiedSet) -> Box<dyn Engine> {
    engine_at(set, LEVELS[0])
}

/// The machine plays both sides, at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn the_machine_plays_both_sides() {
    let set = roms::load(Model::Tryom.set());
    let start = std::time::Instant::now();
    let mut machine = engine(&set);
    let (_, moves) = game(&mut |p, h| machine.find(p, h), false, 12, player_move);
    eprintln!("as Black: {}", moves.join(" "));
    let mut machine = engine(&set);
    let (_, moves) = game(&mut |p, h| machine.find(p, h), true, 8, player_move);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// The machine's time on a2a3 at `level`: seconds until it shows its move.
fn time_to_answer(fresh: &Machine, level: u8) -> f64 {
    let mut m = fresh.clone();
    m.run(1.0, &NEVER).expect("runs");
    m.set_level(level, &NEVER).expect("runs");
    m.run(0.5, &NEVER).expect("runs");
    for key in [Key::A, Key::Two, Key::A, Key::Three, Key::Ply] {
        m.press(key, 0.5, &NEVER).expect("runs");
    }
    let start = m.seconds();
    m.display();
    while m.seconds() - start < 3600.0 {
        m.run(0.25, &NEVER).expect("runs");
        // A move: two letters.
        let files = [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x3d, 0x76];
        let d = m.display();
        if files.contains(&d[2]) && files.contains(&d[4]) {
            break;
        }
    }
    m.seconds() - start
}

/// Every level of the table is taken: the machine thinks longer at each (the machine does not
/// show its level).
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    let set = roms::load(Model::Tryom.set());
    let fresh = Machine::new(Model::Tryom, &set);
    let mut last = 0.0;
    for level in LEVELS {
        let time = time_to_answer(&fresh, level.parse().expect("a number"));
        eprintln!("level {level}: {time:.1} s");
        assert!(time > last, "level {level}: {time:.1} s");
        last = time;
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::Tryom.set());
    let mut machine = engine(&set);
    keyed::takeback(&mut |p, h| machine.find(p, h));
}

/// The machine's own promotion, read on its display (a queen), the game going on after it.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_read() {
    let set = roms::load(Model::Tryom.set());
    let mut machine = engine(&set);
    let (promoted, moves) = keyed::promotion(&mut |p, h| machine.find(p, h), 200);
    eprintln!("{}", moves.join(" "));
    assert!(promoted.is_some(), "no promotion");
}

/// The machine's speed: machine seconds per host second, thinking at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn speed() {
    let set = roms::load(Model::Tryom.set());
    let mut m = Machine::new(Model::Tryom, &set);
    m.run(1.0, &NEVER).expect("runs");
    m.set_level(1, &NEVER).expect("runs");
    let start = std::time::Instant::now();
    let before = m.seconds();
    m.press(Key::Wsd, 0.5, &NEVER).expect("runs");
    m.press(Key::Ply, 0.5, &NEVER).expect("runs");
    m.run(600.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    let machine = m.seconds() - before;
    eprintln!(
        "{machine:.0} machine seconds in {host:.2} s: {:.0}× real time",
        machine / host
    );
}
