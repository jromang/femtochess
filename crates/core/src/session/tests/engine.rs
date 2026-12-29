//! The engine's searches, analysis, hints and failures.

use shakmaty::{Board, Chess, Color, Position};

use crate::books::{BookMove, BookReplies, BookShare};
use crate::commands::Mode;
use crate::game::GameEnd;
use crate::session::{Aids, Effect, Failure, Note, Phase, Session, Settings};

use super::{T, board_after, codes, mv, search_id, take_up_id, work};

/// The engine watching: the player plays both sides, every position is analysed, the clocks
/// stand still, a takeback is one move; back to a game against the engine, it plays its side.
#[test]
fn the_engine_watching() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let effects = s.set_mode(Mode::Analysis, T(100));
    let Some(Effect::Analyze { id, .. }) = effects.first() else {
        panic!("an analysis: {effects:?}")
    };
    assert_eq!(Some(*id), s.analysis_id());
    assert!(s.clock().running().is_none(), "no clock while analysing");

    // White's move, then Black's, both the player's.
    let effects = work(s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
    assert!(matches!(effects.as_slice(), [Effect::Analyze { .. }]));
    assert_eq!(s.phase(), Phase::HumanToMove);
    let effects = work(s.on_board(&codes(&board_after(&s, "e7e5")), T(2000)));
    assert!(matches!(effects.as_slice(), [Effect::Analyze { .. }]));
    assert_eq!(s.game().ply_count(), 2);
    assert!(
        s.hint().is_empty(),
        "the analysis shows the best move already"
    );

    // A takeback is one move.
    s.undo(T(3000));
    assert_eq!(s.game().ply_count(), 1);

    // Back to the engine: Black to move is the engine's side, it searches once it knows the moves
    // that it did not choose.
    let effects = s.set_mode(Mode::Normal, T(4000));
    assert!(s.aids().hint, "Gaia's analysis was a help");
    assert!(matches!(effects.first(), Some(Effect::StopAnalysis)));
    search_id(&s.on_game_taken_up(take_up_id(&effects), T(4000)));
    assert_eq!(s.analysis_id(), None);
}

/// Observing, the clocks run, from the first move.
#[test]
fn observing_keeps_the_clocks() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    s.set_mode(Mode::Observe, T(100));
    assert_eq!(s.clock().running(), None, "not before the first move");
    s.on_board(&codes(&board_after(&s, "d2d4")), T(1000));
    assert_eq!(s.clock().running(), Some(Color::Black));
}

#[test]
fn temporary_analysis_preserves_observer_clocks_and_restarts_the_live_analysis() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    s.set_mode(Mode::Observe, T(100));
    s.on_board(&codes(&board_after(&s, "d2d4")), T(1000));
    let analysis = s.analysis_id();
    let left = s.clock().remaining(Color::Black, T(2000));
    assert!(matches!(
        s.suspend(T(2000)).as_slice(),
        [Effect::StopAnalysis]
    ));
    assert_eq!(s.clock().running(), None);
    assert_eq!(s.clock().remaining(Color::Black, T(32000)), left);
    s.resume(T(32000));
    assert!(s.analysis_id() > analysis);
    assert_eq!(s.clock().running(), Some(Color::Black));
    assert_eq!(s.clock().remaining(Color::Black, T(32000)), left);
    assert_eq!(s.game().ply_count(), 1);
}

/// A hint, on the player's turn only, and no longer once they moved.
#[test]
fn hints() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let effects = s.hint();
    let Some(Effect::Hint { id, .. }) = effects.first() else {
        panic!("a hint: {effects:?}")
    };
    assert_eq!(Some(*id), s.hint_id());
    s.on_board(&codes(&board_after(&s, "e2e4")), T(1000));
    assert_eq!(s.hint_id(), None);
    assert!(s.hint().is_empty(), "not on the engine's turn");
    // Told of the game, until the next one.
    assert_eq!(s.game_so_far().aids.to_text(), "hint");
    s.undo(T(1500));
    assert_eq!(s.aids().to_text(), "hint undo");
    s.new_game(Color::White, T(2000));
    assert_eq!(s.aids(), Aids::default());
}

/// Brain: on the player's turn the engine thinks; their move brings its own search, which
/// replaces that thinking; a game ended by the player, or back to the normal mode, stops it.
#[test]
fn brain_thinks_on_the_players_time() {
    let settings = Settings {
        mode: Mode::Brain,
        ..Settings::default()
    };
    let mut s = Session::new(settings);
    let effects = work(s.on_board(&codes(&Board::new()), T(0)));
    assert!(matches!(effects.as_slice(), [Effect::Ponder { .. }]));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "f2f3")), T(1000)));
    let reply = mv(s.game().current(), "e7e5");
    s.on_engine_move(id, reply, T(2000));
    let effects = work(s.on_board(&codes(&s.expected_board()), T(3000)));
    assert!(
        matches!(effects.as_slice(), [Effect::Ponder { .. }]),
        "{effects:?}"
    );
    // Fool's mate is the engine's; the player's own mate would stop it the same way.
    let effects = work(s.set_mode(Mode::Normal, T(4000)));
    assert!(
        matches!(effects.as_slice(), [Effect::CancelSearch]),
        "{effects:?}"
    );
    assert!(work(s.set_mode(Mode::Normal, T(4100))).is_empty());
}

/// A move that ends the game while the engine thinks on the player's time stops it.
#[test]
fn a_mate_stops_the_thinking_on_the_players_time() {
    let mut s = Session::new(Settings {
        mode: Mode::Brain,
        ..Settings::default()
    });
    s.on_board(&codes(&Board::new()), T(0));
    // The engine plays Black's moves of a fool's mate the other way round.
    for (human, engine) in [("e2e4", "f7f6"), ("d2d4", "g7g5")] {
        let id = search_id(&s.on_board(&codes(&board_after(&s, human)), T(1000)));
        let reply = mv(s.game().current(), engine);
        s.on_engine_move(id, reply, T(2000));
        s.on_board(&codes(&s.expected_board()), T(3000));
    }
    let effects = work(s.on_board(&codes(&board_after(&s, "d1h5")), T(4000)));
    assert!(
        matches!(effects.first(), Some(Effect::CancelSearch)),
        "{effects:?}"
    );
    assert!(matches!(s.phase(), Phase::Over(GameEnd::Checkmate { .. })));
}

#[test]
fn plays_a_game_against_the_engine() {
    let mut s = Session::new(Settings::default());
    assert_eq!(s.phase(), Phase::WaitingForStart);
    assert!(work(s.on_board(&codes(&Board::new()), T(0))).is_empty());
    assert_eq!((s.phase(), s.human()), (Phase::HumanToMove, Color::White));
    assert_eq!(s.note(T(10)), Some(Note::NewGame));

    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
    assert_eq!(s.phase(), Phase::EngineThinking);
    assert_eq!(s.clock().running(), Some(Color::Black));

    let reply = mv(s.game().current(), "e7e5");
    assert!(work(s.on_engine_move(id, reply, T(2000))).is_empty());
    assert_eq!(s.phase(), Phase::EngineMoveToPlay(reply));
    assert_eq!(
        s.clock().running(),
        None,
        "clocks wait while the engine's move is played"
    );

    let target = s.expected_board();
    assert!(work(s.on_board(&codes(&target), T(3000))).is_empty());
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert_eq!(s.game().ply_count(), 2);
    assert_eq!(s.clock().running(), Some(Color::White));
}

#[test]
fn an_engine_without_a_move_resigns() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
    assert!(
        s.on_engine_gave_up(id + 1, T(1500)).is_empty(),
        "a stale search"
    );
    let effects = s.on_engine_gave_up(id, T(2000));
    assert_eq!(
        s.phase(),
        Phase::Over(GameEnd::Resignation {
            loser: Color::Black
        })
    );
    assert!(effects.iter().any(|e| matches!(e, Effect::GameFinished(_))));
}

#[test]
fn a_failing_engine_does_not_resign() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
    assert!(
        !s.on_engine_failed(id + 1, Failure::NoAnswer, T(1500)),
        "a stale search"
    );
    assert!(s.ask_again(T(1500)).is_empty(), "nothing failed");

    // The game waits, and so does the engine's clock.
    assert!(s.on_engine_failed(id, Failure::NoAnswer, T(2000)));
    assert!(s.engine_lost());
    assert_eq!(s.phase(), Phase::EngineThinking);
    let left = s.clock().remaining(Color::Black, T(2000));
    assert_eq!(s.clock().remaining(Color::Black, T(60_000)), left);
    assert!(s.on_tick(T(60_000)).is_empty());

    // Asked again, it plays; the answer to the search that failed no longer counts.
    let again = search_id(&s.ask_again(T(60_000)));
    assert!(!s.engine_lost());
    assert_ne!(again, id);
    assert_eq!(s.clock().running(), Some(Color::Black));
    let reply = s.game().current().legal_moves()[0];
    assert!(s.on_engine_move(id, reply, T(61_000)).is_empty());
    s.on_engine_move(again, reply, T(61_000));
    assert_eq!(s.phase(), Phase::EngineMoveToPlay(reply));
}

#[test]
fn a_move_taken_back_forgets_the_engine_that_failed() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
    assert!(s.on_engine_failed(id, Failure::NoAnswer, T(2000)));
    s.on_board(&codes(&Board::new()), T(3000));
    assert!(!s.engine_lost());
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert!(s.ask_again(T(4000)).is_empty());
}

fn only_reply(best: shakmaty::Move) -> BookReplies {
    BookReplies::new(
        BookMove {
            best,
            share: BookShare::Unweighted,
        },
        std::collections::VecDeque::new(),
    )
}

#[test]
fn stale_or_illegal_engine_replies_are_ignored() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "d2d4")), T(10)));
    let reply = mv(s.game().current(), "d7d5");
    s.on_book_reply(id + 7, only_reply(reply), T(20));
    assert_eq!(s.phase(), Phase::EngineThinking);
    assert_eq!(s.book_share(), None);
    let illegal = mv(&Chess::default(), "e2e4");
    s.on_book_reply(id, only_reply(illegal), T(20));
    assert_eq!(s.phase(), Phase::EngineThinking);
    assert_eq!(s.book_share(), None);
}

#[test]
fn taking_back_a_book_reply_removes_its_annotation() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(10)));
    let reply = mv(s.game().current(), "e7e5");
    s.on_book_reply(id, only_reply(reply), T(20));
    assert!(s.game_so_far().game.book_moves().is_empty());
    s.on_board(&codes(&s.expected_board()), T(30));
    assert_eq!(
        s.game().book_moves(),
        &[crate::game::BookMark {
            index: 1,
            share: BookShare::Unweighted
        }]
    );
    s.on_board(&codes(&Board::new()), T(40));
    assert!(s.game().book_moves().is_empty());
    assert_eq!(s.book_share(), None);
}

#[test]
fn another_move_for_the_engine_is_accepted() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(10)));
    s.on_book_reply(id, only_reply(mv(s.game().current(), "e7e5")), T(20));
    s.on_board(&codes(&board_after(&s, "c7c5")), T(30));
    assert_eq!(s.book_share(), None);
    assert!(s.game().book_moves().is_empty());
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert_eq!(
        s.game().last_san().map(|m| m.to_string()).as_deref(),
        Some("c5")
    );
    assert_eq!(s.note(T(40)), Some(Note::OtherMoveAccepted));
}
