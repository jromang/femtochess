//! Online games.

use std::time::Duration;

use shakmaty::{Board, Chess, Color};

use super::{T, announced, board_after, codes, mv, ucis, work};
use crate::board::Orientation;
use crate::clock::TimeControl;
use crate::game::GameEnd;
use crate::session::{Effect, Phase, Session, Settings};
use shakmaty::Square;

#[test]
fn browser_plays_one_side_and_waits_for_the_physical_board() {
    let mut game = super::on_the_board();
    let effects = game.invite_browser(Color::Black, T(100));
    assert!(!effects.iter().any(|e| matches!(e, Effect::Search { .. })));
    assert!(game.browser_turn());
    let first = mv(game.game().current(), "e2e4");
    let placed = board_after(&game, "e2e4");
    game.on_board_lost(T(120));
    assert!(!game.browser_turn());
    assert!(game.on_browser_move(first, T(130)).is_empty());
    game.on_board(&codes(&Board::new()), T(150));
    game.on_browser_move(first, T(200));
    assert_eq!(game.phase(), Phase::EngineMoveToPlay(first));
    assert!(!game.browser_turn());
    assert!(game.on_browser_move(first, T(210)).is_empty());
    game.on_board(&codes(&placed), T(220));
    assert_eq!(game.phase(), Phase::HumanToMove);
    assert!(game.hint().is_empty());
    assert!(!game.can_switch_sides());
    assert!(game.undo(T(230)).is_empty());
    // Reloading an engine has no bearing on the human opponent's clock.
    game.on_engine_replaced();
    let reply = board_after(&game, "e7e5");
    let effects = game.on_board(&codes(&reply), T(300));
    assert!(!effects.iter().any(|e| matches!(e, Effect::Search { .. })));
    assert!(game.browser_turn());
    assert_eq!(game.game().ply_count(), 2);
    assert_eq!(game.clock().running(), Some(Color::White));
}

/// Online, the server's clock runs: the loss is only said.
#[test]
fn online_the_clock_runs_while_the_board_is_lost() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    s.start_remote(
        Chess::default(),
        &[],
        Color::White,
        TimeControl::fischer(10, 5),
        T(100),
    );
    assert_eq!(s.clock().running(), Some(Color::White));
    let effects = s.on_board_lost(T(1_000));
    assert!(announced(&effects).iter().any(|a| a == "BoardLost"));
    assert_eq!(s.clock().running(), Some(Color::White));
    let effects = s.on_board(&codes(&board_after(&s, "e2e4")), T(5_000));
    let e4 = mv(&Chess::default(), "e2e4");
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::SendMove(m) if *m == e4))
    );
}

#[test]
fn plays_an_online_game_as_black() {
    let mut s = Session::new(Settings::default());
    // The board stands in the start position, White facing the player.
    s.on_board(&codes(&Board::new()), T(0));
    let control = TimeControl::fischer(10, 5);
    let effects = s.start_remote(Chess::default(), &[], Color::Black, control, T(100));
    assert!(work(effects).is_empty(), "no search online");
    assert!(s.remote());
    assert_eq!(
        (s.phase(), s.human()),
        (Phase::EngineThinking, Color::Black)
    );
    // White facing the player reads the start position best: that orientation is kept.
    assert_eq!(s.orientation(), Orientation::WhiteBottom);

    // The start position on the board does not start a local game.
    assert!(work(s.on_board(&codes(&Board::new()), T(200))).is_empty());
    assert!(s.remote());

    // White's move from the server, to be played on the board.
    assert!(work(s.on_remote_moves(&ucis("e2e4"), T(300))).is_empty());
    let e4 = mv(s.game().current(), "e2e4");
    assert_eq!(s.phase(), Phase::EngineMoveToPlay(e4));
    assert_eq!(s.clock().running(), Some(Color::Black));
    // Another move does not count for it.
    assert!(work(s.on_board(&codes(&board_after(&s, "d2d4")), T(400))).is_empty());
    assert_eq!(s.phase(), Phase::EngineMoveToPlay(e4));
    s.on_board(&codes(&board_after(&s, "e2e4")), T(500));
    assert_eq!(s.phase(), Phase::HumanToMove);

    // The player's move goes to the server; its echo changes nothing.
    let effects = work(s.on_board(&codes(&board_after(&s, "c7c5")), T(1000)));
    let c5 = s.game().moves()[1];
    assert!(matches!(effects[..], [Effect::SendMove(m)] if m == c5));
    assert_eq!(s.phase(), Phase::EngineThinking);
    assert!(work(s.on_remote_moves(&ucis("e2e4"), T(1100))).is_empty());
    assert!(work(s.on_remote_moves(&ucis("e2e4 c7c5"), T(1200))).is_empty());
    assert_eq!(s.game().ply_count(), 2);

    // The server's clocks, never a flag of our own.
    s.on_remote_clock(Duration::from_secs(590), Duration::from_secs(3), T(1200));
    assert_eq!(
        s.clock().remaining(Color::Black, T(1200)),
        Duration::from_secs(3)
    );
    assert!(work(s.on_tick(T(60_000))).is_empty());
    assert!(!matches!(s.phase(), Phase::Over(_)));

    // A takeback on the board is not allowed online.
    assert!(work(s.on_board(&codes(&Board::new()), T(61_000))).is_empty());
    assert_eq!(s.game().ply_count(), 2);

    // The server ends it.
    let end = GameEnd::Resignation {
        loser: Color::White,
    };
    let effects = work(s.on_remote_end(end, T(62_000)));
    assert!(matches!(&effects[..], [Effect::GameFinished(f)] if f.end == Some(end)));
    assert_eq!(s.phase(), Phase::Over(end));
    assert!(work(s.on_remote_end(GameEnd::Draw, T(63_000))).is_empty());

    // Afterwards the start position starts a local game.
    let effects = s.on_board(&codes(&Board::new()), T(64_000));
    assert!(!s.remote());
    assert!(work(effects).is_empty());
    assert_eq!(s.phase(), Phase::HumanToMove);
}

#[test]
fn an_online_game_follows_the_server_history() {
    let mut s = Session::new(Settings::default());
    let mut board = Board::new();
    s.on_board(&codes(&board), T(0));
    // A game resumed after two moves: the board must show them before moves count.
    let control = TimeControl::fischer(15, 10);
    s.start_remote(
        Chess::default(),
        &ucis("e2e4 e7e5"),
        Color::White,
        control,
        T(10),
    );
    assert_eq!(s.game().ply_count(), 2);
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert!(
        s.corrections().is_some(),
        "the board shows the start position"
    );
    for (from, to) in [(Square::E2, Square::E4), (Square::E7, Square::E5)] {
        let piece = board.remove_piece_at(from).expect("pawn");
        board.set_piece_at(to, piece);
    }
    s.on_board(&codes(&board), T(20));
    assert!(s.corrections().is_none());

    // The server took a move back: its history wins, and the board must follow.
    s.on_remote_moves(&ucis("e2e4"), T(30));
    assert_eq!(s.game().ply_count(), 1);
    assert_eq!(s.phase(), Phase::EngineThinking);
    assert!(s.corrections().is_some());
}
