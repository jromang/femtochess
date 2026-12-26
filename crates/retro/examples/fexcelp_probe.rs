//! Watches a Par Excellence from its ROM: its LEDs after power-on, at each level, and while it
//! plays White.
//!
//!     cargo run --release -p femtochess-retro --example fexcelp_probe -- fexcelp.zip

use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::fidelity::excellence::{Key, Leds, Machine};
use femtochess_retro::rom;

fn show(leds: &Leds) -> String {
    let row = |r: usize| {
        (0..8)
            .map(|c| format!("{:3.0}", leds.duty(r, c) * 100.0))
            .collect::<String>()
    };
    format!(
        "ranks[{}] files[{}] square {:?}",
        row(0),
        row(1),
        leds.square()
    )
}

fn main() {
    let zip = std::fs::read(std::env::args().nth(1).expect("fexcelp.zip")).expect("the set");
    let rom = rom::load_set(&zip, "fexcelp").expect("the ROM");
    let never = || false;
    let mut m = Machine::new(
        femtochess_retro::machines::fidelity::excellence::Model::ParExcellence,
        &rom,
    );
    m.run(1.0, &never).expect("runs");
    println!("on:        {}", show(&m.leds()));
    for i in 1..=13 {
        m.press(Key::Level, 0.5, &never).expect("runs");
        m.leds();
        m.run(0.25, &never).expect("runs");
        println!("level +{i:2}: {}", show(&m.leds()));
    }
    m.press(Key::Clear, 0.5, &never).expect("runs");
    m.leds();
    m.press(Key::Move, 1.0, &never).expect("runs");
    m.leds();
    let start = std::time::Instant::now();
    for _ in 0..60 {
        m.run(0.25, &never).expect("runs");
        println!("{:6.2} s  {}", m.seconds(), show(&m.leds()));
    }
    println!(
        "{:.1} s of machine time took {:.2?}",
        m.seconds(),
        start.elapsed()
    );
}
