//! Elektor's AVR-Max, AVR-Max-Schachzwerg, ATM18 Mini Chess Computer and CC2-Schachzwerg with
//! the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

mod keyed;

use femtochess_retro::avrmax::{AvrMax, Key, Machine, Model};
use keyed::{NEVER, game, player_move, set_of};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first: the
/// same for the four sets.
const LEVELS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

fn engine(model: Model, set: &[u8]) -> AvrMax {
    AvrMax::new(model, set, LEVELS[0])
}

/// Every model plays both sides, at its quickest level.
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

/// The digits 1 to 9.
const DIGITS: [u8; 9] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

/// What the level menu shows at `level`: `LE n` (`St n` in German) on the LEDs, `Level:  n`
/// (`Stufe:  n`) on the LCD's second line.
fn level_shown(m: &mut Machine, level: u8) {
    m.press(Key::Fn, 0.05, 0.25, &NEVER).expect("runs");
    m.press(Key::B2, 0.05, 0.25, &NEVER).expect("runs");
    m.display();
    m.run(0.25, &NEVER).expect("runs");
    let model = m.model();
    if model.lcd() {
        let word = if model == Model::Cc2 {
            "Stufe"
        } else {
            "Level"
        };
        let line = m.lcd_text()[1].clone();
        assert_eq!(
            line,
            format!("{word}:  {level}           "),
            "{model:?} level {level}"
        );
    } else {
        let word = if model == Model::AvrMaxG {
            [0x6d, 0x78]
        } else {
            [0x38, 0x79]
        };
        let shown = m.display();
        assert_eq!(
            shown,
            [word[0], word[1], 0, DIGITS[usize::from(level - 1)]],
            "{model:?} level {level}: {shown:02x?}"
        );
    }
}

/// Every level of the table is taken: the level menu shows it.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model.set()) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &set);
        for level in LEVELS {
            let n: u8 = level.parse().expect("a number");
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.set_level(n, &NEVER).expect("runs");
            level_shown(&mut m, n);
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

/// The machine's own promotion, read on its display (a queen), the game going on after it.
#[test]
fn the_machines_promotion_is_read() {
    for model in [Model::AvrMax, Model::Atm18] {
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

/// The machines' speed: machine seconds per host second, thinking at the highest level.
#[test]
fn speed() {
    for model in [Model::AvrMax, Model::Atm18] {
        let Some(set) = set_of(model.set()) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut m = Machine::new(model, &set);
        m.run(1.0, &NEVER).expect("runs");
        m.set_level(9, &NEVER).expect("runs");
        m.press(Key::Cl, 0.05, 0.25, &NEVER).expect("runs");
        let start = std::time::Instant::now();
        let before = m.seconds();
        m.press(Key::Go, 0.05, 0.25, &NEVER).expect("runs");
        m.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        let machine = m.seconds() - before;
        eprintln!(
            "{model:?}: {machine:.0} machine seconds in {host:.2} s: {:.1}× real time, {:.0} M cycles/s",
            machine / host,
            machine * model.clock() as f64 / host / 1e6
        );
    }
}
