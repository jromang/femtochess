//! Novag's Micro Chess with the user's ROM: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without it the tests say so and pass.

mod keyed;

use femtochess_retro::nmicro::{Key, Machine, MicroChess, Model};
use keyed::{NEVER, game, player_move, set_of};
use shakmaty::{Rank, Square};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 7] = ["1", "2", "3", "4", "7", "5", "6"];

fn engine(set: &[u8]) -> MicroChess {
    MicroChess::new(Model::MicroChess, set, LEVELS[0])
}

/// The machine plays both sides, at its quickest level.
#[test]
fn the_machine_plays_both_sides() {
    let Some(set) = set_of(Model::MicroChess.set()) else {
        eprintln!("no ROM for the Micro Chess: skipped");
        return;
    };
    let start = std::time::Instant::now();
    let mut machine = engine(&set);
    let (_, moves) = game(
        &mut |p, h| machine.find(p, h, &NEVER),
        false,
        12,
        player_move,
    );
    eprintln!("as Black: {}", moves.join(" "));
    let mut machine = engine(&set);
    let (_, moves) = game(&mut |p, h| machine.find(p, h, &NEVER), true, 8, player_move);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// Every level of the table is taken: Level shows it, the LEDs of the first ranks up to it.
#[test]
fn every_level_is_taken() {
    let Some(set) = set_of(Model::MicroChess.set()) else {
        eprintln!("no ROM for the Micro Chess: skipped");
        return;
    };
    let fresh = Machine::new(Model::MicroChess, &set);
    for level in LEVELS {
        let n: usize = level.parse().expect("a number");
        let mut m = fresh.clone();
        m.run(1.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 0.5, &NEVER).expect("runs");
        m.run(0.5, &NEVER).expect("runs");
        m.set_level(n as u8, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        m.press(Key::Level, 0.5, &NEVER).expect("runs");
        m.leds();
        m.run(1.0, &NEVER).expect("runs");
        let leds = m.leds();
        let duty: Vec<f32> = Rank::ALL.iter().map(|&r| leds.rank(r)).collect();
        let brightest = duty.iter().fold(0f32, |a, &b| a.max(b));
        let lit: Vec<usize> = (0..8)
            .filter(|&r| brightest > 0.0 && duty[r] * 3.0 >= brightest)
            .collect();
        assert_eq!(lit, (0..n).collect::<Vec<_>>(), "level {level}: {duty:.2?}");
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set_of(Model::MicroChess.set()) else {
        eprintln!("no ROM for the Micro Chess: skipped");
        return;
    };
    let mut machine = engine(&set);
    keyed::takeback(&mut |p, h| machine.find(p, h, &NEVER));
}

/// The machine's own promotion (a queen), the game going on after it.
#[test]
fn the_machines_promotion_is_read() {
    let Some(set) = set_of(Model::MicroChess.set()) else {
        eprintln!("no ROM for the Micro Chess: skipped");
        return;
    };
    let mut machine = engine(&set);
    let (promoted, moves) = keyed::promotion(&mut |p, h| machine.find(p, h, &NEVER), 200);
    eprintln!("{}", moves.join(" "));
    assert!(promoted.is_some(), "no promotion");
}

/// The machine's speed: machine seconds per host second, thinking at its quickest level.
#[test]
fn speed() {
    let Some(set) = set_of(Model::MicroChess.set()) else {
        eprintln!("no ROM for the Micro Chess: skipped");
        return;
    };
    let mut m = Machine::new(Model::MicroChess, &set);
    m.run(1.0, &NEVER).expect("runs");
    m.press(Key::NewGame, 0.5, &NEVER).expect("runs");
    m.run(0.5, &NEVER).expect("runs");
    m.set_level(1, &NEVER).expect("runs");
    m.run(1.0, &NEVER).expect("runs");
    let start = std::time::Instant::now();
    let before = m.seconds();
    for square in [Square::A2, Square::A3] {
        m.press_square(square, 1.0, &NEVER).expect("runs");
    }
    m.run(600.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    let machine = m.seconds() - before;
    eprintln!(
        "{machine:.0} machine seconds in {host:.2} s: {:.0}× real time",
        machine / host
    );
}
