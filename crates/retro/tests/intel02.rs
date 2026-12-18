#[path = "support/vintage.rs"]
mod vintage;

use femtochess_retro::intel02::{Intellect, Model};

#[test]
fn both_colours_and_castling() {
    for model in Model::ALL {
        let Some(set) = vintage::load(model.set()) else {
            continue;
        };
        eprintln!("{model:?}");
        let make = || Intellect::new(model, &set, "");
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
        (
            Model::Three,
            "d2d4 e2e4 d4d5 d5d6 a2a4 a4a5 a5a6 a6b7 b7a8q",
        ),
        (Model::Four, "c2c4 c4c5 c5d6"),
        (Model::Four, "f2f4 b2b4 b4b5 b5b6 g2g3 b6c7 c7b8q"),
    ] {
        let Some(set) = vintage::load(model.set()) else {
            continue;
        };
        let mut machine = Intellect::new(model, &set, "");
        vintage::black(&mut |p, h| machine.find_within(p, h, 60., &|| false), line);
    }
}
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = vintage::load(model.set()) else {
            continue;
        };
        let last = if model == Model::Three { 3 } else { 4 };
        for level in 1..=last {
            let mut m = femtochess_retro::intel02::Machine::new(model, &set);
            m.run(2.5, &|| false).expect("boot");
            assert!(
                m.set_level(&level.to_string(), &|| false)
                    .expect("set level")
            );
        }
    }
}
