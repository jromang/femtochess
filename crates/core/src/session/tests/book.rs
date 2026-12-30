use super::{T, board_after, codes, mv, search_id};
use crate::books::{BookMove, BookReplies, BookShare};
use crate::session::{Announcement, Effect, Phase, Session, Settings};
use shakmaty::{Board, Color, Position};

fn replies(session: &Session, moves: [&str; 3]) -> BookReplies {
    let [first, second, third] = moves.map(|uci| BookMove {
        best: mv(session.game().current(), uci),
        share: BookShare::Unweighted,
    });
    BookReplies::new(first, [second, third].into())
}

fn after_e4() -> Session {
    let mut session = Session::new(Settings::default());
    session.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&session.on_board(&codes(&board_after(&session, "e2e4")), T(100)));
    session.on_book_reply(id, replies(&session, ["c7c5", "e7e5", "e7e6"]), T(200));
    session
}

#[test]
fn each_replacement_is_announced_once_without_restarting_the_clock() {
    let mut s = after_e4();
    let left = s.clock().remaining(Color::Black, T(200));
    for (time, uci) in [(300, "e7e5"), (400, "e7e6")] {
        assert!(s.can_try_another_reply());
        let expected = mv(s.game().current(), uci);
        let effects = s.another_reply(T(time));
        assert_eq!(s.phase(), Phase::EngineMoveToPlay(expected));
        let moves: Vec<_> = effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Announce(Announcement::EngineMove(played)) => Some(played.m),
                _ => None,
            })
            .collect();
        assert_eq!(moves, [expected]);
        assert_eq!(s.game().ply_count(), 1);
        assert!(s.game().book_moves().is_empty());
        assert!(s.aids().hint);
        assert_eq!(s.clock().running(), None);
        assert_eq!(s.clock().remaining(Color::Black, T(time)), left);
    }
    assert!(!s.can_try_another_reply());
    assert!(s.another_reply(T(500)).is_empty());
    s.on_board(&codes(&s.expected_board()), T(600));
    assert_eq!(s.game().book_moves().len(), 1);
    assert_eq!(s.clock().moves_made(Color::Black), 1);
    s.on_board(&codes(&board_after(&s, "d2d4")), T(700));
    assert!(s.book_replies().is_none());
}

#[test]
fn a_confirmed_reply_can_be_replaced_without_refunding_thinking_time() {
    let mut s = after_e4();
    let before = s.game().current().board().clone();
    s.on_board(&codes(&s.expected_board()), T(300));
    let left = s.clock().remaining(Color::White, T(2300));
    let black = s.clock().remaining(Color::Black, T(2300));
    s.another_reply(T(2300));
    assert!(s.corrections().is_some());
    assert!(!s.can_try_another_reply());
    assert!(s.game_so_far().game.book_moves().is_empty());
    assert_eq!(s.clock().running(), None);
    s.on_board(&codes(&before), T(4000));
    assert!(s.corrections().is_none());
    assert!(s.can_try_another_reply());
    let replacement = mv(s.game().current(), "e7e5");
    s.on_board(&codes(&s.expected_board()), T(8000));
    assert_eq!(s.game().moves().last(), Some(&replacement));
    assert_eq!(s.game().book_moves().len(), 1);
    assert_eq!(s.clock().remaining(Color::White, T(8000)), left);
    assert_eq!(s.clock().remaining(Color::Black, T(8000)), black);
    assert_eq!(s.clock().running(), Some(Color::White));
    assert_eq!(s.clock().moves_made(Color::Black), 1);
}

#[test]
fn changing_whites_first_move_does_not_repeat_the_increment() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.new_game(Color::Black, T(100)));
    s.on_book_reply(id, replies(&s, ["e2e4", "d2d4", "c2c4"]), T(200));
    s.on_board(&codes(&s.expected_board()), T(300));
    let white = s.clock().remaining(Color::White, T(300));
    s.another_reply(T(500));
    assert_eq!(s.game().ply_count(), 0);
    s.on_board(&codes(&s.expected_board()), T(700));
    assert_eq!(s.clock().moves_made(Color::White), 1);
    assert_eq!(s.clock().remaining(Color::White, T(700)), white);
    assert_eq!(s.clock().running(), Some(Color::Black));
}

#[test]
fn switching_back_after_replacing_whites_first_reply_withdraws_its_credit() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let initial = s.clock().remaining(Color::White, T(0));
    let id = search_id(&s.switch_sides(T(100)));
    s.on_book_reply(id, replies(&s, ["e2e4", "d2d4", "c2c4"]), T(200));
    s.on_board(&codes(&s.expected_board()), T(300));
    s.another_reply(T(400));
    s.on_board(&codes(&Board::new()), T(500));
    assert!(s.can_switch_back());
    s.switch_back(T(600));
    assert_eq!(s.clock().remaining(Color::White, T(600)), initial);
    assert_eq!(s.clock().moves_made(Color::White), 0);
    assert_eq!(s.game().ply_count(), 0);
    assert_eq!(s.human(), Color::White);
}

#[test]
fn withdrawing_a_capture_restores_both_pieces_before_the_alternative() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(100)));
    s.on_engine_move(id, mv(s.game().current(), "d7d5"), T(200));
    s.on_board(&codes(&s.expected_board()), T(300));
    let base = board_after(&s, "e4d5");
    let id = search_id(&s.on_board(&codes(&base), T(400)));
    let replacement = mv(s.game().current(), "g8f6");
    s.on_book_reply(id, replies(&s, ["d8d5", "g8f6", "e7e6"]), T(500));
    s.on_board(&codes(&s.expected_board()), T(600));
    assert_eq!(s.game().ply_count(), 4);
    s.another_reply(T(700));
    assert_eq!(s.game().current().board(), &base);
    assert!(s.corrections().is_some());
    s.on_board(&codes(&base), T(800));
    assert_eq!(s.phase(), Phase::EngineMoveToPlay(replacement));
    let expected = board_after(&s, "g8f6");
    s.on_board(&codes(&expected), T(900));
    assert_eq!(s.game().current().board(), &expected);
    assert_eq!(s.game().ply_count(), 4);
    assert_eq!(s.game().book_moves().len(), 1);
    assert_eq!(s.clock().moves_made(Color::Black), 2);
}

#[test]
fn changing_book_discards_the_remaining_replies() {
    let mut s = after_e4();
    let original = s.expected_board();
    s.book_changed();
    assert!(!s.can_try_another_reply());
    assert!(s.another_reply(T(250)).is_empty());
    assert_eq!(s.expected_board(), original);
    s.on_board(&codes(&original), T(300));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "g1f3")), T(400)));
    s.book_changed();
    s.on_book_reply(id, replies(&s, ["b8c6", "d7d6", "e7e6"]), T(500));
    assert!(s.book_replies().is_none());
}
