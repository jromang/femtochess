use femtochess_retro::{follow::Hands, mm6::Machine};
use shakmaty::{Chess, Position};
#[path = "support/roms.rs"]
mod roms;
use shakmaty::uci::UciMove;
const NEVER: fn() -> bool = || false;
#[test]
fn both_sides_and_castling() {
    let Some(set) = roms::load("mm6") else { return };
    for level in [shakmaty::Square::A4, shakmaty::Square::A5] {
        let mut m = Machine::new(&set);
        m.start(level, &NEVER).expect("boot and set level");
        let mut white = m.clone();
        white.go(&NEVER).expect("request White");
        let mut p = Chess::default();
        let first = white.answer_within(&p, 15., &NEVER).expect("machine reply");
        assert!(p.is_legal(first.m));
        for text in ["e2e4", "g1f3", "f1c4", "e1g1"] {
            let mv = text
                .parse::<UciMove>()
                .expect("valid UCI")
                .to_move(&p)
                .expect("legal scripted move");
            m.play(&p, mv, &NEVER).expect("play scripted move");
            p.play_unchecked(mv);
            let reply = m
                .answer_within(&p, 45., &NEVER)
                .unwrap_or_else(|| panic!("{level} after {text}"));
            assert!(p.is_legal(reply.m));
            p.play_unchecked(reply.m);
        }
    }
}
