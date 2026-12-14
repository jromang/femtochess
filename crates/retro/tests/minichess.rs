//! SciSys's Mini Chess with the user's ROM: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without it the tests say so and pass.

mod keyed;

use femtochess_retro::minichess::{Key, Machine, MiniChess, Model};
use keyed::{NEVER, game, player_move, set_of};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first: the
/// Level switch off and on.
const LEVELS: [&str; 2] = ["1", "2"];

fn engine(set: &[u8]) -> MiniChess {
    MiniChess::new(Model::MiniChess, set, LEVELS[0])
}

/// The machine plays both sides, at its quickest level.
#[test]
fn the_machine_plays_both_sides() {
    let Some(set) = set_of(Model::MiniChess.set()) else {
        eprintln!("no ROM for the Mini Chess: skipped");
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

/// The time the machine takes to answer 1.e4 with its Level switch `on`, in its seconds: the
/// display dark while it thinks.
fn answer_time(fresh: &Machine, on: bool) -> f64 {
    let mut m = fresh.clone();
    m.set_level_switch(on);
    m.run(1.0, &NEVER).expect("runs");
    m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
    m.run(0.5, &NEVER).expect("runs");
    for key in [Key::E5, Key::B2, Key::E5, Key::D4, Key::Enter] {
        m.press(key, 0.6, &NEVER).expect("runs");
    }
    m.display();
    let start = m.seconds();
    loop {
        m.run(0.1, &NEVER).expect("runs");
        let shown = m.display();
        if shown[2] != 0 && shown != [0x79, 0x5b, 0x79, 0x66] {
            return m.seconds() - start;
        }
        assert!(m.seconds() - start < 600.0, "no answer");
    }
}

/// Every level of the table is taken: the machine does not show its level, but thinks longer
/// with the Level switch on.
#[test]
fn every_level_is_taken() {
    let Some(set) = set_of(Model::MiniChess.set()) else {
        eprintln!("no ROM for the Mini Chess: skipped");
        return;
    };
    let fresh = Machine::new(Model::MiniChess, &set);
    let quick = answer_time(&fresh, false);
    let slow = answer_time(&fresh, true);
    eprintln!("1.e4 answered in {quick:.1} s at level 1, {slow:.1} s at level 2");
    assert!(
        slow > quick * 1.5,
        "level 2: {slow:.1} s, level 1: {quick:.1} s"
    );
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set_of(Model::MiniChess.set()) else {
        eprintln!("no ROM for the Mini Chess: skipped");
        return;
    };
    let mut machine = engine(&set);
    keyed::takeback(&mut |p, h| machine.find(p, h, &NEVER));
}

/// The machine's own promotion, its piece read on its board in RAM, the game going on after
/// it.
#[test]
fn the_machines_promotion_is_read() {
    let Some(set) = set_of(Model::MiniChess.set()) else {
        eprintln!("no ROM for the Mini Chess: skipped");
        return;
    };
    let mut machine = engine(&set);
    let (promoted, moves) = keyed::promotion(&mut |p, h| machine.find(p, h, &NEVER), 200);
    eprintln!("{}", moves.join(" "));
    assert!(promoted.is_some(), "no promotion");
}

/// The machine's speed: machine seconds per host second, thinking at its slowest level.
#[test]
fn speed() {
    let Some(set) = set_of(Model::MiniChess.set()) else {
        eprintln!("no ROM for the Mini Chess: skipped");
        return;
    };
    let mut m = Machine::new(Model::MiniChess, &set);
    m.set_level_switch(true);
    m.run(1.0, &NEVER).expect("runs");
    m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
    m.run(0.5, &NEVER).expect("runs");
    let start = std::time::Instant::now();
    let before = m.seconds();
    m.press(Key::Enter, 0.6, &NEVER).expect("runs");
    m.run(600.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    let machine = m.seconds() - before;
    eprintln!(
        "{machine:.0} machine seconds in {host:.2} s: {:.0}× real time",
        machine / host
    );
}
