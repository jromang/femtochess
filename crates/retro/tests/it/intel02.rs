use crate::support::play::{Find, engine_at};
use crate::support::{roms, vintage};
use femtochess_retro::follow::Clocked;
use femtochess_retro::machines::soviet::intel02::Model;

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
fn en_passant_and_promotion() {
    for (model, line) in [
        (
            Model::Three,
            "d2d4 e2e4 d4d5 d5d6 a2a4 a4a5 a5a6 a6b7 b7a8q",
        ),
        (Model::Four, "c2c4 c4c5 c5d6"),
        (Model::Four, "f2f4 b2b4 b4b5 b5b6 g2g3 b6c7 c7b8q"),
    ] {
        let set = roms::load(model.set());
        let mut machine = engine_at(&set, "");
        vintage::black(&mut |p, h| machine.find_soon(p, h), line);
    }
}
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let last = if model == Model::Three { 3 } else { 4 };
        for level in 1..=last {
            let mut m = femtochess_retro::machines::soviet::intel02::Machine::new(model, &set);
            m.run(2.5, &|| false).expect("boot");
            assert!(
                m.set_level(&level.to_string(), &|| false)
                    .expect("set level")
            );
        }
    }
}
