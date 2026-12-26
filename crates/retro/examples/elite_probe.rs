//! Watches a machine of the Elite family from its MAME set: its LEDs and digits after power-on,
//! after the keys of a new game and a level, and while it plays White.
//!
//!     cargo run --release -p femtochess-retro --example elite_probe -- feas [keys…]

use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::fidelity::elite::{Key, Machine, Model};
use femtochess_retro::rom;
use std::fmt::Write as _;

fn show(m: &mut Machine) -> String {
    let glow = m.leds();
    let mut s = String::new();
    for row in 0..9 {
        let digit = glow.row(row, 0.02) & 0x7f;
        let leds = glow.wide_row(row, 0.02) >> 8;
        let _ = write!(s, "{row}:{digit:02x}/{leds:02x} ");
    }
    let _ = write!(s, "{:016x}", m.squares(&glow).0);
    s
}

fn main() {
    let set = std::env::args().nth(1).unwrap_or_else(|| "feas".into());
    let model = Model::of_set(&set).expect("a set of the family");
    let dir = std::path::PathBuf::from(std::env::var("HOME").expect("HOME"))
        .join(".local/share/femtochess/sd/engines/retro");
    let zip = std::fs::read(dir.join(format!("{set}.zip"))).expect("the set");
    let bytes = rom::load_set(&zip, &set).expect("the ROMs");
    let never = || false;
    let mut m = Machine::new(model, &bytes);
    for _ in 0..8 {
        m.leds();
        m.run(0.25, &never).expect("runs");
        println!("{:6.2} {}", m.seconds(), show(&mut m));
    }
    for arg in std::env::args().skip(2) {
        let key = match arg.as_str() {
            "control" => Some(Key::Control),
            "new" => Some(Key::NewGame),
            "cl" => Some(Key::Cl),
            "rv" => Some(Key::Rv),
            "dm" => Some(Key::Dm),
            "lv" => Some(Key::Lv),
            "tb" => Some(Key::Tb),
            "st" => Some(Key::St),
            "tm" => Some(Key::Tm),
            "pv" => Some(Key::Pv),
            "pb" => Some(Key::Pb),
            _ => None,
        };
        match key {
            Some(key) => m.press(key, 0.5, &never).expect("runs"),
            None => {
                let sq: shakmaty::Square = arg.parse().expect("a key or a square");
                m.press_square(sq, 0.5, &never).expect("runs");
            }
        }
        m.leds();
        m.run(0.25, &never).expect("runs");
        println!("{arg:8} {}", show(&mut m));
    }
    let start = std::time::Instant::now();
    for _ in 0..40 {
        m.leds();
        m.run(0.25, &never).expect("runs");
        println!("{:6.2} {}", m.seconds(), show(&mut m));
    }
    println!("{:.1} s took {:.2?}", m.seconds(), start.elapsed());
}
