//! Exercise Saitek H8 boards when their ROMs are installed.

use crate::support::{roms, vintage};
use femtochess_retro::gk2000::{Gk2000, Model};

#[test]
#[ignore = "needs the ROMs"]
fn both_colours_and_castling() {
    for set in [
        "gk2000",
        "gk2000a",
        "gk2100",
        "centurion",
        "cougar",
        "tatrain",
        "tatraina",
    ] {
        let rom = roms::load(set);
        eprintln!("{set}");
        let model = Model::of_set(set).expect("known model");
        let mut white = Gk2000::new(model, &rom, "");
        vintage::white(&mut |p, h| white.find_within(p, h, 60., &|| false));
        // Change level, castle and move the rook from f1.
        let mut black = Gk2000::new(model, &rom, "a1");
        vintage::black(
            &mut |p, h| black.find_within(p, h, 60., &|| false),
            "e2e4 g1f3 f1c4 e1g1 f1e1",
        );
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn en_passant() {
    let rom = roms::load("gk2000");
    let mut machine = Gk2000::new(Model::Gk2000, &rom, "a1");
    vintage::black(
        &mut |p, h| machine.find_within(p, h, 60., &|| false),
        "e2e4 e4e5 e5d6",
    );
}
