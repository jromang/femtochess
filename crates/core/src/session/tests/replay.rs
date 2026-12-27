//! Recorded games.

use shakmaty::{Board, Chess, Color, Position};

use super::{
    T, announced, board_after, codes, finished, mv, recorded, recorded_board, search_id,
    take_up_id, to_play, work,
};
use crate::board::{self, Orientation};
use crate::commands::Mode;
use crate::session::{Effect, Phase, Session, Settings};
use shakmaty::Square;

/// An analysis left for the normal mode: its moves reported unfinished, the analysis
/// stopped, no game until the starting position is set up, which starts a game against the
/// engine; the starting position already on the board makes it ready at once.
#[test]
fn an_analysis_left_for_a_game() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    s.set_mode(Mode::Analysis, T(100));
    s.on_board(&codes(&board_after(&s, "e2e4")), T(1000));
    let effects = s.leave(Mode::Normal, T(2000));
    assert!(matches!(effects.first(), Some(Effect::StopAnalysis)));
    let left = finished(&effects);
    assert_eq!(left.len(), 1);
    assert_eq!((left[0].game.ply_count(), left[0].end), (1, None));
    assert_eq!(
        (s.phase(), s.mode()),
        (Phase::WaitingForStart, Mode::Normal)
    );
    assert_eq!(s.analysis_id(), None);
    let effects = s.on_board(&codes(&Board::new()), T(3000));
    assert!(announced(&effects).iter().any(|a| a == "NewGame"));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(4000)));
    assert!(id > 0, "the engine plays");

    // Left with the starting position on the board: a game ready, nothing reported.
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    s.set_mode(Mode::Analysis, T(100));
    let effects = s.leave(Mode::Normal, T(200));
    assert!(finished(&effects).is_empty());
    assert_eq!((s.phase(), s.mode()), (Phase::HumanToMove, Mode::Normal));
    assert!(s.clock().running().is_none());
}

/// Each move of both sides is shown, played on the board and said; no engine, no clock, and
/// nothing kept nor saved, at the last move nor when a new game replaces it.
#[test]
fn a_recorded_game_is_replayed_on_the_board() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let effects = s.start_replay(&recorded(), 0, Color::White, T(10));
    assert!(s.replaying() && s.corrections().is_none());
    assert_eq!(to_play(&s).as_deref(), Some("e2e4"));
    assert_eq!(announced(&effects), ["engine e4"]);
    for (plies, next) in [
        (1, Some("e7e5")),
        (2, Some("g1f3")),
        (3, Some("b8c6")),
        (4, None),
    ] {
        let effects = s.on_board(&codes(&recorded_board(plies)), T(1000 * plies as u64));
        assert_eq!(s.game().ply_count(), plies);
        assert_eq!(to_play(&s).as_deref(), next);
        assert!(work(effects).is_empty(), "nothing to search, keep or save");
        assert_eq!(s.clock().running(), None);
    }
    assert_eq!(s.phase(), Phase::Replayed);
    assert!(s.game_in_progress().is_none() && s.interrupted().is_none());
    // The starting position set up: a new game, nothing saved of the replay.
    let effects = s.on_board(&codes(&Board::new()), T(9000));
    assert!(!s.replaying() && finished(&effects).is_empty());
    assert_eq!((s.phase(), s.game().ply_count()), (Phase::HumanToMove, 0));
}

/// Going back on the board goes back in the game, to its beginning too; another move is
/// wrong, never played.
#[test]
fn a_replay_goes_back_and_refuses_other_moves() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&recorded_board(2)), T(0));
    s.start_replay(&recorded(), 2, Color::White, T(10));
    assert_eq!(to_play(&s).as_deref(), Some("g1f3"));
    s.on_board(&codes(&recorded_board(1)), T(1000));
    assert_eq!(to_play(&s).as_deref(), Some("e7e5"));
    s.on_board(&codes(&recorded_board(0)), T(2000));
    assert!(s.replaying());
    assert_eq!(to_play(&s).as_deref(), Some("e2e4"));

    let mut other = Chess::default();
    other.play_unchecked(mv(&other.clone(), "d2d4"));
    s.on_board(&codes(other.board()), T(3000));
    s.on_tick(T(6000));
    assert_eq!(s.game().ply_count(), 0);
    assert!(s.corrections().is_some_and(|c| !c.is_empty()));
    s.on_board(&codes(&recorded_board(1)), T(7000));
    assert_eq!(s.game().ply_count(), 1);
    assert!(s.corrections().is_none());
}

/// From a later move, the position is set up first, its move said only then; the pieces at
/// the start, touched and put back, start no game.
#[test]
fn a_replay_from_a_later_move_waits_for_its_position() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let effects = s.start_replay(&recorded(), 3, Color::White, T(10));
    assert!(s.to_set_up() && s.corrections().is_some());
    assert!(!announced(&effects).iter().any(|a| a.starts_with("engine")));
    let mut lifted = Board::new();
    lifted.discard_piece_at(Square::E2);
    s.on_board(&codes(&lifted), T(100));
    s.on_board(&codes(&Board::new()), T(200));
    assert!(s.replaying() && s.to_set_up());
    let effects = s.on_board(&codes(&recorded_board(3)), T(300));
    assert!(!s.to_set_up() && s.corrections().is_none());
    assert!(announced(&effects).contains(&"engine Nc6".to_string()));
}

/// The board turned round: the same game, seen from Black's side.
#[test]
fn a_replay_follows_a_board_turned_round() {
    let turned = |b: &Board| board::codes_from_board(b, Orientation::BlackBottom);
    let mut s = Session::new(Settings::default());
    s.start_replay(&recorded(), 0, Color::White, T(0));
    s.on_board(&turned(&Board::new()), T(10));
    assert!(s.replaying());
    assert_eq!(s.human(), Color::Black);
    s.on_board(&turned(&recorded_board(1)), T(1000));
    assert_eq!(to_play(&s).as_deref(), Some("e7e5"));
    // The player takes over Black, the side facing them.
    s.take_over(Mode::Normal, T(2000));
    assert_eq!((s.human(), s.phase()), (Color::Black, Phase::HumanToMove));
}

/// Taken over: a game against the engine from there, with its history and new clocks, saved
/// once it has a move of its own.
#[test]
fn a_replay_is_taken_over() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&recorded_board(1)), T(0));
    s.start_replay(&recorded(), 1, Color::White, T(10));
    let id = s.game_id();
    let effects = s.take_over(Mode::Normal, T(1000));
    assert!(!s.replaying() && s.game_id() != id);
    let history = effects.iter().find_map(|e| match e {
        Effect::TakeUp { history, .. } => Some(history.len()),
        _ => None,
    });
    assert_eq!(history, Some(2), "the engine plays Black, knowing 1. e4");
    let effects = s.on_game_taken_up(take_up_id(&effects), T(1000));
    assert_eq!(s.clock().running(), Some(Color::Black));
    assert!(s.game_in_progress().is_none(), "no move of its own yet");
    let reply = mv(s.game().current(), "c7c5");
    s.on_engine_move(search_id(&effects), reply, T(2000));
    s.on_board(&codes(&board_after(&s, "c7c5")), T(3000));
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert_eq!(s.game_in_progress().map(|g| g.game.ply_count()), Some(2));
}

/// A recorded position analysed at once, whatever the board shows; followed once the board
/// shows it; never saved without a move of its own.
#[test]
fn a_recorded_position_is_analysed_without_its_pieces() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let effects = s.analyse_from(&recorded(), 3, Color::White, T(10));
    assert!(effects.iter().any(
        |e| matches!(e, Effect::Analyze { position, .. } if position.board() == &recorded_board(3))
    ));
    s.on_tick(T(60_000));
    assert!(s.corrections().is_none(), "the board is not wrong");
    assert!(s.watching() && s.game_in_progress().is_none());
    s.on_board(&codes(&recorded_board(3)), T(61_000));
    s.on_board(&codes(&recorded_board(4)), T(62_000));
    assert_eq!(s.game().ply_count(), 4, "followed from there");
    let effects = s.leave(Mode::Normal, T(63_000));
    assert_eq!(finished(&effects).len(), 1, "a move of its own: saved");

    let mut s = Session::new(Settings::default());
    s.analyse_from(&recorded(), 3, Color::White, T(0));
    assert!(finished(&s.leave(Mode::Normal, T(10))).is_empty());
}
