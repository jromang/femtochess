use super::support::*;
use super::*;

#[test]
fn the_screen_saver_wakes_on_a_move_and_keeps_it() {
    let card = empty_card("screen-off");
    let (events, board) = mpsc::channel();
    let mut app = app(&card, SharedStore::default(), Some(board));
    let mut position = Board::new();
    let send = |b: &Board| {
        events
            .send(BoardEvent::Pieces(codes_from_board(
                b,
                Orientation::WhiteBottom,
            )))
            .expect("sent");
    };
    send(&position);
    app.tick();
    app.started -= Duration::from_secs(601);
    app.tick();
    assert!(app.ui().screen_off());
    // Repeated snapshots are not activity.
    send(&position);
    app.tick();
    assert!(app.ui().screen_off());
    if let Some(pawn) = position.remove_piece_at(Square::E2) {
        position.set_piece_at(Square::E4, pawn);
    }
    send(&position);
    app.tick();
    assert!(!app.ui().screen_off());
    assert_eq!(app.session().game().ply_count(), 1);
    let _ = std::fs::remove_dir_all(card);
}

/// Out of a game, after the delay without a touch or a piece moved, the clock at rest: a touch
/// only wakes it, to Home; a move played wakes it, and in a game it does not come.
#[test]
fn the_clock_at_rest_comes_and_goes() {
    let card = empty_card("rest");
    let (events, board) = mpsc::channel();
    let overrides = Overrides {
        rest_after: Some(Duration::from_millis(100)),
        ..Overrides::default()
    };
    let mut app = app_overridden(
        &card,
        SharedStore::default(),
        Some(board),
        capabilities(true),
        TestClock::at(Some(DEC_15_2330)),
        overrides,
    );
    let codes = |b: &Board| codes_from_board(b, Orientation::WhiteBottom);
    let mut position = Board::new();
    events
        .send(BoardEvent::Pieces(codes(&position)))
        .expect("sent");
    tick_until(&mut app, |app| app.ui().resting());
    assert_eq!(app.session().phase(), Phase::HumanToMove);
    // A touch: awake, on Home, and nothing else done.
    app.command(Command::Wake);
    assert!(!app.ui().resting());
    assert_eq!(app.session().game().ply_count(), 0);
    let shown = ui_model::view(app.session(), app.ui(), &app.opponent, app.now());
    assert!(matches!(shown, ui_model::View::Home(_)));
    tick_until(&mut app, |app| app.ui().resting());
    // A move: awake, and a game in progress keeps it away.
    if let Some(pawn) = position.remove_piece_at(Square::E2) {
        position.set_piece_at(Square::E4, pawn);
    }
    events
        .send(BoardEvent::Pieces(codes(&position)))
        .expect("sent");
    tick_until(&mut app, |app| app.session().game().ply_count() == 1);
    assert!(!app.ui().resting());
    let until = Instant::now() + Duration::from_millis(300);
    while Instant::now() < until {
        app.tick();
        assert!(!app.ui().resting(), "in a game");
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = std::fs::remove_dir_all(card);
}

/// Home at start (#176): over the game the board's first reading makes ready, the pieces already
/// in the starting position; a move played shows the game. The board first read without the
/// starting position: Home, until it is set up, which starts a game that shows.
#[test]
fn home_at_start_until_the_board_starts_a_game() {
    let codes = |b: &Board| codes_from_board(b, Orientation::WhiteBottom);
    let shown = |app: &App| ui_model::view(app.session(), app.ui(), &app.opponent, app.now());
    let card = empty_card("home");
    let (events, board) = mpsc::channel();
    let mut app = app(&card, SharedStore::default(), Some(board));
    assert!(matches!(shown(&app), ui_model::View::Home(_)));
    events
        .send(BoardEvent::Pieces(codes(&Board::new())))
        .expect("sent");
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    assert!(
        matches!(shown(&app), ui_model::View::Home(_)),
        "a game ready"
    );
    let mut position = Board::new();
    if let Some(pawn) = position.remove_piece_at(Square::E2) {
        position.set_piece_at(Square::E4, pawn);
    }
    events
        .send(BoardEvent::Pieces(codes(&position)))
        .expect("sent");
    tick_until(&mut app, |app| app.session().game().ply_count() == 1);
    assert!(!matches!(shown(&app), ui_model::View::Home(_)), "a game");

    let (events, board) = mpsc::channel();
    let mut app = self::app(&card, SharedStore::default(), Some(board));
    events
        .send(BoardEvent::Pieces(codes(&Board::empty())))
        .expect("sent");
    tick_until(&mut app, |app| {
        app.session().board_seen(Orientation::WhiteBottom).is_some()
    });
    assert!(matches!(shown(&app), ui_model::View::Home(_)));
    events
        .send(BoardEvent::Pieces(codes(&Board::new())))
        .expect("sent");
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    assert!(
        matches!(shown(&app), ui_model::View::Game(_)),
        "the game started"
    );
    let _ = std::fs::remove_dir_all(card);
}

/// The time set by hand goes to the wall clock, from the local time of the player's zone.
#[test]
fn the_time_set_by_hand_sets_the_clock() {
    let card = empty_card("set-by-hand");
    let clock = TestClock::at(None);
    let mut app = app_clocked(
        &card,
        SharedStore::default(),
        None,
        capabilities(false),
        clock.clone(),
    );
    app.tick();
    // From noon on 1 January 2026, one hour more: 13:00 in Paris, 12:00 UTC.
    app.command(Command::OpenSetTime);
    app.command(Command::TimeUp);
    app.command(Command::SaveTime);
    assert_eq!(clock.now(), Some(1_767_268_800));
    assert_eq!(clock.source(), Some(TimeSource::Hand));
    assert!(app.ui().local_now().is_some_and(|t| t.hour == 13));
    let _ = std::fs::remove_dir_all(card);
}

/// The time before the switch-off or restart: none at first.
#[test]
fn no_power_change_is_due_at_first() {
    let card = empty_card("power");
    let app = app(&card, SharedStore::default(), None);
    assert_eq!(app.power_due(), None);
    assert!(app.timings().start >= app.timings().engine);
    let _ = std::fs::remove_dir_all(card);
}

/// What the host does not give, the device lacks: the screens are told so.
#[test]
fn the_parts_not_given_are_lacking() {
    let card = empty_card("not-given");
    let mut all = capabilities(true);
    all.wifi = true;
    all.ble = true;
    all.audio_out = true;
    let app = app_with(&card, SharedStore::default(), None, all);
    let lacks = app.ui().capabilities();
    assert!(!lacks.wifi && !lacks.ble && !lacks.audio_out && !lacks.eboard);
    assert!(lacks.card);
    let _ = std::fs::remove_dir_all(card);
}

/// The board's first snapshot is logged as a FEN placement, its eighth rank first.
#[test]
fn a_snapshot_is_logged_as_a_placement() {
    let start = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    assert_eq!(
        placement(&start),
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR"
    );
    let mut codes = [PieceCode::Empty; 64];
    codes[4] = PieceCode::BlackKing;
    codes[63] = PieceCode::Other(13);
    assert_eq!(placement(&codes), "4k3/8/8/8/8/8/8/7?");
}
