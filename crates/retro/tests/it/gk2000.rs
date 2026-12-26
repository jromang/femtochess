//! Exercise Saitek H8 boards when their ROMs are installed.

use crate::support::play::{Find, engine_at};
use crate::support::{roms, vintage};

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
        let mut white = engine_at(&rom, "");
        vintage::white(&mut |p, h| white.find_soon(p, h));
        // Change level, castle and move the rook from f1.
        let mut black = engine_at(&rom, "a1");
        vintage::black(
            &mut |p, h| black.find_soon(p, h),
            "e2e4 g1f3 f1c4 e1g1 f1e1",
        );
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn en_passant() {
    let rom = roms::load("gk2000");
    let mut machine = engine_at(&rom, "a1");
    vintage::black(&mut |p, h| machine.find_soon(p, h), "e2e4 e4e5 e5d6");
}
