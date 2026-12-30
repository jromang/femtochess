use super::{T, board_after, codes, exchange, mv, search_id, take_up_id};
use crate::clock::Cadence;
use crate::game::GameEnd;
use crate::interrupted::Interrupted;
use crate::session::{ClockLimits, Effect, Phase, Session, Settings};
use shakmaty::{Board, Color, Position};

fn ready(text: &str) -> Session {
    let cadence = Cadence::parse(text).expect("a valid clock");
    let mut s = Session::new(Settings {
        cadence,
        ..Settings::default()
    });
    s.on_board(&codes(&Board::new()), T(0));
    s
}

fn budget(effects: &[Effect]) -> ClockLimits {
    effects
        .iter()
        .find_map(|e| match e {
            Effect::Search { limits, .. } => limits.clock,
            _ => None,
        })
        .expect("a timed search")
}

#[test]
fn the_engine_receives_both_budgets_in_colour_order() {
    let mut s = ready("20:1+3");
    let first = s.new_game(Color::Black, T(100));
    let limits = budget(&first);
    assert_eq!(limits.white, T(1_200_000));
    assert_eq!(limits.black, T(60_000));
    assert_eq!(limits.increment, T(3000));
    assert_eq!(limits.moves_to_go, None);
    let mut s = ready("20:1+3");
    let reply = s.on_board(&codes(&board_after(&s, "e2e4")), T(100));
    assert_eq!(
        budget(&reply),
        ClockLimits {
            white: T(1_203_000),
            ..limits
        }
    );
    s.on_tick(T(60_099));
    assert_eq!(s.phase(), Phase::EngineThinking);
    s.on_tick(T(60_101));
    assert_eq!(
        s.phase(),
        Phase::Over(GameEnd::Timeout {
            loser: Color::Black
        })
    );
}

#[test]
fn the_stage_is_awarded_once_per_colour_even_after_switching_back() {
    let mut s = ready("2/20:1/5+2");
    exchange(&mut s, "e2e4", "e7e5", 998);
    let switched = s.switch_sides(T(2000));
    assert_eq!(
        budget(&switched),
        ClockLimits {
            white: T(1_201_000),
            black: T(61_999),
            increment: T(2000),
            moves_to_go: Some(1),
        }
    );
    s.on_engine_move(
        search_id(&switched),
        mv(s.game().current(), "g1f3"),
        T(3000),
    );
    s.switch_back(T(4000));
    assert_eq!(s.clock().remaining(Color::White, T(4000)), T(1_200_000));
    let next = s.on_board(&codes(&board_after(&s, "b1c3")), T(5000));
    assert_eq!(budget(&next).white, T(1_501_000));
    assert_eq!(budget(&next).black, T(61_999));
    assert_eq!(budget(&next).moves_to_go, Some(1));
    s.on_engine_move(search_id(&next), mv(s.game().current(), "b8c6"), T(6000));
    s.on_board(&codes(&s.expected_board()), T(7000));
    assert_eq!(s.clock().remaining(Color::Black, T(7000)), T(362_999));
    for color in [Color::White, Color::Black] {
        assert_eq!(s.clock().moves_to_go(color), None);
    }
}

#[test]
fn unequal_times_survive_restart_pause_and_takeback() {
    let mut s = ready("1:20+0");
    exchange(&mut s, "e2e4", "e7e5", 998);
    let kept = s.interrupted().expect("a game is in progress");
    let board = codes(kept.game.current().board());
    let mut restored = Session::new(Settings::default());
    restored.offer_interrupted(Interrupted::parse(&kept.to_text()).expect("saved game"));
    restored.on_board(&board, T(1000));
    assert_eq!(restored.settings().cadence.text(), "1:20+0");
    restored.suspend(T(3000));
    restored.resume(T(13_000));
    assert_eq!(
        restored.clock().remaining(Color::White, T(14_000)),
        T(57_000)
    );
    assert_eq!(
        restored.clock().remaining(Color::Black, T(14_000)),
        T(1_199_999)
    );
    let position = board_after(&restored, "g1f3");
    let resume = take_up_id(&restored.on_board(&codes(&position), T(15_000)));
    let id = search_id(&restored.on_game_taken_up(resume, T(15_000)));
    restored.on_engine_move(id, mv(restored.game().current(), "b8c6"), T(15_001));
    restored.on_board(&codes(&restored.expected_board()), T(15_002));
    restored.undo(T(16_000));
    restored.on_board(&board, T(17_000));
    assert_eq!(restored.game().ply_count(), 2);
    assert_eq!(
        restored.clock().remaining(Color::White, T(17_000)),
        T(55_002)
    );
    assert_eq!(
        restored.clock().remaining(Color::Black, T(17_000)),
        T(1_199_998)
    );
}

#[test]
fn only_game_and_tournament_clocks_accept_two_starting_times() {
    for text in ["20:1+0", "2/20:1/5+3", "1:10080+0"] {
        assert_eq!(Cadence::parse(text).expect("a clock").text(), text);
    }
    for invalid in [
        "20:0+1",
        "0:20+1",
        "3:10081+0",
        "3:2:1+0",
        "1:2s",
        "~2:1s",
        "depth 3:1",
        "nodes 1:2",
        "40/90/30:10+2",
        "40:20/90/30+2",
        "3:1+0:1",
    ] {
        assert_eq!(Cadence::parse(invalid), None);
    }
    assert_eq!(Cadence::parse("15:15+10"), Cadence::parse("15+10"));
    assert!(std::mem::size_of::<Cadence>() <= 56);
}
