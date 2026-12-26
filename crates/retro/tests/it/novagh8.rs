use crate::support::play::{Find, engine_at};
use crate::support::{roms, vintage};
use femtochess_retro::machines::novag::novagh8::Model;

#[test]
#[ignore = "needs the ROMs"]
fn both_colours_and_castling() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        eprintln!("{model:?}");
        let make = || engine_at(&set, "");
        let mut machine = make();
        vintage::white(&mut |p, h| machine.find_soon(p, h));
        // Castle, then move the rook from its new square.
        let mut machine = make();
        vintage::black(
            &mut |p, h| machine.find_soon(p, h),
            "e2e4 g1f3 f1c4 e1g1 f1e1",
        );
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn zircon_underpromotion() {
    let set = roms::load(Model::Zircon.set());
    let mut machine = engine_at(&set, "");
    vintage::black(
        &mut |p, h| machine.find_soon(p, h),
        "f2f4 d2d4 f4f5 c2c3 f5f6 e1f2 f6g7 e2e3 f2e1 g7h8n",
    );
}
