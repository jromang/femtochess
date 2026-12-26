//! Sargon on its ARB.

use crate::support::keyed::{player_move, uci};
use crate::support::play::{Find, engine_at};
use crate::support::roms;
use femtochess_engines::Engine;
use femtochess_retro::machines::other::arb::Model;
use shakmaty::{Chess, Color, Position};

fn game(machine: &mut dyn Engine, machine_white: bool, plies: usize) -> Vec<String> {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for ply in 0..plies {
        if position.is_game_over() {
            break;
        }
        let m = if (position.turn() == Color::White) == machine_white {
            let m = machine
                .find(&position, &history)
                .unwrap_or_else(|| panic!("the machine's move after {}", moves.join(" ")));
            assert!(position.is_legal(m), "{}", uci(m));
            m
        } else {
            player_move(&position, ply)
        };
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
    moves
}

/// Every program plays both sides, at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn every_program_plays() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let moves = game(&mut engine_at(&set, "0"), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let moves = game(&mut engine_at(&set, "0"), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}
