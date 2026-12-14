//! SciSys's Chess Partner 2000 with the user's ROM: `$FEMTOCHESS_ROMS`, else the simulator's
//! card (`~/.local/share/femtochess/sd/engines/retro`). Without it the tests say so and pass.

mod keyed;

use femtochess_retro::cp2000::{ChessPartner, Key, Machine, Model};
use keyed::{NEVER, game, player_move, set_of};
use shakmaty::Square;

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 7] = ["1", "2", "3", "4", "5", "6", "7"];

fn engine(set: &[u8]) -> ChessPartner {
    ChessPartner::new(Model::ChessPartner2000, set, LEVELS[0])
}

/// The machine plays both sides, at its quickest level.
#[test]
fn the_machine_plays_both_sides() {
    let Some(set) = set_of(Model::ChessPartner2000.set()) else {
        eprintln!("no ROM for the Chess Partner 2000: skipped");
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

/// The digits 1 to 8.
const DIGITS: [u8; 8] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f];

/// Every level of the table is taken: Level shows it (`L--n`).
#[test]
fn every_level_is_taken() {
    let Some(set) = set_of(Model::ChessPartner2000.set()) else {
        eprintln!("no ROM for the Chess Partner 2000: skipped");
        return;
    };
    let fresh = Machine::new(Model::ChessPartner2000, &set);
    for level in LEVELS {
        let n: u8 = level.parse().expect("a number");
        let mut m = fresh.clone();
        m.run(1.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        m.set_level(n, &NEVER).expect("runs");
        m.press(Key::Level, 1.0, &NEVER).expect("runs");
        m.display();
        m.run(0.25, &NEVER).expect("runs");
        let shown = m.display();
        assert_eq!(
            shown,
            [0x38, 0x40, 0x40, DIGITS[usize::from(n - 1)]],
            "level {level}: {shown:02x?}"
        );
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set_of(Model::ChessPartner2000.set()) else {
        eprintln!("no ROM for the Chess Partner 2000: skipped");
        return;
    };
    let mut machine = engine(&set);
    keyed::takeback(&mut |p, h| machine.find(p, h, &NEVER));
}

/// The machine's own promotion, read on its display (a queen), the game going on after it.
#[test]
fn the_machines_promotion_is_read() {
    let Some(set) = set_of(Model::ChessPartner2000.set()) else {
        eprintln!("no ROM for the Chess Partner 2000: skipped");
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
    let Some(set) = set_of(Model::ChessPartner2000.set()) else {
        eprintln!("no ROM for the Chess Partner 2000: skipped");
        return;
    };
    let mut m = Machine::new(Model::ChessPartner2000, &set);
    m.run(1.0, &NEVER).expect("runs");
    m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
    m.set_level(1, &NEVER).expect("runs");
    let start = std::time::Instant::now();
    let before = m.seconds();
    for square in [Square::A2, Square::A3] {
        m.press_square(square, 1.0, &NEVER).expect("runs");
    }
    m.press(Key::Enter, 1.0, &NEVER).expect("runs");
    m.run(600.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    let machine = m.seconds() - before;
    eprintln!(
        "{machine:.0} machine seconds in {host:.2} s: {:.0}× real time",
        machine / host
    );
}
