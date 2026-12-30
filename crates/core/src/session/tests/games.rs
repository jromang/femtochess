//! How games start, are timed, end and are saved.

use std::time::Duration;

use shakmaty::{Board, Chess, Color, Position};

use super::{
    T, announced, board_after, codes, exchange, finished, mv, on_the_board, search_id, work,
};
use crate::board::{Orientation, codes_from_board};
use crate::clock::{Cadence, TimeControl};
use crate::commands::Mode;
use crate::game::GameEnd;
use crate::session::{Effect, Phase, Session, Settings};
use shakmaty::Square;

#[test]
fn shared_board_takes_both_colours_without_a_search() {
    let mut s = on_the_board();
    assert!(work(s.pair_game(Color::White, T(0))).is_empty());
    for (time, uci) in [(1000, "e2e4"), (2000, "e7e5")] {
        let board = codes(&board_after(&s, uci));
        assert!(work(s.on_board(&board, T(time))).is_empty());
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert!(!s.can_switch_sides());
        assert!(work(s.hint()).is_empty());
    }
    assert_eq!(s.game().ply_count(), 2);
    s.undo(T(3000));
    assert_eq!(s.game().ply_count(), 1);
    assert!(s.two_players());
}

/// The engine takes White on the player's turn and plays; the pieces, the screen's bottom
/// and the clocks stay as they are; the player's moves are Black's from then on.
#[test]
fn switching_sides() {
    let mut s = Session::new(Settings::default());
    let show = |s: &mut Session, board: &Board, at: u64| {
        s.on_board(&codes_from_board(board, Orientation::WhiteBottom), T(at))
    };
    show(&mut s, &Board::new(), 0);
    assert!(s.can_switch_sides() && !s.can_switch_back());
    let effects = s.switch_sides(T(1000));
    let Some(Effect::Search { id, position, .. }) =
        effects.iter().find(|e| matches!(e, Effect::Search { .. }))
    else {
        panic!("no search: {effects:?}")
    };
    assert_eq!((s.human(), s.facing()), (Color::Black, Color::White));
    let e4 = position
        .legal_moves()
        .into_iter()
        .find(|m| m.to() == Square::E4);
    let id = *id;
    s.on_engine_move(id, e4.expect("e4"), T(2000));
    assert!(s.can_switch_back() && !s.can_switch_sides());
    let mut played = Chess::default();
    played.play_unchecked(e4.expect("e4"));
    show(&mut s, played.board(), 3000);
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert!(!s.can_switch_back(), "its move stands on the board");
    let e5 = played
        .legal_moves()
        .into_iter()
        .find(|m| m.to() == Square::E5);
    played.play_unchecked(e5.expect("e5"));
    let effects = show(&mut s, played.board(), 10_000);
    assert!(effects.iter().any(|e| matches!(e, Effect::Search { .. })));
    assert_eq!(s.clock().running(), Some(Color::White));
    let kept = s.interrupted().expect("in progress");
    assert_eq!(kept.human, Color::Black);
    assert_eq!(kept.orientation, Orientation::WhiteBottom);
    let game = s.game_in_progress().expect("moves");
    assert_eq!((game.human, game.switches), (Color::Black, vec![0]));
    // The next game is an ordinary one.
    show(&mut s, &Board::new(), 20_000);
    assert_eq!((s.human(), s.facing()), (Color::White, Color::White));
    assert!(s.can_switch_sides());
}

/// Given back before the engine's move is made; a takeback forgets a later change.
#[test]
fn switching_back() {
    let mut s = on_the_board();
    let effects = s.switch_sides(T(1000));
    let search = effects.iter().find_map(|e| match e {
        Effect::Search { id, position, .. } => Some((*id, position.legal_moves()[0])),
        _ => None,
    });
    let (id, m) = search.expect("a search");
    let effects = s.switch_back(T(1500));
    assert!(effects.iter().any(|e| matches!(e, Effect::CancelSearch)));
    assert!(s.on_engine_move(id, m, T(1600)).is_empty(), "too late");
    assert_eq!((s.human(), s.phase()), (Color::White, Phase::HumanToMove));
    assert!(!s.can_switch_back() && s.switch_back(T(1700)).is_empty());
    // Its move chosen, still to be made.
    let effects = s.switch_sides(T(2000));
    let id = effects.iter().find_map(|e| match e {
        Effect::Search { id, .. } => Some(*id),
        _ => None,
    });
    s.on_engine_move(id.expect("a search"), m, T(2500));
    assert!(matches!(s.phase(), Phase::EngineMoveToPlay(_)));
    s.switch_back(T(3000));
    assert_eq!((s.human(), s.phase()), (Color::White, Phase::HumanToMove));
    assert!(s.switches().is_empty());
}

#[test]
fn withdrawing_a_pending_switch_keeps_elapsed_time_but_not_the_move_credit() {
    let cadence = Cadence::Tournament {
        moves: 2,
        base: T(60_000),
        then: T(30_000),
        increment: T(2_000),
    };
    let mut s = Session::new(Settings {
        cadence,
        ..Settings::default()
    });
    s.on_board(&codes(&Board::new()), T(0));
    exchange(&mut s, "e2e4", "e7e5", 998);
    let other = s.clock().remaining(Color::Black, T(1000));
    assert_eq!(s.clock().remaining(Color::White, T(1000)), T(62_000));
    for (start, remaining) in [(2000, 60_000), (5000, 58_000)] {
        let id = search_id(&s.switch_sides(T(start)));
        let suggested = mv(s.game().current(), "g1f3");
        s.on_engine_move(id, suggested, T(start + 1000));
        assert!(s.can_switch_back());
        assert_eq!(
            s.clock().remaining(Color::White, T(start + 1000)),
            T(remaining + 32_000)
        );
        s.switch_back(T(start + 2000));
        assert_eq!(s.human(), Color::White);
        assert_eq!(s.clock().running(), Some(Color::White));
        assert_eq!(
            s.clock().remaining(Color::White, T(start + 2000)),
            T(remaining)
        );
        assert_eq!(s.clock().remaining(Color::Black, T(start + 2000)), other);
        assert_eq!(s.clock().moves_to_go(Color::White), Some(1));
        assert_eq!(s.game().ply_count(), 2);
    }
    s.on_board(&codes(&board_after(&s, "b1c3")), T(8000));
    assert_eq!(s.clock().remaining(Color::White, T(8000)), T(89_000));
    assert_eq!(s.clock().moves_made(Color::White), 2);
    assert_eq!(s.clock().moves_to_go(Color::White), None);
}

#[test]
fn withdrawing_a_switch_does_not_restart_the_per_move_budget() {
    let mut s = Session::new(Settings {
        cadence: Cadence::MoveTime(T(10_000)),
        ..Settings::default()
    });
    s.on_board(&codes(&Board::new()), T(0));
    exchange(&mut s, "e2e4", "e7e5", 998);
    let id = search_id(&s.switch_sides(T(3000)));
    s.on_engine_move(id, mv(s.game().current(), "g1f3"), T(4000));
    s.switch_back(T(5000));
    assert_eq!(s.clock().remaining(Color::White, T(6000)), T(6000));
    assert_eq!(s.clock().remaining(Color::Black, T(6000)), T(10_000));
    assert_eq!(s.clock().moves_made(Color::White), 1);
}

#[test]
fn move_now_while_the_engine_thinks_only() {
    let mut s = on_the_board();
    assert!(s.move_now().is_empty());
    s.switch_sides(T(1000));
    assert!(matches!(s.move_now()[..], [Effect::MoveNow]));
    assert_eq!(s.phase(), Phase::EngineThinking);
    // Not while the player plays both sides.
    let mut s = on_the_board();
    s.set_mode(Mode::Analysis, T(1000));
    assert!(!s.can_switch_sides() && s.switch_sides(T(2000)).is_empty());
}

#[test]
fn keyboard_moves_follow_the_same_clocks_and_history_as_the_board() {
    let mut typed = on_the_board();
    let mut physical = typed.clone();
    let mut search = Vec::new();
    for (index, notation) in ["e2e4", "e7e5", "f1c4", "b8c6", "d1h5", "g8f6", "h5f7"]
        .iter()
        .enumerate()
    {
        let now = T(1000 * (index as u64 + 1));
        let m = mv(typed.game().current(), notation);
        let board = board_after(&physical, notation);
        let (a, b) = if index % 2 == 0 {
            (
                typed.keyboard_position(Some(m), now),
                physical.on_board(&codes(&board), now),
            )
        } else {
            let id = search_id(&search);
            typed.on_engine_move(id, m, now);
            physical.on_engine_move(id, m, now);
            (
                typed.keyboard_position(None, now),
                physical.on_board(&codes(&board), now),
            )
        };
        assert_eq!(typed.game().moves(), physical.game().moves());
        assert_eq!(typed.phase(), physical.phase());
        for color in [Color::White, Color::Black] {
            assert_eq!(
                typed.clock().remaining(color, now),
                physical.clock().remaining(color, now)
            );
        }
        assert_eq!(finished(&a).len(), finished(&b).len());
        if index % 2 == 0 {
            search = a;
        }
    }
    assert!(matches!(typed.phase(), Phase::Over(_)));
}

#[test]
fn keyboard_castles_promotes_and_observes_flag_fall() {
    for (fen, notation) in [
        ("4k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1g1"),
        ("7k/P7/8/8/8/8/8/4K3 w - - 0 1", "a7a8r"),
    ] {
        let mut game = Session::new(Settings {
            cadence: Cadence::Game(TimeControl::fischer(1, 0)),
            ..Settings::default()
        });
        game.new_game_from(
            femtochess_test_support::position(fen),
            Orientation::WhiteBottom,
            T(0),
        );
        game.keyboard_position(None, T(0));
        let m = mv(game.game().current(), notation);
        let board = board_after(&game, notation);
        game.keyboard_position(Some(m), T(1000));
        assert_eq!(game.game().current().board(), &board);
        assert_eq!(finished(&game.on_tick(T(62000))).len(), 1);
        assert_eq!(
            game.phase(),
            Phase::Over(GameEnd::Timeout {
                loser: Color::Black
            })
        );
    }
}

/// A move misheard is taken back as if it had never been: a takeback is a help, this is none.
#[test]
fn a_move_misheard_does_not_count_as_a_help() {
    let mut s = on_the_board();
    let say = |s: &mut Session, uci| {
        let m = mv(s.game().current(), uci);
        s.keyboard_position(Some(m), T(1000))
    };
    assert!(s.unhear(T(500)).is_empty(), "nothing was said yet");
    say(&mut s, "d2d4");
    let effects = s.unhear(T(2000));
    assert!(
        work(effects)
            .iter()
            .any(|e| matches!(e, Effect::CancelSearch))
    );
    s.keyboard_position(None, T(2050));
    assert_eq!((s.phase(), s.game().ply_count()), (Phase::HumanToMove, 0));
    assert!(!s.aids().taken_back);
    let id = search_id(&say(&mut s, "b2b4"));
    let reply = mv(s.game().current(), "e7e5");
    s.on_engine_move(id, reply, T(3000));
    assert!(s.unhear(T(3500)).is_empty(), "answered: a takeback, then");
}

#[test]
fn the_player_ends_a_local_game() {
    let playing = || {
        let mut s = on_the_board();
        s.on_board(&codes(&board_after(&s, "e2e4")), T(1000));
        s
    };
    let loser = Color::White;
    for (end, effects, session) in [
        {
            let mut s = playing();
            let effects = s.resign(T(2000));
            (GameEnd::Resignation { loser }, effects, s)
        },
        {
            let mut s = playing();
            let effects = s.agree_draw(T(2000));
            (GameEnd::Draw, effects, s)
        },
    ] {
        assert_eq!(session.phase(), Phase::Over(end));
        assert_eq!(finished(&effects).len(), 1);
        // Once.
        assert!(session.clone().resign(T(3000)).is_empty());
    }
}

/// The engine thinking too long: its flag ends the game.
#[test]
fn the_flag_ends_the_game() {
    let settings = Settings {
        cadence: Cadence::Game(TimeControl::fischer(1, 0)),
        ..Settings::default()
    };
    let mut s = Session::new(settings);
    s.on_board(&codes(&Board::new()), T(0));
    s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000));
    let effects = s.on_tick(T(62_000));
    assert_eq!(
        s.phase(),
        Phase::Over(GameEnd::Timeout {
            loser: Color::Black
        })
    );
    assert_eq!(finished(&effects).len(), 1);
}

/// A game made ready runs no clock: left 20 minutes, no time is used and no flag falls,
/// nothing is to be saved. The first move starts the other side's clock, its own credited
/// with the increment.
#[test]
fn a_game_ready_waits_for_its_first_move() {
    let minute = |m: u64| T(m * 60_000);
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert_eq!(s.clock().running(), None);
    assert!(work(s.on_tick(minute(20))).is_empty(), "no flag");
    assert_eq!(s.phase(), Phase::HumanToMove);
    for color in [Color::White, Color::Black] {
        assert_eq!(
            s.clock().remaining(color, minute(20)),
            Duration::from_mins(15)
        );
    }
    assert!(s.game_in_progress().is_none(), "nothing to save");
    assert!(s.interrupted().is_none(), "nothing to keep");

    s.on_board(&codes(&board_after(&s, "e2e4")), minute(20));
    assert_eq!(s.clock().running(), Some(Color::Black));
    assert_eq!(
        s.clock().remaining(Color::White, minute(21)),
        Duration::from_secs(15 * 60 + 10)
    );
    assert_eq!(
        s.clock().remaining(Color::Black, minute(21)),
        Duration::from_mins(14)
    );
}

/// The engine playing White: its first move is made without its clock running; the
/// player's runs once that move stands on the board.
#[test]
fn the_engine_playing_white_moves_first_on_no_clock() {
    let mut s = Session::new(Settings::default());
    let reversed = |b: &Board| codes_from_board(b, Orientation::BlackBottom);
    let id = search_id(&s.on_board(&reversed(&Board::new()), T(0)));
    assert_eq!(s.human(), Color::Black);
    assert_eq!(s.clock().running(), None);
    let e4 = mv(s.game().current(), "e2e4");
    s.on_engine_move(id, e4, T(30_000));
    assert_eq!(s.phase(), Phase::EngineMoveToPlay(e4));
    assert_eq!(s.clock().running(), None);
    s.on_board(&reversed(&s.expected_board()), T(40_000));
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert_eq!(s.clock().running(), Some(Color::Black));
    assert_eq!(
        s.clock().remaining(Color::White, T(50_000)),
        Duration::from_secs(15 * 60 + 10)
    );
    assert_eq!(
        s.clock().remaining(Color::Black, T(50_000)),
        Duration::from_secs(15 * 60 - 10)
    );
}

#[test]
fn events_are_announced() {
    let mut s = Session::new(Settings::default());
    assert_eq!(
        announced(&s.on_board(&codes(&Board::new()), T(0))),
        ["NewGame"]
    );
    let effects = s.on_board(&codes(&board_after(&s, "f2f3")), T(10));
    assert_eq!(announced(&effects), ["moved f3"]);
    let id = search_id(&effects[..1]);
    let reply = mv(s.game().current(), "e7e5");
    assert_eq!(
        announced(&s.on_engine_move(id, reply, T(20))),
        ["engine e5"]
    );
    let effects = s.on_board(&codes(&s.expected_board()), T(30));
    assert_eq!(announced(&effects), ["moved e5"]);

    let mut wrong = s.game().current().board().clone();
    let knight = wrong.remove_piece_at(Square::B1).expect("knight");
    wrong.set_piece_at(Square::D5, knight);
    assert!(announced(&s.on_board(&codes(&wrong), T(40))).is_empty());
    assert_eq!(announced(&s.on_tick(T(3000))), ["BoardWrong"]);
    let fixed = s.game().current().board().clone();
    assert_eq!(
        announced(&s.on_board(&codes(&fixed), T(3100))),
        ["BoardFixed"]
    );

    let effects = s.on_board(&codes(&board_after(&s, "g2g4")), T(3200));
    let id = search_id(&effects[..1]);
    let mate = mv(s.game().current(), "d8h4");
    assert_eq!(
        announced(&s.on_engine_move(id, mate, T(3300))),
        ["engine Qh4#"]
    );
    let effects = s.on_board(&codes(&s.expected_board()), T(3400));
    assert_eq!(
        announced(&effects),
        ["moved Qh4#", "GameOver(Checkmate { winner: Black })"]
    );
}

#[test]
fn a_position_set_up_on_the_board_starts_a_game() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    exchange(&mut s, "e2e4", "e7e5", 10);
    assert!(work(s.suspend(T(20))).is_empty());
    assert_eq!(s.clock().running(), None);

    // While setting up, nothing is a move or an error, not even the start position.
    let endgame = femtochess_test_support::position("8/8/4k3/8/8/4K3/4P3/8 b - - 0 1");
    assert!(work(s.on_board(&codes(&Board::new()), T(30))).is_empty());
    assert!(work(s.on_board(&codes(endgame.board()), T(40))).is_empty());
    s.on_tick(T(9000));
    assert!(s.corrections().is_none());

    // Black to move and the player has White: the engine starts at once.
    let effects = s.new_game_from(endgame.clone(), Orientation::WhiteBottom, T(9100));
    search_id(&effects);
    assert!(
        finished(&effects).len() == 1,
        "the game in progress is saved"
    );
    assert_eq!(s.game().ply_count(), 0);
    assert_eq!(s.phase(), Phase::EngineThinking);
    assert!(
        s.corrections().is_none(),
        "the board already shows the position"
    );

    // Setting up the start position afterwards starts a normal game.
    s.on_board(&codes(&Board::new()), T(9200));
    assert_eq!(s.game().positions()[0].board(), &Board::new());
}

#[test]
fn leaving_the_setup_resumes_the_game() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(10)));
    assert!(matches!(
        work(s.suspend(T(20))).as_slice(),
        [Effect::CancelSearch]
    ));
    let effects = s.resume(T(30));
    assert!(
        search_id(&effects) > id,
        "a new search replaces the cancelled one"
    );
    assert_eq!(s.phase(), Phase::EngineThinking);
}

#[test]
fn games_are_saved_when_they_end_or_are_left() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    assert!(
        finished(&s.new_game(Color::White, T(10))).is_empty(),
        "no move, nothing to save"
    );
    s.on_board(&codes(&Board::new()), T(20));
    exchange(&mut s, "d2d4", "d7d5", 30);
    assert!(s.game_in_progress().is_some_and(|g| g.end.is_none()));

    // Left for a new game: saved unfinished.
    let effects = s.on_board(&codes(&Board::new()), T(40));
    let left = finished(&effects);
    assert_eq!(left.len(), 1);
    assert_eq!((left[0].game.ply_count(), left[0].end), (2, None));
    let first_id = left[0].id;

    // Fool's mate: saved once, with its result, under a new id.
    exchange(&mut s, "f2f3", "e7e5", 50);
    let effects = exchange(&mut s, "g2g4", "d8h4", 60);
    let lost = finished(&effects);
    assert_eq!(lost.len(), 1);
    assert_eq!(
        lost[0].end,
        Some(GameEnd::Checkmate {
            winner: Color::Black
        })
    );
    assert_ne!(lost[0].id, first_id);
    assert!(s.game_in_progress().is_none(), "already reported");

    // Starting again after a finished game saves nothing more.
    assert!(finished(&s.on_board(&codes(&Board::new()), T(70))).is_empty());
}
