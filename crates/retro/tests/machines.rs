//! Every machine the crate plays, from the user's ROMs on the simulator's card
//! (`$FEMTOCHESS_ROMS`, else `~/.local/share/femtochess/sd/engines/retro`): built from its set as
//! the boards build it ([`machines::engine`]), it answers 1. e4 with a legal move. Sets not on
//! the card are skipped.

use femtochess_engines::Limits;
use femtochess_retro::{machines, rom};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Position};

fn roms() -> Option<std::path::PathBuf> {
    std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })
}

#[test]
fn every_machine_answers_from_its_set() {
    let Some(dir) = roms() else {
        eprintln!("no ROM folder: skipped");
        return;
    };
    let mut sets: Vec<&str> = rom::KNOWN.iter().map(|k| k.set).collect();
    sets.dedup();
    let (mut played, mut skipped) = (0, 0);
    for set in sets {
        if !machines::plays(set) {
            continue;
        }
        let Some(rom) = std::fs::read(dir.join(format!("{set}.zip")))
            .ok()
            .and_then(|zip| rom::load_set(&zip, set))
        else {
            skipped += 1;
            continue;
        };
        let mut engine = machines::engine(set, &rom).expect("the machine");
        let start = Chess::default();
        let e4 = UciMove::from_ascii(b"e2e4")
            .expect("UCI")
            .to_move(&start)
            .expect("legal");
        let mut position = start.clone();
        position.play_unchecked(e4);
        let history = [start, position.clone()];
        let found = engine
            .go(&position, &history, &Limits::default())
            .unwrap_or_else(|| panic!("{set}: no move"));
        assert!(position.is_legal(found.best), "{set}: {:?}", found.best);
        eprintln!("{set}: 1. e4 {}", UciMove::from_standard(found.best));
        played += 1;
    }
    eprintln!("{played} machines answered, {skipped} sets not on the card");
}
