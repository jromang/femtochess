//! What the screen shows out of a game: Home, the clock at rest, the screen saver, the time; what
//! the device lacks.

use std::time::Duration;

use femtochess_core::board::Orientation;
use femtochess_core::shakmaty::Board;
use femtochess_platform::{TimeSource, WallClock};
use femtochess_ui_model::{Command, View};

use crate::support::{Card, Device, Setup, TestClock};

#[test]
fn the_screen_saver_wakes_on_a_move_and_keeps_it() {
    let card = Card::new("screen-off");
    let mut device = Setup::on(&card).start();
    device.show(&Board::new());
    device.tick();
    device.pass(Duration::from_secs(601));
    assert!(device.ui().screen_off());
    // Repeated snapshots are not activity.
    device.show(&Board::new());
    device.tick();
    assert!(device.ui().screen_off());
    device.play("e2e4");
    device.tick();
    assert!(!device.ui().screen_off());
    assert_eq!(device.plies(), 1);
}

/// Out of a game, after the delay without a touch or a piece moved, the clock at rest: a touch
/// only wakes it, to Home; a move played wakes it, and in a game it does not come.
#[test]
fn the_clock_at_rest_comes_and_goes() {
    const REST_AFTER: Duration = Duration::from_secs(5);
    let card = Card::new("rest");
    let mut setup = Setup::on(&card);
    setup.config.overrides.rest_after = Some(REST_AFTER);
    let mut device = setup.play();
    assert!(!device.ui().resting(), "not yet");
    device.pass(REST_AFTER);
    assert!(device.ui().resting());
    assert!(device.players_turn());
    // A touch: awake, on Home, and nothing else done.
    device.touch(Command::Wake);
    assert!(!device.ui().resting());
    assert_eq!(device.plies(), 0);
    assert!(matches!(device.view(), View::Home(_)));
    device.pass(REST_AFTER);
    assert!(device.ui().resting());
    // A move: awake, and a game in progress keeps it away.
    device.play("e2e4");
    device.tick();
    assert_eq!(device.plies(), 1);
    assert!(!device.ui().resting());
    for _ in 0..3 {
        device.pass(REST_AFTER);
        assert!(!device.ui().resting(), "in a game");
    }
}

/// Home at start (#176): over the game the board's first reading makes ready, the pieces already
/// in the starting position; a move played shows the game. The board first read without the
/// starting position: Home, until it is set up, which starts a game that shows.
#[test]
fn home_at_start_until_the_board_starts_a_game() {
    let card = Card::new("home");
    let mut device = Setup::on(&card).start();
    assert!(matches!(device.view(), View::Home(_)));
    device.show(&Board::new());
    device.until(Device::players_turn);
    assert!(matches!(device.view(), View::Home(_)), "a game ready");
    device.play("e2e4");
    device.until(|device| device.plies() == 1);
    assert!(!matches!(device.view(), View::Home(_)), "a game");

    let mut device = Setup::on(&card).start();
    device.show(&Board::empty());
    device.until(|device| {
        let seen = device.session().board_seen(Orientation::WhiteBottom);
        seen.is_some()
    });
    assert!(matches!(device.view(), View::Home(_)));
    device.show(&Board::new());
    device.until(Device::players_turn);
    assert!(matches!(device.view(), View::Game(_)), "the game started");
}

/// The time set by hand goes to the wall clock, from the local time of the player's zone.
#[test]
fn the_time_set_by_hand_sets_the_clock() {
    let card = Card::new("set-by-hand");
    let mut setup = Setup::without_board(&card);
    setup.clock = TestClock::at(None);
    let clock = setup.clock.clone();
    let mut device = setup.start();
    device.tick();
    // From noon on 1 January 2026, one hour more: 13:00 in Paris, 12:00 UTC.
    device.touch(Command::OpenSetTime);
    device.touch(Command::TimeUp);
    device.touch(Command::SaveTime);
    assert_eq!(clock.now(), Some(1_767_268_800));
    assert_eq!(clock.source(), Some(TimeSource::Hand));
    assert!(device.ui().local_now().is_some_and(|t| t.hour == 13));
}

/// The time before the switch-off or restart: none at first.
#[test]
fn no_power_change_is_due_at_first() {
    let card = Card::new("power");
    let device = Setup::without_board(&card).start();
    assert_eq!(device.power_due(), None);
    assert!(device.timings().start >= device.timings().engine);
}

/// What the host does not give, the device lacks: the screens are told so.
#[test]
fn the_parts_not_given_are_lacking() {
    let card = Card::new("not-given");
    let mut setup = Setup::on(&card);
    setup.capabilities.wifi = true;
    setup.capabilities.ble = true;
    setup.capabilities.audio_out = true;
    let device = setup.start_with(|parts| {
        parts.board = None;
        parts.network = None;
    });
    let lacks = device.ui().capabilities();
    assert!(!lacks.wifi && !lacks.ble && !lacks.audio_out && !lacks.eboard);
    assert!(lacks.card);
}
