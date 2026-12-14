//! SciSys's Executive Chess with the user's ROM: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without it the tests say so and pass.

mod keyed;

use femtochess_retro::exechess::{ExecutiveChess, Key, Machine, Model};
use keyed::{NEVER, game, player_move, set_of};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 7] = ["1", "2", "3", "4", "5", "6", "7"];

fn engine(set: &[u8]) -> ExecutiveChess {
    ExecutiveChess::new(Model::ExecutiveChess, set, LEVELS[0])
}

/// The machine plays both sides, at its quickest level.
#[test]
fn the_machine_plays_both_sides() {
    let Some(set) = set_of(Model::ExecutiveChess.set()) else {
        eprintln!("no ROM for the Executive Chess: skipped");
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

/// Moves that start from the cursor's corner, keys pressed as soon as the machine's move is
/// read: each is taken (the machine answers each).
#[test]
fn moves_from_the_cursors_corner_are_taken() {
    let Some(set) = set_of(Model::ExecutiveChess.set()) else {
        eprintln!("no ROM for the Executive Chess: skipped");
        return;
    };
    let mut machine = engine(&set);
    let player = |p: &shakmaty::Chess, ply: usize| {
        let m = ["a2a4", "a1a3", "a3a1", "a1a2"][(ply / 2).min(3)];
        shakmaty::uci::UciMove::from_ascii(m.as_bytes())
            .expect("uci")
            .to_move(p)
            .expect("legal")
    };
    let (_, moves) = game(&mut |p, h| machine.find(p, h, &NEVER), false, 8, player);
    eprintln!("{}", moves.join(" "));
}

/// Every level of the table is taken: 2nd F, Level shows it (a bar of black pieces up the
/// a-file).
#[test]
fn every_level_is_taken() {
    let Some(set) = set_of(Model::ExecutiveChess.set()) else {
        eprintln!("no ROM for the Executive Chess: skipped");
        return;
    };
    let fresh = Machine::new(Model::ExecutiveChess, &set);
    for level in LEVELS {
        let n: usize = level.parse().expect("a number");
        let mut m = fresh.clone();
        m.run(1.0, &NEVER).expect("runs");
        m.set_level(n as u8, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        m.press(Key::SecondF, 0.5, &NEVER).expect("runs");
        m.press(Key::UpLeft, 0.5, &NEVER).expect("runs");
        m.screen();
        m.run(1.0, &NEVER).expect("runs");
        let shown = m.screen().level();
        assert_eq!(shown, n, "level {level}");
        m.press(Key::Enter, 0.5, &NEVER).expect("runs");
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set_of(Model::ExecutiveChess.set()) else {
        eprintln!("no ROM for the Executive Chess: skipped");
        return;
    };
    let mut machine = engine(&set);
    keyed::takeback(&mut |p, h| machine.find(p, h, &NEVER));
}

/// The machine's own promotion, its piece read on the LCD, the game going on after it.
#[test]
fn the_machines_promotion_is_read() {
    let Some(set) = set_of(Model::ExecutiveChess.set()) else {
        eprintln!("no ROM for the Executive Chess: skipped");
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
    let Some(set) = set_of(Model::ExecutiveChess.set()) else {
        eprintln!("no ROM for the Executive Chess: skipped");
        return;
    };
    let mut m = Machine::new(Model::ExecutiveChess, &set);
    m.run(1.0, &NEVER).expect("runs");
    m.set_level(1, &NEVER).expect("runs");
    let start = std::time::Instant::now();
    let before = m.seconds();
    m.press(Key::SecondF, 0.5, &NEVER).expect("runs");
    m.press(Key::Up, 0.5, &NEVER).expect("runs");
    m.run(600.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    let machine = m.seconds() - before;
    eprintln!(
        "{machine:.0} machine seconds in {host:.2} s: {:.0}× real time",
        machine / host
    );
}
