use crate::support::play::{castle, engine_at, game, takeback};
use crate::support::roms;
use femtochess_retro::machines;
use shakmaty::{Chess, Position, uci::UciMove};

const SETS: [&str; 15] = [
    "chessm31",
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
#[ignore = "needs the ChessMachine DR monitor and The King 2.2"]
fn chessmachine_plays_at_each_depth_and_after_a_castle() {
    let set = roms::load("chessm31");
    for level in ["1", "2", "3", "4"] {
        let mut engine = engine_at(&set, level);
        takeback(engine.as_mut());
    }
    castle(engine_at(&set, "3").as_mut(), set.set());
}

#[test]
#[ignore = "needs the ChessMachine DR monitor and The King 2.2"]
fn chessmachine_plays_both_colours_through_a_game() {
    let set = roms::load("chessm31");
    for white in [false, true] {
        let (positions, moves) = game(engine_at(&set, "2").as_mut(), white, 80);
        assert!(moves.len() == 80 || positions.last().is_some_and(Position::is_game_over));
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn arm_replies_and_takeback() {
    for set in SETS {
        let rom = roms::load(set);
        let mut engine = machines::engine(&rom).expect(set);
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
        let mut engine = machines::engine(&rom).expect(set);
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
