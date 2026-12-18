#[path = "support/vintage.rs"]
mod vintage;

use femtochess_retro::ggm::{Ggm, Model};

#[test]
fn both_colours_and_castling() {
    for model in Model::ALL {
        let Some(set) = vintage::load(model.set()) else {
            continue;
        };
        eprintln!("{model:?}");
        let make = || Ggm::new(model, &set, "");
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
fn en_passant_and_promotion() {
    for (model, line) in [
        (Model::Boris, "h2h4 c2c4 c4c5 c5d6"),
        (Model::Boris, "c2c4 a2a4 e2e4 h2h4 h4h5 h5h6 h6g7 g7h8q"),
        (
            Model::Morphy,
            "d2d4 e2e4 d4d5 d5d6 a2a4 a4a5 a5a6 a6b7 b7a8q",
        ),
        (Model::Sandy, "g2g4 d2d4 d4d5 d5e6"),
        (
            Model::Steinitz,
            "c2c4 b2b4 c4c5 c5b6 a2a4 a4a5 a5a6 a6b7 b7a8q",
        ),
    ] {
        let Some(set) = vintage::load(model.set()) else {
            continue;
        };
        let mut machine = Ggm::new(model, &set, "");
        vintage::black(&mut |p, h| machine.find_within(p, h, 60., &|| false), line);
    }
}
