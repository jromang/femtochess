use crate::support::keyed::NEVER;
use crate::support::roms;
use femtochess_retro::follow::Hands;
use femtochess_retro::machines::mephisto::excalibur;
use femtochess_retro::machines::other::master;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Position};
// Only the player's moves are scripted. Each reply comes from the ROM, including
// the reply after the final special move.
fn play(mut m: impl Hands, line: &str) {
    let mut p = Chess::default();
    let mut last = None;
    for text in line.split_whitespace() {
        let mv = text
            .parse::<UciMove>()
            .expect("valid UCI")
            .to_move(&p)
            .expect("legal scripted move");
        m.play(&p, mv, &NEVER).expect("play scripted move");
        p.play_unchecked(mv);
        last = Some(mv);
        let reply = m
            .answer_within(&p, 40., &NEVER)
            .unwrap_or_else(|e| panic!("{line} after {text}: {e}"));
        assert!(p.is_legal(reply.m));
        p.play_unchecked(reply.m);
    }
    let mv = last.expect("at least one scripted move");
    assert!(mv.is_castle() || mv.is_en_passant() || mv.promotion() == Some(shakmaty::Role::Knight));
}
fn white(mut machine: impl Hands) {
    machine.go(&NEVER).expect("request White");
    let p = Chess::default();
    let reply = machine
        .answer_within(&p, 30., &NEVER)
        .expect("machine reply");
    assert!(p.is_legal(reply.m));
}
const CASTLE: &str = "e2e4 g1f3 f1c4 e1g1";
const EP: &str = "d2d4 e2e4 d4d5 d5e6";
const KNIGHT: &str = "f2f4 f4f5 b2b4 b4b5 g2g3 b5b6 b6a7 a7b8n";
#[test]
#[ignore = "needs the ROMs"]
fn master_levels_and_special_moves() {
    let set = roms::load("master");
    for level in 2..=8 {
        let mut m = master::Machine::new(master::Model::Master, &set);
        m.start(level, &NEVER).expect("boot and set level");
        if level == 2 {
            for line in [CASTLE, EP, KNIGHT] {
                play(m.clone(), line);
            }
        }
        white(m);
    }
}
#[test]
#[ignore = "needs the ROMs"]
fn excalibur_levels_and_special_moves() {
    for model in excalibur::Model::ALL {
        let set = roms::load(model.set());
        let mut m = excalibur::Machine::new(model, &set);
        m.start(0, &NEVER).expect("boot and set level");
        play(m.clone(), CASTLE);
        if model == excalibur::Model::Excal {
            play(m.clone(), EP);
            play(m, KNIGHT);
        } else {
            play(
                m,
                "g2g4 g4g5 g5g6 g6h7 h2h4 d2d4 d4d5 h4h5 d5d6 h5h6 h6g7 g7g8n",
            );
        }
        let mut m = excalibur::Machine::new(model, &set);
        m.start(2, &NEVER).expect("boot and set level");
        white(m);
    }
}
