//! The game a power cut interrupted.

use std::time::Duration;

use shakmaty::{Board, Color, Position};

use super::{T, board_after, codes, kept_game, mv, persisted, search_id, take_up_id, work};
use crate::session::{Effect, Failure, Note, Phase, Session, Settings};
use shakmaty::Square;

/// The game is kept after each move, the engine's chosen move with it, and no longer once
/// it is over (#95).
#[test]
fn the_game_is_kept_after_each_change_until_it_ends() {
    let mut s = Session::new(Settings::default());
    assert!(persisted(&s.on_board(&codes(&Board::new()), T(0))).is_empty());
    let effects = s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000));
    assert_eq!(persisted(&effects), [Some(1)]);
    let id = search_id(&effects);
    let e5 = mv(s.game().current(), "e7e5");
    let effects = s.on_engine_move(id, e5, T(2_000));
    let Some(Effect::Persist(Some(kept))) =
        effects.iter().find(|e| matches!(e, Effect::Persist(_)))
    else {
        panic!("the engine's move kept: {effects:?}")
    };
    assert_eq!(kept.engine_move, Some(e5));
    // The first move took no time.
    assert_eq!(kept.time.white, Duration::from_secs(15 * 60 + 10));
    let effects = s.on_board(&codes(&s.expected_board()), T(3_000));
    assert_eq!(persisted(&effects), [Some(2)]);
    assert!(persisted(&s.on_tick(T(3_500))).is_empty(), "nothing new");

    // The kings alone in the centre: White wins, and nothing is kept any more.
    let mut board = s.expected_board();
    let pawn = board.remove_piece_at(Square::E4).expect("the pawn on e4");
    board.set_piece_at(Square::E3, pawn);
    let pawn = board.remove_piece_at(Square::E5).expect("the pawn on e5");
    board.set_piece_at(Square::E6, pawn);
    let white = board.remove_piece_at(Square::E1).expect("the white king");
    let black = board.remove_piece_at(Square::E8).expect("the black king");
    board.set_piece_at(Square::E4, white);
    board.set_piece_at(Square::D5, black);
    let effects = s.on_board(&codes(&board), T(4_000));
    assert!(matches!(s.phase(), Phase::Over(_)));
    assert_eq!(persisted(&effects), [None]);
}

/// Switched on again with the board as the game left it: the game goes on, its clocks as
/// they were at the start of the turn.
#[test]
fn an_interrupted_game_on_the_board_is_taken_up() {
    let kept = kept_game();
    let board = kept.game.current().board().clone();
    let mut s = Session::new(Settings::default());
    s.offer_interrupted(kept);
    let effects = s.on_board(&codes(&board), T(100));
    assert_eq!(s.game().ply_count(), 2);
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert_eq!(s.clock().running(), Some(Color::White));
    // White's first move took no time.
    assert_eq!(
        s.clock().remaining(Color::White, T(100)),
        Duration::from_secs(15 * 60 + 10)
    );
    assert_eq!(
        s.clock().remaining(Color::Black, T(100)),
        Duration::from_secs(15 * 60 - 4 + 10)
    );
    assert_eq!(s.note(T(101)), Some(Note::GameResumed));
    assert_eq!(persisted(&effects), [Some(2)]);
    assert!(s.interrupted_offer().is_none());

    // It goes on: White's move, the engine's search once it has taken up the game.
    let effects = s.on_board(&codes(&board_after(&s, "g1f3")), T(2_000));
    let id = take_up_id(&effects);
    assert!(search_id(&s.on_game_taken_up(id, T(2_000))) > 0);
}

/// The engine did not play the game kept: it goes through it from the player's turn on, and is on
/// its clock only once it can think over its own move.
#[test]
fn the_engine_takes_up_the_game_before_its_clock_runs() {
    let kept = kept_game();
    let positions = kept.game.positions().to_vec();
    let mut s = Session::new(Settings::default());
    s.offer_interrupted(kept);
    let effects = s.resume_interrupted(T(100));
    let early = take_up_id(&effects);
    let Some(Effect::TakeUp {
        history, engine, ..
    }) = effects.iter().find(|e| matches!(e, Effect::TakeUp { .. }))
    else {
        panic!("no game to take up: {effects:?}")
    };
    assert_eq!((history, *engine), (&positions, Color::Black));
    assert!(!s.taking_up(), "the player's turn: nobody waits for it");
    s.on_board(&codes(&s.expected_board()), T(200));
    assert!(s.on_game_taken_up(early, T(300)).is_empty());

    let effects = s.on_board(&codes(&board_after(&s, "g1f3")), T(2_000));
    let id = take_up_id(&effects);
    assert!(s.taking_up());
    assert_eq!(s.phase(), Phase::EngineThinking);
    assert_eq!(s.clock().running(), None);
    assert!(s.move_now().is_empty(), "nothing to hurry");
    assert!(
        s.on_game_taken_up(early, T(3_000)).is_empty(),
        "a stale one"
    );

    let effects = s.on_game_taken_up(id, T(90_000));
    assert!(search_id(&effects) > 0);
    assert_eq!(s.clock().running(), Some(Color::Black));
    assert!(!s.taking_up());

    // Another engine, or another level, did not play it either.
    s.on_engine_replaced();
    s.on_engine_failed(search_id(&effects), Failure::NoAnswer, T(91_000));
    let id = take_up_id(&s.ask_again(T(92_000)));
    assert!(s.on_engine_failed(id, Failure::OtherGame, T(93_000)));
    assert_eq!(s.engine_failure(), Some(Failure::OtherGame));
    assert_eq!(s.clock().running(), None);
}

/// The engine's move still to be made, already made on the board when it is switched on:
/// it is played.
#[test]
fn the_engines_move_kept_is_played_from_the_board() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000)));
    let e5 = mv(s.game().current(), "e7e5");
    s.on_engine_move(id, e5, T(5_000));
    let kept = s.interrupted().expect("a game in progress");
    let after = board_after(&s, "e7e5");

    let mut s = Session::new(Settings::default());
    s.offer_interrupted(kept);
    s.on_board(&codes(&after), T(100));
    assert_eq!(s.game().ply_count(), 2);
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert_eq!(s.clock().running(), Some(Color::White));
}

/// Switched on again with another board: no game starts, even from the starting position,
/// until the player chooses; taken up, its corrections show at once and the clock waits.
#[test]
fn an_interrupted_game_not_on_the_board_waits_for_the_player() {
    let kept = kept_game();
    let mut s = Session::new(Settings::default());
    s.offer_interrupted(kept);
    let effects = s.on_board(&codes(&Board::new()), T(100));
    assert!(work(effects).is_empty());
    assert_eq!(s.phase(), Phase::WaitingForStart);
    assert!(s.interrupted_offer().is_some());

    let effects = s.resume_interrupted(T(1_000));
    assert_eq!(persisted(&effects), [Some(2)]);
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert!(s.corrections().is_some());
    assert_eq!(s.clock().running(), None);

    let mut right = Board::new();
    for (from, to) in [(Square::E2, Square::E4), (Square::E7, Square::E5)] {
        let pawn = right.remove_piece_at(from).expect("a pawn");
        right.set_piece_at(to, pawn);
    }
    s.on_board(&codes(&right), T(2_000));
    assert!(s.corrections().is_none());
    assert_eq!(s.clock().running(), Some(Color::White));
}

/// Left: it is no longer kept, and the starting position on the board starts a game.
#[test]
fn a_forgotten_interrupted_game_lets_the_board_start_one() {
    let kept = kept_game();
    let mut s = Session::new(Settings::default());
    s.offer_interrupted(kept);
    s.on_board(&codes(&Board::new()), T(100));
    let effects = s.forget_interrupted(T(1_000));
    assert_eq!(persisted(&effects), [None]);
    assert!(s.interrupted_offer().is_none());
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert_eq!(s.game().ply_count(), 0);
}

/// A new game started from the menu while the interrupted game is offered replaces it.
#[test]
fn a_new_game_replaces_the_interrupted_one() {
    let mut s = Session::new(Settings::default());
    s.offer_interrupted(kept_game());
    s.on_board(&codes(&Board::new()), T(100));
    let effects = s.new_game(Color::White, T(1_000));
    assert_eq!(persisted(&effects), [None]);
    assert!(s.interrupted_offer().is_none());
    assert_eq!(s.game().ply_count(), 0);
}
