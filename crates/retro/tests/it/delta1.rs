//! SciSys's Delta-1.

use crate::support::play::{Find, engine_at};
use crate::support::{keyed, roms};
use femtochess_engines::Engine;
use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::saitek::delta1::{Key, Machine, Model};
use femtochess_retro::rom::VerifiedSet;
use keyed::{NEVER, game, player_move};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first: the
/// time a move, `HHMMSS`.
const LEVELS: [&str; 8] = [
    "000005", "000010", "000015", "000030", "000100", "000300", "000500", "001000",
];

fn engine(set: &VerifiedSet) -> Box<dyn Engine> {
    engine_at(set, LEVELS[0])
}

/// The machine plays both sides, at its quickest level (5 s a move).
#[test]
#[ignore = "needs the ROMs"]
fn the_machine_plays_both_sides() {
    let set = roms::load(Model::Delta1.set());
    let start = std::time::Instant::now();
    let mut machine = engine(&set);
    let (_, moves) = game(&mut |p, h| machine.find(p, h), false, 12, player_move);
    eprintln!("as Black: {}", moves.join(" "));
    let mut machine = engine(&set);
    let (_, moves) = game(&mut |p, h| machine.find(p, h), true, 8, player_move);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// The digits 0 to 9.
const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

/// Every level of the table is taken: Time Set shows it again, minutes and seconds.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    let set = roms::load(Model::Delta1.set());
    let fresh = Machine::new(Model::Delta1, &set);
    for level in LEVELS {
        let mut m = fresh.clone();
        m.run(0.5, &NEVER).expect("runs");
        m.new_game(0.5, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        m.set_level(level, &NEVER).expect("runs");
        m.press(Key::TimeSet, 0.5, &NEVER).expect("runs");
        m.display();
        m.run(0.25, &NEVER).expect("runs");
        let shown = m.display();
        let expected: Vec<u8> = level[2..]
            .bytes()
            .map(|b| DIGITS[usize::from(b - b'0')])
            .collect();
        assert_eq!(shown.to_vec(), expected, "level {level}: {shown:02x?}");
        m.press(Key::Enter, 0.5, &NEVER).expect("runs");
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::Delta1.set());
    let mut machine = engine(&set);
    keyed::takeback(&mut |p, h| machine.find(p, h));
}

/// The machine's own promotion, read on its display (a queen), the game going on after it.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_read() {
    let set = roms::load(Model::Delta1.set());
    let mut machine = engine(&set);
    let (promoted, moves) = keyed::promotion(&mut |p, h| machine.find(p, h), 200);
    eprintln!("{}", moves.join(" "));
    assert!(promoted.is_some(), "no promotion");
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
#[ignore = "needs the ROMs"]
fn speed() {
    let set = roms::load(Model::Delta1.set());
    let mut m = Machine::new(Model::Delta1, &set);
    m.run(0.5, &NEVER).expect("runs");
    m.new_game(0.5, &NEVER).expect("runs");
    m.run(1.0, &NEVER).expect("runs");
    m.set_level(LEVELS[0], &NEVER).expect("runs");
    let start = std::time::Instant::now();
    let before = m.seconds();
    m.press(Key::ChangeColor, 0.5, &NEVER).expect("runs");
    m.press(Key::Enter, 0.5, &NEVER).expect("runs");
    m.run(600.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    let machine = m.seconds() - before;
    eprintln!(
        "{machine:.0} machine seconds in {host:.2} s: {:.0}× real time",
        machine / host
    );
}
