//! The session by example. `crates/core/tests/session.rs` holds what is true of every sequence.

mod board;
mod book;
mod engine;
mod games;
mod odds;
mod persist;
mod remote;
mod replay;

use std::time::Duration;

use femtochess_eboard_proto::PieceCode;
use shakmaty::uci::UciMove;
use shakmaty::{Board, Chess, Move, Position};

use crate::board::{Orientation, codes_from_board};
use crate::game::Game;
use crate::interrupted::Interrupted;
use crate::session::{Announcement, Effect, FinishedGame, Phase, Session, Settings};

const T: fn(u64) -> Duration = Duration::from_millis;

fn mv(pos: &Chess, uci: &str) -> Move {
    uci.parse::<UciMove>()
        .expect("uci")
        .to_move(pos)
        .expect("legal")
}

fn codes(board: &Board) -> [PieceCode; 64] {
    codes_from_board(board, Orientation::WhiteBottom)
}

fn board_after(session: &Session, uci: &str) -> Board {
    let pos = session.game().current().clone();
    let m = mv(&pos, uci);
    pos.play(m).expect("legal").board().clone()
}

/// The effects that ask for work (searches, cancels, saves), without the announcements and
/// what to keep across a power cut.
fn work(effects: Vec<Effect>) -> Vec<Effect> {
    effects
        .into_iter()
        .filter(|e| !matches!(e, Effect::Announce(_) | Effect::Persist(_)))
        .collect()
}

/// The id of the game that the engine is to take up.
fn take_up_id(effects: &[Effect]) -> u64 {
    let id = effects.iter().find_map(|e| match e {
        Effect::TakeUp { id, .. } => Some(*id),
        _ => None,
    });
    id.expect("a game to take up")
}

fn search_id(effects: &[Effect]) -> u64 {
    let ids: Vec<u64> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::Search { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    match ids.as_slice() {
        [id] => *id,
        other => panic!("expected one search, got {other:?}"),
    }
}

/// A game just started, White at the bottom.
fn on_the_board() -> Session {
    let mut s = Session::new(Settings::default());
    s.on_board(
        &codes_from_board(&Board::new(), Orientation::WhiteBottom),
        T(0),
    );
    s
}

/// What each call says to keep across a power cut.
fn persisted(effects: &[Effect]) -> Vec<Option<usize>> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Persist(kept) => Some(kept.as_ref().map(|k| k.game.ply_count())),
            _ => None,
        })
        .collect()
}

/// A game in progress, kept: White has played e4 and the engine e5, White to move.
fn kept_game() -> Interrupted {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000)));
    let e5 = mv(s.game().current(), "e7e5");
    s.on_engine_move(id, e5, T(5_000));
    s.on_board(&codes(&s.expected_board()), T(6_000));
    s.interrupted().expect("a game in progress")
}

fn finished(effects: &[Effect]) -> Vec<&FinishedGame> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::GameFinished(f) => Some(f),
            _ => None,
        })
        .collect()
}

/// The human plays `human_move`; the engine answers `reply`, which is then set on the board.
fn exchange(s: &mut Session, human_move: &str, reply: &str, t: u64) -> Vec<Effect> {
    let effects = s.on_board(&codes(&board_after(s, human_move)), T(t));
    let id = search_id(&effects);
    let m = mv(s.game().current(), reply);
    s.on_engine_move(id, m, T(t + 1));
    s.on_board(&codes(&s.expected_board()), T(t + 2))
}

fn announced(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Announce(Announcement::Moved(p)) => Some(format!("moved {}", p.san)),
            Effect::Announce(Announcement::EngineMove(p)) => Some(format!("engine {}", p.san)),
            Effect::Announce(a) => Some(format!("{a:?}")),
            _ => None,
        })
        .collect()
}

fn ucis(moves: &str) -> Vec<UciMove> {
    moves
        .split_whitespace()
        .map(|m| m.parse().expect("uci"))
        .collect()
}

/// 1. e4 e5 2. Nf3 Nc6, recorded.
fn recorded() -> Game {
    let mut game = Game::new();
    for uci in ["e2e4", "e7e5", "g1f3", "b8c6"] {
        let m = mv(game.current(), uci);
        assert!(game.play(m));
    }
    game
}

/// The board after the recorded game's first `plies` moves.
fn recorded_board(plies: usize) -> Board {
    recorded().positions()[plies].board().clone()
}

fn to_play(s: &Session) -> Option<String> {
    match s.phase() {
        Phase::EngineMoveToPlay(m) => Some(UciMove::from_standard(m).to_string()),
        _ => None,
    }
}
