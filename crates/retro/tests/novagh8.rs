#[path = "support/vintage.rs"]
mod vintage;

use femtochess_retro::novagh8::{Model, Novag};

#[test]
fn both_colours_and_castling() {
    for model in Model::ALL {
        let Some(set) = vintage::load(model.set()) else {
            continue;
        };
        eprintln!("{model:?}");
        let make = || Novag::new(model, &set, "");
        let mut machine = make();
        vintage::white(&mut |p, h| machine.find_within(p, h, 60., &|| false));
        // Castle, then move the rook from its new square.
        let mut machine = make();
        vintage::black(
            &mut |p, h| machine.find_within(p, h, 60., &|| false),
            "e2e4 g1f3 f1c4 e1g1 f1e1",
        );
    }
}

#[test]
fn zircon_underpromotion() {
    let Some(set) = vintage::load(Model::Zircon.set()) else {
        return;
    };
    let mut machine = Novag::new(Model::Zircon, &set, "");
    vintage::black(
        &mut |p, h| machine.find_within(p, h, 36., &|| false),
        "f2f4 d2d4 f4f5 c2c3 f5f6 e1f2 f6g7 e2e3 f2e1 g7h8n",
    );
}
