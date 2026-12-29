//! Reproduce the uninterrupted games from #367 with the original thinking times,
//! then play 40 moves a side with Black running on White's time.

use crate::support::{keyed::uci, roms, wall::Fake};
use femtochess_core::preferences::{default_vintage_level, vintage_levels};
use femtochess_engines::{Engine, Limits, provisional::Provisional};
use femtochess_retro::follow::REAL_TIME;
use femtochess_retro::machines::{cxg, fidelity, gdr, novag, other, saitek};
use femtochess_retro::models::Catalogued;
use femtochess_retro::opponent::{Opponent, Program};
use femtochess_retro::rom::VerifiedSet;
use shakmaty::{Chess, Color, Position, uci::UciMove};
use std::sync::Arc;

enum Game {
    Report(&'static str),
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
        Game::Report(line) => Some(line.split_whitespace()),
        Game::SelfPlay | Game::Provisional => None,
    };
    let recorded = moves.clone().map(Iterator::count);
    let side = match game {
        Game::SelfPlay | Game::Provisional => Color::Black,
        Game::Report(_) if recorded.is_some_and(|plies| !plies.is_multiple_of(2)) => Color::Black,
        Game::Report(_) => Color::White,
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
            let m = machine
                .find_within(&position, &history, 120., &|| false)
                .unwrap_or_else(|e| panic!("{set} ply {}: {e:?}", ply + 1));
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
