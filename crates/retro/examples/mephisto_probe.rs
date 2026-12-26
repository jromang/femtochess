//! Switches a Mephisto on from a MAME set and shows what it does: the LCD, the LEDs, a move.
//!
//!     cargo run --release -p femtochess-retro --example mephisto_probe -- rebel5 rebel5.zip

use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::mephisto::mm2::{Key, Machine, Model};
use femtochess_retro::rom;
use shakmaty::Square;

fn main() {
    let mut args = std::env::args().skip(1);
    let set = args.next().expect("a set");
    let model = Model::of_set(&set).expect("a set of the family");
    let zip = std::fs::read(args.next().expect("the set's archive")).expect("the archive");
    let rom = rom::load_set(&zip, &set).expect("the ROMs");
    let never = || false;
    let mut m = Machine::new(model, &rom);
    for second in 0..3 {
        m.run(1.0, &never).expect("runs");
        println!(
            "{second} s: display '{}' {:02x?}, lit {:?}",
            m.display_text(),
            m.display(),
            m.take_lit().into_iter().collect::<Vec<_>>()
        );
    }
    // The player's e2-e4: lift, put.
    m.set_square(Square::E2, false, 0.6, &never).expect("runs");
    println!(
        "lifted e2: display '{}', lit {:?}",
        m.display_text(),
        m.take_lit().into_iter().collect::<Vec<_>>()
    );
    m.set_square(Square::E4, true, 0.6, &never).expect("runs");
    println!("put e4: display '{}'", m.display_text());
    for second in 0..30 {
        m.take_lit();
        m.run(0.5, &never).expect("runs");
        let lit: Vec<_> = m.take_lit().into_iter().collect();
        println!(
            "{:.1} s: display '{}', lit {:?}",
            f64::from(second) * 0.5,
            m.display_text(),
            lit
        );
        if lit.len() == 2 {
            break;
        }
    }
    // The emulation's speed: the machine's seconds per second here.
    let start = std::time::Instant::now();
    let before = m.seconds();
    m.run(20.0, &never).expect("runs");
    let speed = (m.seconds() - before) / start.elapsed().as_secs_f64();
    println!(
        "speed: {speed:.0} times the real machine ({:.1} M 65C02 cycles a second)",
        speed * 4.9152
    );
    let _ = Key::Ent;
}
