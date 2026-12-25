//! What the board shows: moves, takebacks, declarations, a wrong or a lost board.

use std::time::Duration;

use shakmaty::{Board, Chess, Color};

use super::{T, announced, board_after, codes, exchange, finished, mv, search_id, ucis, work};
use crate::board::{Orientation, codes_from_board};
use crate::clock::TimeControl;
use crate::commands::BoardCommand;
use crate::game::GameEnd;
use crate::movedetect::Correction;
use crate::session::{Announcement, Effect, Note, Phase, Session, Settings};
use shakmaty::Square;

/// The kings in the centre end the game with the result they declare: on d5 and e4, White
/// wins, whatever the rest of the board.
#[test]
fn the_kings_in_the_centre_declare_the_result() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
    assert!(id > 0);
    let mut board = s.expected_board();
    let pawn = board.remove_piece_at(Square::E4).expect("the pawn on e4");
    board.set_piece_at(Square::E3, pawn);
    let white = board.remove_piece_at(Square::E1).expect("the white king");
    let black = board.remove_piece_at(Square::E8).expect("the black king");
    board.set_piece_at(Square::E4, white);
    board.set_piece_at(Square::D5, black);
    let effects = work(s.on_board(&codes(&board), T(2000)));
    let end = GameEnd::Resignation {
        loser: Color::Black,
    };
    assert_eq!(s.phase(), Phase::Over(end));
    assert!(matches!(effects.first(), Some(Effect::CancelSearch)));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::GameFinished(f) if f.end == Some(end)))
    );
    assert!(s.clock().running().is_none());
}

/// A setting chosen on the board restarts a game with no move yet: the extra queen is not a
/// wrong board, and once taken away the game goes on.
#[test]
fn a_setting_on_the_board_is_not_a_wrong_board() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let mut asking = Board::new();
    asking.set_piece_at(Square::H5, Color::Black.queen());
    let effects = s.on_board(&codes(&asking), T(1000));
    assert!(matches!(
        effects.first(),
        Some(Effect::Command(BoardCommand::Level(7)))
    ));
    // The level applies to this game, which starts again.
    s.new_game(Color::White, T(1000));
    s.on_tick(T(5000));
    assert!(
        s.corrections().is_none(),
        "the queen is a setting, not an error"
    );
    s.on_board(&codes(&Board::new()), T(6000));
    assert_eq!(s.phase(), Phase::HumanToMove);
    assert!(s.corrections().is_none());
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(7000)));
    assert!(id > 0, "moves count again");
}

/// A board plugged in on the switch-off position does not switch off; set later, it does.
#[test]
fn switch_off_is_not_the_first_board_seen() {
    let mut off = Board::new();
    off.set_piece_at(Square::E1, Color::White.queen());
    let mut s = Session::new(Settings::default());
    let first = s.on_board(&codes(&off), T(0));
    assert!(!first.iter().any(|e| matches!(e, Effect::Command(_))));
    s.on_board(&codes(&Board::new()), T(1000));
    let later = s.on_board(&codes(&off), T(2000));
    assert!(matches!(
        later.first(),
        Some(Effect::Command(BoardCommand::PowerOff))
    ));
}

#[test]
fn an_extra_queen_on_the_starting_position_asks_for_a_book() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let mut with_queen = Board::new();
    with_queen.set_piece_at(
        Square::B4,
        shakmaty::Piece {
            color: Color::Black,
            role: shakmaty::Role::Queen,
        },
    );
    let effects = s.on_board(&codes(&with_queen), T(1000));
    assert!(matches!(
        effects.as_slice(),
        [
            Effect::Command(BoardCommand::Book(9)),
            Effect::Announce(Announcement::Command(BoardCommand::Book(9)))
        ]
    ));
    // Once: the same board again asks for nothing, and it is not a wrong board.
    assert!(s.on_board(&codes(&with_queen), T(1100)).is_empty());
    assert!(s.on_tick(T(9000)).is_empty());
    assert_eq!(s.corrections(), None);
    // The queen goes: the same game goes on, which a new queen can change again.
    assert!(s.on_board(&codes(&Board::new()), T(9500)).is_empty());
    assert_eq!(s.phase(), Phase::HumanToMove);
    let effects = s.on_board(&codes(&with_queen), T(9600));
    assert!(matches!(effects.first(), Some(Effect::Command(_))));

    // Playing Black: the squares are the same, seen from White.
    let mut s = Session::new(Settings::default());
    s.on_board(
        &codes_from_board(&Board::new(), Orientation::BlackBottom),
        T(0),
    );
    let effects = s.on_board(
        &codes_from_board(&with_queen, Orientation::BlackBottom),
        T(1000),
    );
    assert!(matches!(
        effects.first(),
        Some(Effect::Command(BoardCommand::Book(9)))
    ));
}

#[test]
fn reversed_start_means_playing_black() {
    let mut s = Session::new(Settings::default());
    let reversed = codes_from_board(&Board::new(), Orientation::BlackBottom);
    let effects = s.on_board(&reversed, T(0));
    assert_eq!(
        (s.human(), s.orientation()),
        (Color::Black, Orientation::BlackBottom)
    );
    search_id(&effects);
}

#[test]
fn only_a_live_local_game_accepts_the_chess_computers_draw() {
    let mut s = Session::new(Settings::default());
    let start = codes(&Board::new());
    s.on_logical_board(&start, T(0));
    assert!(s.on_board_draw(T(1)).is_empty());
    let after = codes(&board_after(&s, "e2e4"));
    s.on_logical_board(&after, T(2));
    let effects = s.on_board_draw(T(3));
    assert_eq!(s.phase(), Phase::Over(GameEnd::Draw));
    assert!(effects.iter().any(|e| matches!(e, Effect::CancelSearch)));
    assert_eq!(finished(&effects).len(), 1);
    assert!(s.on_board_draw(T(4)).is_empty());

    s.start_remote(
        Chess::default(),
        &ucis("e2e4"),
        Color::Black,
        TimeControl::fischer(10, 5),
        T(5),
    );
    s.on_logical_board(&after, T(6));
    assert!(s.on_board_draw(T(7)).is_empty());
    assert_eq!(s.phase(), Phase::HumanToMove);
}

#[test]
fn logical_squares_survive_reconnection_until_a_sensor_board_takes_over() {
    let mut s = Session::new(Settings::default());
    let start = codes(&Board::new());
    s.on_logical_board(&start, T(0));
    s.new_game(Color::Black, T(10));
    let game_id = s.game_id();
    s.on_board_lost(T(20));
    s.on_logical_board(&start, T(30));
    assert_eq!(s.game_id(), game_id);
    assert_eq!(s.human(), Color::Black);
    assert_eq!(s.orientation(), Orientation::BlackBottom);
    assert_eq!(s.field_orientation(), Orientation::WhiteBottom);
    assert_eq!(s.actual_board(), Some(&Board::new()));
    s.on_board_lost(T(40));
    let reversed = codes_from_board(&Board::new(), Orientation::BlackBottom);
    s.on_board(&reversed, T(50));
    assert_eq!(s.field_orientation(), Orientation::BlackBottom);
    assert_eq!(s.actual_board(), Some(&Board::new()));
}

#[test]
fn a_wrong_board_is_reported_after_the_delay_and_stops_the_clock() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    exchange(&mut s, "e2e4", "e7e5", 0);
    let right = s.expected_board();
    let mut wrong = right.clone();
    let knight = wrong.remove_piece_at(Square::G1).expect("knight");
    wrong.set_piece_at(Square::D5, knight);
    s.on_board(&codes(&wrong), T(1000));
    s.on_tick(T(2000));
    assert!(s.corrections().is_none(), "not before the delay");
    s.on_tick(T(3100));
    assert_eq!(s.corrections().map(<[Correction]>::len), Some(2));
    assert_eq!(s.clock().running(), None);

    s.on_board(&codes(&right), T(4000));
    assert!(s.corrections().is_none());
    assert_eq!(s.clock().running(), Some(Color::White));
    assert_eq!(s.note(T(4001)), Some(Note::BoardFixed));
}

/// The board lost while the player thinks: their clock stops, no flag falls and no
/// correction shows; back as it was, the clock goes on with the time it had (#136).
#[test]
fn a_lost_board_stops_the_clock_until_it_is_back() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    // 1. e4 e5, White's clock running from the reply on the board.
    exchange(&mut s, "e2e4", "e7e5", 0);
    let effects = s.on_board_lost(T(5_002));
    assert!(announced(&effects).iter().any(|a| a == "BoardLost"));
    assert!(s.board_lost());
    assert_eq!(s.clock().running(), None);
    assert!(
        work(s.on_tick(T(2_000_000))).is_empty(),
        "no flag while lost"
    );
    assert!(s.corrections().is_none());

    let effects = s.on_board(&codes(&s.expected_board()), T(2_000_000));
    assert!(announced(&effects).iter().any(|a| a == "BoardBack"));
    assert!(!s.board_lost());
    assert_eq!(s.clock().running(), Some(Color::White));
    assert_eq!(
        s.clock().remaining(Color::White, T(2_000_000)),
        Duration::from_secs(15 * 60 + 10 - 5)
    );
    assert_eq!(s.note(T(2_000_001)), Some(Note::BoardBack));
}

/// A move made while the board was lost is played when it is back: the player's clock
/// completes it (the increment; the game's first move takes no time) and the engine's turn
/// begins.
#[test]
fn a_move_made_while_the_board_was_lost_is_played() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    s.on_board_lost(T(1_000));
    let effects = s.on_board(&codes(&board_after(&s, "e2e4")), T(60_000));
    assert!(search_id(&effects) > 0);
    assert_eq!(s.game().ply_count(), 1);
    assert_eq!(s.clock().running(), Some(Color::Black));
    assert_eq!(
        s.clock().remaining(Color::White, T(60_000)),
        Duration::from_secs(15 * 60 + 10)
    );
}

/// Back with a wrong board: the corrections show at once, the clock waiting until the
/// board is right.
#[test]
fn a_wrong_board_after_the_loss_shows_the_corrections_at_once() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    exchange(&mut s, "e2e4", "e7e5", 0);
    s.on_board_lost(T(1_002));
    let right = s.expected_board();
    let mut wrong = right.clone();
    let knight = wrong.remove_piece_at(Square::G1).expect("knight");
    wrong.set_piece_at(Square::D5, knight);
    let effects = s.on_board(&codes(&wrong), T(30_000));
    assert!(announced(&effects).iter().any(|a| a == "BoardWrong"));
    assert_eq!(s.corrections().map(<[Correction]>::len), Some(2));
    assert_eq!(s.clock().running(), None);

    s.on_board(&codes(&right), T(40_000));
    assert!(s.corrections().is_none());
    assert_eq!(s.clock().running(), Some(Color::White));
    assert_eq!(
        s.clock().remaining(Color::White, T(40_000)),
        Duration::from_secs(15 * 60 + 10 - 1)
    );
    assert_eq!(s.note(T(40_001)), Some(Note::BoardFixed));
}

/// The engine's move found while the board is lost: its clock completes the move, and the
/// move waits to be played on the board once it is back.
#[test]
fn the_engines_move_while_the_board_is_lost_waits_for_it() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000)));
    s.on_board_lost(T(3_000));
    let e5 = mv(s.game().current(), "e7e5");
    s.on_engine_move(id, e5, T(20_000));
    assert_eq!(s.phase(), Phase::EngineMoveToPlay(e5));
    assert_eq!(s.clock().running(), None);
    assert_eq!(
        s.clock().remaining(Color::Black, T(20_000)),
        Duration::from_secs(15 * 60 - 2 + 10)
    );
    assert!(s.corrections().is_none(), "not read while lost");

    s.on_board(&codes(&board_after(&s, "e7e5")), T(50_000));
    assert_eq!(s.game().ply_count(), 2);
    assert_eq!(s.clock().running(), Some(Color::White));
}

/// A new game started while the board is lost: the board, back, must show the starting
/// position; the game is then ready, its clocks waiting for its first move.
#[test]
fn a_new_game_while_the_board_is_lost_waits_for_the_board() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000));
    s.on_board_lost(T(2_000));
    s.new_game(Color::White, T(3_000));
    assert_eq!(s.clock().running(), None);

    // The board, back, still shows the old game.
    s.on_board(&codes(s.actual_board().expect("seen")), T(10_000));
    assert!(s.corrections().is_some());
    assert_eq!(s.clock().running(), None);
    s.on_board(&codes(&Board::new()), T(20_000));
    assert!(s.corrections().is_none());
    assert_eq!(s.clock().running(), None);
    assert_eq!(
        s.clock().remaining(Color::White, T(20_000)),
        Duration::from_mins(15)
    );
    s.on_board(&codes(&board_after(&s, "e2e4")), T(30_000));
    assert_eq!(s.clock().running(), Some(Color::Black));
}

#[test]
fn setting_back_an_earlier_position_takes_back() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let after_e4 = board_after(&s, "e2e4");
    let id = search_id(&s.on_board(&codes(&after_e4), T(10)));
    s.on_engine_move(id, mv(s.game().current(), "e7e5"), T(20));
    let after_e5 = s.expected_board();
    s.on_board(&codes(&after_e5), T(30));
    let after_nf3 = board_after(&s, "g1f3");
    s.on_board(&codes(&after_nf3), T(40));
    assert_eq!(s.game().ply_count(), 3);

    // Back to the position after 1.e4 e5: the human is to move again.
    let effects = s.on_board(&codes(&after_e5), T(50));
    assert!(matches!(work(effects).as_slice(), [Effect::CancelSearch]));
    assert_eq!((s.phase(), s.game().ply_count()), (Phase::HumanToMove, 2));
    assert_eq!(s.note(T(60)), Some(Note::TakenBack(1)));
}

#[test]
fn the_undo_command_waits_for_the_board() {
    let mut s = Session::new(Settings::default());
    s.on_board(&codes(&Board::new()), T(0));
    let after_e4 = board_after(&s, "e2e4");
    s.on_board(&codes(&after_e4), T(10));
    let effects = s.undo(T(20));
    assert!(matches!(work(effects).as_slice(), [Effect::CancelSearch]));
    assert_eq!(s.game().ply_count(), 0);
    assert!(s.corrections().is_some(), "the board still shows e4");
    // The board shows e4 again: that is not a move until the board has been set back.
    s.on_board(&codes(&after_e4), T(30));
    assert_eq!(s.game().ply_count(), 0);
    s.on_board(&codes(&Board::new()), T(40));
    assert!(s.corrections().is_none());
    assert_eq!(s.phase(), Phase::HumanToMove);
}
