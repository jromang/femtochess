//! Turochamp plays as PyTuroChamp: the same move, with the same value to the last bit, on the
//! positions of `turochamp.tsv` (made by tools/turochamp/golden.py).

use femtochess_retro::turochamp;
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Color};

#[test]
fn plays_as_pyturochamp() {
    let golden = include_str!("turochamp.tsv");
    let mut wrong = Vec::new();
    let mut count = 0;
    for line in golden.lines() {
        let mut fields = line.split('\t');
        let (Some(fen), Some(expected), Some(value)) =
            (fields.next(), fields.next(), fields.next())
        else {
            panic!("a line of three fields: {line}");
        };
        let position: Chess = fen
            .parse::<Fen>()
            .expect("fen")
            .into_position(CastlingMode::Standard)
            .expect("legal");
        let value: f64 = value.parse().expect("value");
        let (m, ours, _) = turochamp::choose(&position, &[], Color::Black).expect("a move");
        let played = UciMove::from_standard(m).to_string();
        count += 1;
        #[expect(clippy::float_cmp, reason = "the same sums, in the same order")]
        if played != expected || ours != value {
            wrong.push(format!(
                "{fen}: {played} {ours:?}, PyTuroChamp {expected} {value:?}"
            ));
        }
    }
    assert_eq!(count, 150);
    assert!(
        wrong.is_empty(),
        "{} of {count} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
