//! Watches a Super Constellation from a MAME set: what its LEDs show after New Game, at each
//! level, and while it plays White.
//!
//!     cargo run --release -p femtochess-retro --example supercon_probe -- supercon.zip

use femtochess_retro::follow::Clocked;
use femtochess_retro::novag::{Key, Leds, Machine};
use femtochess_retro::rom;

fn show(leds: &Leds) -> String {
    let row = |r: usize| {
        (0..8)
            .map(|c| format!("{:3.0}", leds.duty(r, c) * 100.0))
            .collect::<String>()
    };
    format!(
        "status[{}] ranks[{}] files[{}] square {:?}",
        row(0),
        row(1),
        row(2),
        leds.square()
    )
}

fn main() {
    let path = std::env::args().nth(1).expect("supercon.zip");
    let zip = std::fs::read(path).expect("the set");
    let low = rom::from_zip(&zip, 0xb853_cf6e).expect("novag_8443");
    let high = rom::from_zip(&zip, 0xc8f8_2331).expect("novag_8442");
    let rom: Vec<u8> = low.into_iter().chain(high).collect();
    let never = || false;
    let mut m = Machine::new(femtochess_retro::novag::Model::SuperConstellation, &rom);
    m.run(1.0, &never).expect("runs");
    println!("on:        {}", show(&m.leds()));
    m.press(Key::NewGame, 1.0, &never).expect("runs");
    m.run(1.0, &never).expect("runs");
    println!("new game:  {}", show(&m.leds()));
    for i in 1..=8 {
        m.press(Key::SetLevel, 0.5, &never).expect("runs");
        println!("level +{i}:  {}", show(&m.leds()));
    }
    m.press(Key::Go, 1.0, &never).expect("runs");
    println!("level set: {}", show(&m.leds()));
    m.press(Key::Go, 1.0, &never).expect("runs");
    m.leds();
    let start = std::time::Instant::now();
    for _ in 0..80 {
        m.run(0.25, &never).expect("runs");
        println!("{:6.2} s  {}", m.seconds(), show(&m.leds()));
    }
    println!(
        "{:.1} s of machine time took {:.2?}",
        m.seconds(),
        start.elapsed()
    );
}
