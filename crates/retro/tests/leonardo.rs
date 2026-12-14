//! Kaplan and Barnes's Leonardo, Galileo, Renaissance and Turbo S-24K with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::leonardo::{Key, Leonardo, Machine, Model};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

fn set_of(model: Model) -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    let set = model.set();
    rom::load_set(&std::fs::read(dir.join(format!("{set}.zip"))).ok()?, set)
}

const NEVER: fn() -> bool = || false;

#[test]
fn probe() {
    let Some(set) = set_of(Model::Leonardo) else {
        return;
    };
    let mut m = Machine::new(Model::Leonardo, &set);
    for i in 0..10 {
        m.run(1.0, &NEVER).expect("runs");
        let leds = m.leds();
        let lit: Vec<(usize, usize)> = (0..10)
            .flat_map(|r| (0..10).map(move |c| (r, c)))
            .filter(|&(r, c)| leds.duty(r, c) > 0.03)
            .collect();
        eprintln!("{i}: standby {} lit {lit:?}", m.standby());
    }
    m.go();
    m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
    m.run(1.0, &NEVER).expect("runs");
    m.press(Key::Level, 1.0, &NEVER).expect("runs");
    m.leds();
    m.run(0.5, &NEVER).expect("runs");
    eprintln!("level {:?}", m.shown_level());
}
