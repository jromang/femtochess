use crate::support::roms;
use femtochess_retro::machines;
use shakmaty::{Chess, Position, uci::UciMove};

const SETS: [&str; 14] = [
    "risc2500",
    "risc2500a",
    "montreux",
    "tascr30",
    "tascr30a",
    "tascr30b",
    "tascr30g",
    "tascr40",
    "tascr40a",
    "tascr40b",
    "tascr40g",
    "mrisc",
    "mrisca",
    "mrisc2",
];

#[test]
fn arm_sets_reject_truncated_images() {
    for set in SETS {
        assert!(machines::plays(set), "{set}");
        assert!(machines::engine(set, &[0; 128]).is_none(), "{set}");
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn arm_replies_and_takeback() {
    for set in SETS {
        let rom = roms::load(set);
        let mut engine = machines::engine(set, &rom).expect(set);
        let start = Chess::default();
        let reply = engine
            .go(
                &start,
                std::slice::from_ref(&start),
                &femtochess_engines::Limits::default(),
            )
            .unwrap_or_else(|| panic!("{set} opening as white"))
            .best;
        assert!(start.is_legal(reply), "{set} white");
        let mut engine = machines::engine(set, &rom).expect(set);
        let mut history = vec![start];
        for input in ["e2e4", "g1f3", "d2d4"] {
            if input == "d2d4" {
                history.truncate(3);
            }
            let mut p = history.last().expect("position").clone();
            p.play_unchecked(
                input
                    .parse::<UciMove>()
                    .expect("UCI")
                    .to_move(&p)
                    .expect("legal input"),
            );
            history.push(p.clone());
            let reply = engine
                .go(&p, &history, &femtochess_engines::Limits::default())
                .unwrap_or_else(|| panic!("{set} {input}"))
                .best;
            assert!(p.is_legal(reply), "{set} {input}");
            eprintln!("{set} {input} {}", UciMove::from_standard(reply));
            p.play_unchecked(reply);
            history.push(p);
        }
    }
}
