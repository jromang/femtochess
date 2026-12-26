//! Measures how fast Fidelity's 6502 machines run on this computer: each model of each family
//! from its MAME set on the card, its game started, thinking about its first move as White for
//! a minute of its time.
//!
//!     cargo run --release -p femtochess-retro --example fidelity_speed [-- SET…]

use femtochess_retro::follow::{Clocked, Hands};
use femtochess_retro::machines;
use femtochess_retro::rom::{self, VerifiedSet};

fn set_bytes(set: &str) -> Option<VerifiedSet> {
    let dir = std::path::PathBuf::from(std::env::var_os("HOME")?)
        .join(".local/share/femtochess/sd/engines/retro");
    rom::load_set(&std::fs::read(dir.join(format!("{set}.zip"))).ok()?, set).ok()
}

const NEVER: fn() -> bool = || false;
const SECONDS: f64 = 60.0;

/// Starts the machine's game, asks it to play White, and times a minute of its thinking.
macro_rules! measure {
    ($module:ident, $wanted:expr) => {{
        use femtochess_retro::machines::fidelity::$module::{Machine, Model};
        for model in Model::ALL {
            if !$wanted.is_empty() && !$wanted.iter().any(|w: &String| w == model.set()) {
                continue;
            }
            let Some(set) = set_bytes(model.set()) else {
                println!("{:10} no ROM", model.set());
                continue;
            };
            let mut m = Machine::new(model, &set);
            m.new_game(&NEVER).expect("runs");
            m.go(&NEVER).expect("runs");
            let start = std::time::Instant::now();
            let (before, ran) = (m.seconds(), m.instructions());
            m.run(SECONDS, &NEVER).expect("runs");
            let host = start.elapsed().as_secs_f64();
            println!(
                "{:10} {:32} {:6.1}× real time  {:5.1} M instructions/s",
                model.set(),
                machines::name(model.set()).unwrap_or_default(),
                (m.seconds() - before) / host,
                (m.instructions() - ran) as f64 / host / 1e6
            );
        }
    }};
}

fn main() {
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    measure!(elite, wanted);
    measure!(csc, wanted);
    measure!(sc9, wanted);
    measure!(sc12, wanted);
    measure!(elegance, wanted);
    measure!(chesster, wanted);
    // The Excellence family: switched on, Move.
    use femtochess_retro::machines::fidelity::excellence::{Machine, Model};
    for model in Model::ALL {
        if !wanted.is_empty() && !wanted.iter().any(|w| w == model.set()) {
            continue;
        }
        let Some(set) = set_bytes(model.set()) else {
            println!("{:10} no ROM", model.set());
            continue;
        };
        let mut m = Machine::new(model, &set);
        m.run(1.0, &NEVER).expect("runs");
        m.go(&NEVER).expect("runs");
        let start = std::time::Instant::now();
        let before = m.seconds();
        m.run(SECONDS, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        println!(
            "{:10} {:32} {:6.1}× real time",
            model.set(),
            machines::name(model.set()).unwrap_or_default(),
            (m.seconds() - before) / host
        );
    }
}
