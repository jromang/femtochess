//! Watches a 68000 Mephisto from its MAME set: its display after power-on, at a level, and
//! while it plays White.
//!
//!     cargo run --release -p femtochess-retro --example lang_probe -- amsterd SET.zip

use femtochess_retro::follow::Clocked;
use femtochess_retro::mephisto::Key;
use femtochess_retro::mephisto68k::{Machine, Model, interleave};
use femtochess_retro::rom;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let model = match a[1].as_str() {
        "dallas16" => Model::Dallas,
        "roma16" => Model::Roma,
        _ => Model::Amsterdam,
    };
    let zip = std::fs::read(&a[2]).expect("the set");
    let crcs: Vec<u32> = a[3..]
        .iter()
        .map(|c| u32::from_str_radix(c, 16).expect("crc"))
        .collect();
    let even = rom::from_zip(&zip, crcs[0]).expect("even");
    let odd = rom::from_zip(&zip, crcs[1]).expect("odd");
    let rom = interleave(&even, &odd);
    let never = || false;
    let mut m = Machine::new(model, &rom);
    let start = std::time::Instant::now();
    m.run(2.0, &never).expect("runs");
    println!("on:     [{}] lit {:?}", m.display_text(), m.take_lit());
    let keys = |m: &mut Machine, keys: &[Key]| {
        for &k in keys {
            m.press(k, 0.5, &never).expect("runs");
            println!("{k:?}: [{}]", m.display_text());
        }
    };
    if model == Model::Roma {
        keys(&mut m, &[Key::Lev, Key::digit(0), Key::digit(3), Key::Ent]);
    } else {
        keys(&mut m, &[Key::Lev, Key::digit(1), Key::Ent]);
    }
    m.take_lit();
    m.press(Key::Ent, 1.0, &never).expect("runs");
    for _ in 0..40 {
        m.run(0.25, &never).expect("runs");
        let lit: Vec<String> = m.take_lit().into_iter().map(|s| s.to_string()).collect();
        println!(
            "{:6.2} s [{}] lit {}",
            m.seconds(),
            m.display_text(),
            lit.join(" ")
        );
    }
    println!(
        "{:.1} s of machine time took {:.2?}",
        m.seconds(),
        start.elapsed()
    );
}
