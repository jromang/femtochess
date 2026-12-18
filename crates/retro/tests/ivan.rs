use femtochess_retro::{
    follow::Hands,
    ivan::{Machine, Model},
};
use shakmaty::{Chess, Position};
#[path = "support/roms.rs"]
mod roms;
use shakmaty::uci::UciMove;
const NEVER: fn() -> bool = || false;
#[test]
fn play_and_castle() {
    for model in Model::ALL {
        let Some(set) = roms::load(model.set()) else {
            continue;
        };
        let mut m = Machine::new(model, &set);
        m.start(6, &NEVER).expect("boot and set level");
        let mut p = Chess::default();
        for text in ["a2a4", "g1f3", "g2g3", "f1g2", "e1g1"] {
            let mv = text
                .parse::<UciMove>()
                .expect("valid UCI")
                .to_move(&p)
                .expect("legal scripted move");
            m.play(&p, mv, &NEVER).expect("play scripted move");
            p.play_unchecked(mv);
            let reply = m
                .answer_within(&p, 30., &NEVER)
                .unwrap_or_else(|| panic!("{model:?} after {text}"));
            assert!(p.is_legal(reply.m));
            p.play_unchecked(reply.m);
        }
    }
}
#[test]
fn level_sixteen_and_white() {
    for model in Model::ALL {
        let Some(set) = roms::load(model.set()) else {
            continue;
        };
        let mut m = Machine::new(model, &set);
        m.start(16, &NEVER).expect("boot and set level");
        let p = Chess::default();
        let mut white = m.clone();
        white.go(&NEVER).expect("request White");
        let reply = white.answer_within(&p, 30., &NEVER).expect("machine reply");
        assert!(p.is_legal(reply.m));
        // The flank pawn takes the machine out of book on this level.
        let mv = "a2a4"
            .parse::<UciMove>()
            .expect("valid UCI")
            .to_move(&p)
            .expect("legal scripted move");
        m.play(&p, mv, &NEVER).expect("play scripted move");
        let p = p.play(mv).expect("play scripted move");
        let start = femtochess_retro::follow::Clocked::seconds(&m);
        let reply = m.answer_within(&p, 30., &NEVER).expect("machine reply");
        assert!(p.is_legal(reply.m));
        assert!(
            reply.at - start > 4.,
            "{model:?} replied too quickly for level 16"
        );
    }
}
