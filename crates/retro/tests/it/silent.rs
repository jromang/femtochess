//! Reproduce the uninterrupted games from #367 with the original thinking times,
//! then play 40 moves a side with Black running on White's time.

use crate::support::{keyed::uci, roms, wall::Fake};
use femtochess_core::preferences::{default_vintage_level, vintage_levels};
use femtochess_engines::{Engine, Limits, provisional::Provisional};
use femtochess_retro::follow::{FollowError, REAL_TIME};
use femtochess_retro::machines::{cxg, fidelity, gdr, mephisto, novag, other, saitek};
use femtochess_retro::models::Catalogued;
use femtochess_retro::opponent::{Opponent, Program};
use femtochess_retro::rom::VerifiedSet;
use shakmaty::{Chess, Color, Position, uci::UciMove};
use std::sync::Arc;

enum Game {
    Report(&'static str),
    Resignation(&'static str),
    SelfPlay,
    Provisional,
}

fn replay<M: Program>(set: &str, new: fn(M::Model, &VerifiedSet) -> M, game: Game) {
    let roms = roms::load(set);
    let model = M::Model::of_set(set).expect("a catalogued set");
    let wall = Arc::new(Fake::default());
    let first = usize::from(default_vintage_level(set)) - 1;
    let make = || {
        let mut machine = Opponent::new("machine", new(model, &roms));
        machine.set_time(wall.clone());
        machine.set_option("Level", vintage_levels(set)[first].option);
        machine
    };
    let mut machine = make();
    let mut opponent = make();
    let mut pc = Provisional::new(1);
    // The reported lines end with the player's move. In self-play one copy
    // stays switched on while the other runs at full speed.
    let mut moves = match game {
        Game::Report(line) | Game::Resignation(line) => Some(line.split_whitespace()),
        Game::SelfPlay | Game::Provisional => None,
    };
    let recorded = moves.clone().map(Iterator::count);
    let side = match recorded {
        Some(plies) if plies.is_multiple_of(2) => Color::White,
        _ => Color::Black,
    };
    let live = side.is_black();
    machine.set_option(REAL_TIME, if live { "live" } else { "off" });
    let times = [8., 14., if set == "sphinx40" { 21. } else { 20. }, 26., 32.];
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let length = recorded.map_or(80, |plies| plies + 1);
    for ply in 0..length {
        assert!(!position.is_game_over(), "{set} ended at ply {ply}");
        if position.turn() != side && live {
            wall.advance(times[ply / 2 % times.len()]);
            while machine.idle().is_some_and(|wait| wait.is_zero()) {}
        }
        let expected = moves.as_mut().and_then(Iterator::next);
        let played = if position.turn() == side {
            let reply = machine.find_within(&position, &history, 120., &|| false);
            if matches!(game, Game::Resignation(_)) && recorded == Some(ply) {
                assert_eq!(reply, Err(FollowError::Resigned));
                return;
            }
            let m = reply.unwrap_or_else(|e| panic!("{set} ply {}: {e:?}", ply + 1));
            if let Some(text) = expected {
                assert_eq!(uci(m), text, "{set} ply {}", ply + 1);
            }
            m
        } else if let Some(text) = expected {
            text.parse::<UciMove>()
                .expect("UCI")
                .to_move(&position)
                .expect("legal recorded move")
        } else if matches!(game, Game::Provisional) {
            pc.go(&position, &history, &Limits::default())
                .expect("a legal move is available")
                .best
        } else {
            opponent
                .find_within(&position, &history, 120., &|| false)
                .unwrap_or_else(|e| panic!("{set} opponent ply {}: {e:?}", ply + 1))
        };
        assert!(position.is_legal(played), "{set} ply {}", ply + 1);
        position.play_unchecked(played);
        history.push(position.clone());
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn rebel_after_bxc6() {
    replay::<mephisto::mm2::Machine>(
        "rebel5",
        mephisto::mm2::Machine::new,
        Game::Report("e2e4 e7e6 d2d4 b8c6 f1b5 h7h5 g1f3 d7d5 f3e5 f8b4 c2c3 b4d6 e5c6 b7c6"),
    );
}

#[test]
#[ignore = "needs the ROMs"]
fn rebel_after_qh4() {
    replay::<mephisto::mm2::Machine>(
        "rebel5",
        mephisto::mm2::Machine::new,
        Game::Report(
            "e2e4 e7e5 g1f3 b8c6 f1c4 f8c5 b1c3 g8f6 d2d3 d7d6 c1g5 h7h6 g5f6 d8f6 c3d5 f6d8
             c2c3 c6e7 d3d4 e7d5 e4d5 e5d4 d1e2 e8f8 b2b4 c5b6 f3d4 b6d4 c3d4 d8h4",
        ),
    );
}

#[test]
#[ignore = "needs the ROMs"]
fn mm4_after_fxe6() {
    replay::<mephisto::mm2::Machine>(
        "mm4",
        mephisto::mm2::Machine::new,
        Game::Report(
            "e2e4 e7e5 g1f3 b8c6 f1b5 a7a6 b5a4 g8f6 e1g1 f6e4 d2d4 b7b5 a4b3 d7d5
             d4e5 c8e6 b1d2 e4c5 c2c3 d5d4 c3d4 c6d4 f3d4 d8d4 d1f3 a8d8 b3e6 f7e6",
        ),
    );
}

#[test]
#[ignore = "needs the ROMs"]
fn avcc_resigns_after_exf4() {
    replay::<fidelity::challenger::Machine>(
        "avcc",
        fidelity::challenger::Machine::new,
        Game::Resignation(
            "e2e4 c7c6 b1c3 d7d5 g1f3 c8g4 h2h3 d5e4 h3g4 e4f3 g2f3 e7e5 f1e2 f8c5 h1h5 b8d7
             d2d3 g8f6 h5f5 g7g6 f5g5 h7h6 d3d4 c5d4 c1e3 d4c3 b2c3 h6g5 e3g5 h8h1 e2f1 d8a5
             g5f6 a5c3 e1e2 d7f6 a1b1 a8d8 d1c1 c3c4 e2e3 f6d5 e3d2 c4c3 d2e2 d5f4 c1f4 e5f4",
        ),
    );
}

macro_rules! game {
    ($set:ident, $machine:ty, $opponent:ident, $moves:literal) => {
        #[test]
        #[ignore = "needs the ROMs"]
        fn $set() {
            replay::<$machine>(stringify!($set), <$machine>::new, Game::Report($moves));
            replay::<$machine>(stringify!($set), <$machine>::new, Game::$opponent);
        }
    };
}
#[test]
#[ignore = "needs the ROMs"]
fn avcc_self_play() {
    replay::<fidelity::challenger::Machine>(
        "avcc",
        fidelity::challenger::Machine::new,
        Game::SelfPlay,
    );
}
game!(
    avcc,
    fidelity::challenger::Machine,
    Provisional,
    "e2e4 c7c5 g1f3 b8c6 d2d4 c5d4 f3d4 g7g6 b1c3 f8g7 c1e3 g8f6 f1c4 d8a5 e1g1 e8g8 c4b3 d7d6 h2h3 c6d4 e3d4 c8f5 e4f5 f8d8 f5g6 a5b4 g6f7"
);
game!(
    chessmsta,
    gdr::chessmst::Machine,
    SelfPlay,
    "e2e4 c7c5 c2c3 g8f6 e4e5 f6d5 d2d4"
);
game!(
    nvip,
    novag::vip::Machine,
    SelfPlay,
    "d2d4 g8f6 c2c4 g7g6 b1c3 f8g7 e2e4 d7d6 g2g3 e8g8 g1f3 b8c6 f1g2 e7e5 d4d5 c6a5 d1a4 b7b6 e1g1"
);
game!(
    sphinx40,
    cxg::sphinx40::Machine,
    SelfPlay,
    "d2d4 d7d5 c2c4 e7e6 b1c3 g8f6 c1g5 f8e7 e2e3 e8g8 g1f3"
);
game!(
    cc2150,
    saitek::stratos::Machine,
    SelfPlay,
    "d2d4 g8f6 c2c4 g7g6 b1c3 d7d5 g1f3 f8g7 c1g5 d5c4 e2e4 c7c5 d4c5 d8a5 d1d4 b8a6 f1c4 h8g8 f3e5 c8e6"
);
game!(
    concams,
    other::conchess::Machine,
    SelfPlay,
    "e2e4 c7c5 b1c3 b8c6 g2g3 g7g6 f1g2 f8g7 d2d3 e7e6 c1e3 d7d6 g1e2 c6d4 e1g1 g8e7 e3d4 c5d4 c3b1 e8g8 c2c3 d4c3"
);
