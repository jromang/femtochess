//! Conic 7013 integration tests with the user's own program images.

use crate::support::keyed::uci;
use crate::support::roms;
use femtochess_retro::follow::{FollowError, Halt};
use femtochess_retro::machines::other::korchnoi::{Machine, Model};
use femtochess_retro::opponent::Opponent;
use shakmaty::{Chess, Position, uci::UciMove};

fn machine() -> Opponent<Machine> {
    let set = roms::load(Model::Conic7013.set());
    Opponent::new("7013", Machine::new(Model::Conic7013, &set))
}

#[test]
#[ignore = "needs the ROMs"]
fn plays_both_colours_and_replays_a_takeback() {
    let mut machine = machine();
    for white in [false, true] {
        let mut history = vec![Chess::default()];
        let mut moves = vec![];
        for ply in 0..28 {
            let position = history.last().expect("starting position");
            if position.is_game_over() {
                break;
            }
            let m = if position.turn().is_white() == white {
                let m = machine
                    .find_within(position, &history, 20., &|| false)
                    .unwrap_or_else(|e| panic!("after {moves:?}: {e}"));
                assert!(position.is_legal(m));
                m
            } else {
                let mut options: Vec<_> = position
                    .legal_moves()
                    .into_iter()
                    .filter(|m| m.promotion().is_none_or(|r| r == shakmaty::Role::Queen))
                    .collect();
                options.sort_by_key(|m| uci(*m));
                options[(ply * 5) % options.len()]
            };
            moves.push(uci(m));
            history.push(position.clone().play(m).expect("legal move"));
        }
        eprintln!("{moves:?}");
        let at = if white { 4 } else { 5 };
        assert_eq!(
            machine
                .find_within(&history[at], &history[..=at], 20., &|| false)
                .map(uci)
                .as_ref(),
            Ok(&moves[at])
        );
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn stop_and_timeout_leave_a_fresh_game_playable() {
    let mut machine = machine();
    let start = Chess::default();
    let e4 = "e2e4"
        .parse::<UciMove>()
        .expect("UCI")
        .to_move(&start)
        .expect("legal opening");
    let position = start.clone().play(e4).expect("1.e4");
    let history = [start, position.clone()];
    assert_eq!(
        machine.find_within(&position, &history, 20., &|| true),
        Err(Halt::Stopped.into())
    );
    assert_eq!(
        machine.find_within(&position, &history, 0.001, &|| false),
        Err(FollowError::Silent)
    );
    assert_eq!(
        machine
            .find_within(&position, &history, 20., &|| false)
            .map(uci)
            .as_deref(),
        Ok("c7c6")
    );
}

#[test]
#[ignore = "needs the ROMs"]
fn the_controller_reports_the_rook_and_the_pawn_taken_en_passant() {
    for line in [
        &["e2e4", "g1f3", "f1e2", "e1g1", "d2d3"][..],
        &["e2e4", "e4e5", "e5d6", "d2d4"][..],
    ] {
        let mut machine = machine();
        let mut history = vec![Chess::default()];
        for played in line {
            let position = history.last().expect("starting position");
            let m = played
                .parse::<UciMove>()
                .expect("UCI")
                .to_move(position)
                .unwrap_or_else(|_| panic!("illegal {played} in {position:?}"));
            history.push(position.clone().play(m).expect("legal move"));
            let position = history.last().expect("starting position");
            let reply = machine
                .find_within(position, &history, 20., &|| false)
                .unwrap_or_else(|e| panic!("{played} in {position:?}: {e}"));
            eprintln!("{played} {}", uci(reply));
            history.push(position.clone().play(reply).expect("legal reply"));
        }
    }
}
