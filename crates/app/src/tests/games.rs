use super::support::*;
use super::*;

/// Without a link to an e-board, the board is lost from the start, as one unplugged; the
/// provisional engine plays when the card has no Maia.
#[test]
fn a_device_without_an_eboard_link_starts_with_the_board_lost() {
    let card = empty_card("no-link");
    let mut app = app(&card, SharedStore::default(), None);
    assert!(!app.session().board_lost());
    app.tick();
    assert!(app.session().board_lost());
    assert_eq!(
        app.opponent,
        femtochess_engines::provisional::Provisional::new(1).name()
    );
    let _ = std::fs::remove_dir_all(card);
}

/// A move on the board keeps the game in the store; switched on again, the application offers
/// it, and saves the game it was playing as PGN on the card when it closes.
#[test]
fn the_game_in_progress_is_kept_and_offered_again() {
    let card = empty_card("kept");
    let store = SharedStore::default();
    let (events, board) = mpsc::channel();
    let mut first = app(&card, store.clone(), Some(board));
    let mut position = Board::new();
    let codes = |b: &Board| codes_from_board(b, Orientation::WhiteBottom);
    events
        .send(BoardEvent::Pieces(codes(&position)))
        .expect("sent");
    if let Some(pawn) = position.remove_piece_at(Square::E2) {
        position.set_piece_at(Square::E4, pawn);
    }
    events
        .send(BoardEvent::Pieces(codes(&position)))
        .expect("sent");
    tick_until(&mut first, |app| app.session().game().ply_count() == 1);
    assert!(store.get(interrupted::KEY).is_some(), "kept");
    first.close();
    let games = std::fs::read_dir(card.join("games"))
        .expect("games")
        .count();
    assert_eq!(games, 1);

    let (_events, board) = mpsc::channel();
    let second = app(&card, store, Some(board));
    let offer = second.session().interrupted_offer().expect("offered");
    assert_eq!(offer.game.ply_count(), 1);
    let _ = std::fs::remove_dir_all(card);
}

/// Plays 1. e4 on a new application over `card` and `store`, then closes it: its game saved.
fn play_and_close(card: &Path, store: SharedStore, capabilities: Capabilities) {
    play_and_close_at(card, store, capabilities, TestClock::at(Some(DEC_15_2330)));
}

/// The same, on `clock`.
fn play_and_close_at(
    card: &Path,
    store: SharedStore,
    capabilities: Capabilities,
    clock: TestClock,
) {
    let (events, board) = mpsc::channel();
    let mut app = app_clocked(card, store, Some(board), capabilities, clock);
    let mut position = Board::new();
    let codes = |b: &Board| codes_from_board(b, Orientation::WhiteBottom);
    events
        .send(BoardEvent::Pieces(codes(&position)))
        .expect("sent");
    if let Some(pawn) = position.remove_piece_at(Square::E2) {
        position.set_piece_at(Square::E4, pawn);
    }
    events
        .send(BoardEvent::Pieces(codes(&position)))
        .expect("sent");
    tick_until(&mut app, |app| app.session().game().ply_count() == 1);
    app.close();
}

/// The games of two boots: two files, even saved within the same second (#160).
#[test]
fn two_games_never_share_a_file() {
    let card = empty_card("two-games");
    let store = SharedStore::default();
    play_and_close(&card, store.clone(), capabilities(true));
    play_and_close(&card, store, capabilities(true));
    let games = std::fs::read_dir(card.join("games"))
        .expect("games")
        .count();
    assert_eq!(games, 2);
    let _ = std::fs::remove_dir_all(card);
}

/// A game saved by the board is found again in its list, and replayed on the board; closed in the
/// middle, the application saves nothing more, and keeps no game in progress.
#[test]
fn a_saved_game_is_listed_and_replayed() {
    use femtochess_ui_model::{View, view};
    let card = empty_card("replay");
    let store = SharedStore::default();
    play_and_close(&card, store.clone(), capabilities(true));
    // The game played is over for the store: the next application offers none.
    store.clone().remove(interrupted::KEY).expect("forgotten");
    let (events, board) = mpsc::channel();
    let mut app = app(&card, store.clone(), Some(board));
    let show = |b: &Board| {
        let codes = codes_from_board(b, Orientation::WhiteBottom);
        events.send(BoardEvent::Pieces(codes)).expect("sent");
    };
    show(&Board::new());
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    let shown = |app: &App| view(app.session(), app.ui(), "Maia", app.now());
    app.command(Command::OpenGames);
    let View::Games(list) = shown(&app) else {
        panic!("the games")
    };
    assert_eq!(list.items.len(), 1);
    app.command(Command::PickGame(0));
    app.command(Command::ReplayOnBoard);
    assert!(app.session().replaying());
    assert_eq!(app.board_lights().len(), 2, "e2 and e4 lit");
    let mut position = Board::new();
    if let Some(pawn) = position.remove_piece_at(Square::E2) {
        position.set_piece_at(Square::E4, pawn);
    }
    show(&position);
    tick_until(&mut app, |app| app.session().phase() == Phase::Replayed);
    app.close();
    let games = std::fs::read_dir(card.join("games"))
        .expect("games")
        .count();
    assert_eq!(games, 1, "nothing saved of the replay");
    assert!(store.get(interrupted::KEY).is_none());
    let _ = std::fs::remove_dir_all(card);
}

/// A game won against Maia counts in the player's rating, kept on the card; said to be a guest's
/// afterwards, it no longer does, and its file names them. The rating is read again at the next
/// start.
#[test]
fn the_players_rating_is_kept_and_a_guests_game_renamed() {
    use femtochess_core::{estimate, shakmaty::Role};
    let card = empty_card("rating");
    let (events, board) = mpsc::channel();
    let mut first = app(&card, SharedStore::default(), Some(board));
    // The provisional engine stands for Maia.
    first.ui.set_maia(true);
    let show = |b: &Board| {
        let codes = codes_from_board(b, Orientation::WhiteBottom);
        events.send(BoardEvent::Pieces(codes)).expect("sent");
    };
    show(&Board::new());
    let playing = |app: &App| app.session().phase() == Phase::HumanToMove;
    tick_until(&mut first, playing);
    while first.session().game().ply_count() < 10 {
        let mut after = first.session().game().current().clone();
        let m = match first.session().phase() {
            Phase::EngineMoveToPlay(m) => m,
            _ => after.legal_moves()[0],
        };
        after.play_unchecked(m);
        let plies = first.session().game().ply_count();
        show(after.board());
        tick_until(&mut first, |app| {
            app.session().game().ply_count() > plies
                && app.session().phase() != Phase::EngineThinking
        });
    }
    // White wins: the kings alone in the centre.
    let mut kings = Board::empty();
    kings.set_piece_at(Square::E4, Role::King.of(Color::White));
    kings.set_piece_at(Square::D5, Role::King.of(Color::Black));
    show(&kings);
    tick_until(&mut first, |app| {
        matches!(app.session().phase(), Phase::Over(_))
    });
    let kept = || {
        let text = std::fs::read_to_string(card.join(estimate::PATH)).expect("the rating");
        estimate::Estimate::from_toml(&text)
    };
    let game = || {
        let mut files = std::fs::read_dir(card.join("games")).expect("games");
        let file = files.next().expect("a game").expect("read").path();
        assert!(files.next().is_none(), "one file");
        std::fs::read_to_string(file).expect("the game")
    };
    assert_eq!(kept().games, 1);
    assert!(game().contains("[White \"Player\"]"));
    first.command(Command::WhoPlayed(true));
    assert_eq!(kept().games, 0);
    assert!(game().contains("[White \"Guest\"]"));
    assert!(game().contains("[BlackType \"program\"]"));
    assert!(game().contains("[FemtoAids \"none\"]"));
    first.command(Command::WhoPlayed(false));
    assert!(game().contains("[White \"Player\"]"));
    let rating = kept();
    assert_eq!(rating.games, 1);
    drop(first);
    let (_events, board) = mpsc::channel();
    let second = app(&card, SharedStore::default(), Some(board));
    assert_eq!(second.ui().estimate(), &rating);
    let _ = std::fs::remove_dir_all(card);
}

/// A puzzle of the card solved on the board: its lights, the progress kept on the card and read
/// again by the next application; no game saved.
#[test]
fn a_puzzle_is_solved_and_the_progress_kept() {
    let card = empty_card("puzzle");
    install_test_puzzle(&card);

    let store = SharedStore::default();
    let (events, board) = mpsc::channel();
    let mut first = app(&card, store.clone(), Some(board));
    let show = |b: &Board| {
        let codes = codes_from_board(b, Orientation::WhiteBottom);
        events.send(BoardEvent::Pieces(codes)).expect("sent");
    };
    show(&Board::new());
    tick_until(&mut first, |app| app.session().actual_board().is_some());
    first.command(Command::OpenPuzzles);
    first.command(Command::NextPuzzle);
    let solver = first.ui().puzzle().expect("a puzzle").clone();
    assert!(first.board_lights().len() > 4, "the squares to set up");
    show(&solver.expected());
    tick_until(&mut first, |app| {
        app.ui().puzzle().is_some_and(|p| p.answer().is_some())
    });
    assert!(first.board_lights().is_empty());
    let mut after = solver.game().current().clone();
    let answer = first
        .ui()
        .puzzle()
        .and_then(femtochess_core::exercise::Exercise::answer);
    after.play_unchecked(answer.expect("an answer"));
    show(after.board());
    tick_until(&mut first, |app| {
        app.ui().puzzle_progress().is_some_and(|p| p.solved == 1)
    });
    first.close();
    assert!(!card.join("games").exists(), "no game");

    let (_events, board) = mpsc::channel();
    let second = app(&card, store, Some(board));
    assert_eq!(
        second.ui().puzzle_progress(),
        first.ui().puzzle_progress(),
        "kept"
    );
    let _ = std::fs::remove_dir_all(card);
}

/// A game is named and dated by the local time of the player's zone (Paris by default: 00:30 on
/// the 16th for 23:30 UTC on the 15th), with UTC's date and time as PGN's `UTCDate` and
/// `UTCTime`; without a time, numbered, its date unknown and no UTC tags.
#[test]
fn games_are_dated_in_the_local_time() {
    let card = empty_card("local-date");
    play_and_close(&card, SharedStore::default(), capabilities(true));
    let pgn = std::fs::read_to_string(card.join("games/2026-12-16-003005.pgn")).expect("named");
    assert!(pgn.contains("[Date \"2026.12.16\"]"), "{pgn}");
    assert!(
        pgn.contains("[UTCDate \"2026.12.15\"]\n[UTCTime \"23:30:05\"]"),
        "{pgn}"
    );

    play_and_close_at(
        &card,
        SharedStore::default(),
        capabilities(true),
        TestClock::at(None),
    );
    let pgn = std::fs::read_to_string(card.join("games/game-0001.pgn")).expect("numbered");
    assert!(pgn.contains("[Date \"????.??.??\"]"), "{pgn}");
    assert!(
        !pgn.contains("UTCDate") && !pgn.contains("UTCTime"),
        "{pgn}"
    );
    let _ = std::fs::remove_dir_all(card);
}

/// Without a card, nothing is written where it would be.
#[test]
fn without_a_card_nothing_is_saved() {
    let card = empty_card("no-card");
    let mut without = capabilities(true);
    without.card = false;
    play_and_close(&card, SharedStore::default(), without);
    assert!(!card.join("games").exists());
    let _ = std::fs::remove_dir_all(card);
}

#[test]
fn the_osa_draw_shows_and_saves_the_last_move_of_the_repetition() {
    use femtochess_core::{commands::Mode, game::Game, shakmaty::fen::Fen};

    let card = empty_card("osa-draw");
    let store = SharedStore::default();
    let (events, board) = mpsc::channel();
    let mut app = app(&card, store.clone(), Some(board));
    app.ui.set_language(ui_model::Language::It);
    // The Renaissance position after 50.a4. Maia plays White.
    let start = "8/8/1p6/p1p1k2p/P1P4P/1P2K3/8/8 b - - 0 50"
        .parse::<Fen>()
        .expect("FEN")
        .into_position(CastlingMode::Standard)
        .expect("position");
    let mut game = Game::from_position(start);
    for uci in ["e5f5", "e3f3", "f5e5", "f3e3", "e5f5", "e3f3", "f5e5"] {
        let mv = uci
            .parse::<UciMove>()
            .expect("uci")
            .to_move(game.current())
            .expect("legal");
        assert!(game.play(mv));
    }
    let codes = |board: &Board| codes_from_board(board, Orientation::WhiteBottom);
    events
        .send(BoardEvent::LogicalPieces(codes(game.current().board())))
        .expect("initial position");
    app.tick();
    let effects = app.session.play_on(
        &game,
        Color::Black,
        Orientation::BlackBottom,
        Mode::Normal,
        app.now(),
    );
    let id = effects
        .iter()
        .find_map(|e| match e {
            Effect::Search { id, .. } => Some(*id),
            _ => None,
        })
        .expect("White to move");
    let mv = "f3e3"
        .parse::<UciMove>()
        .expect("uci")
        .to_move(game.current())
        .expect("54.Ke3");
    app.session.on_engine_move(id, mv, app.now());
    events
        .send(BoardEvent::LogicalPieces(codes(
            &app.session.expected_board(),
        )))
        .expect("final position");
    events.send(BoardEvent::Draw).expect("result");
    app.tick();
    assert_eq!(app.session.phase(), Phase::Over(GameEnd::Draw));
    assert!(app.session.clock().running().is_none());
    assert!(store.get(interrupted::KEY).is_none());
    let ui_model::View::Game(view) = ui_model::view(app.session(), app.ui(), "Maia", app.now())
    else {
        panic!("game screen");
    };
    assert!(view.game_over);
    assert_eq!(view.detail, "Patta");
    let path = &app.saved[&app.session.game_id()];
    let pgn = std::fs::read_to_string(card.join(path)).expect("saved game");
    assert!(pgn.contains("[Result \"1/2-1/2\"]"), "{pgn}");
    assert!(pgn.trim_end().ends_with("54. Ke3 1/2-1/2"), "{pgn}");
    let _ = std::fs::remove_dir_all(card);
}

#[test]
fn flipping_an_osa_diagram_plays_black_without_rotating_the_moves() {
    use femtochess_ui_model::{View, view};

    let card = empty_card("osa-flip");
    let (events, board) = mpsc::channel();
    let (requests, sent) = mpsc::channel();
    let mut app = app_lit(&card, board, requests);
    let codes = |board: &Board| codes_from_board(board, Orientation::WhiteBottom);
    let start = codes(&Board::new());
    events.send(BoardEvent::LogicalPieces(start)).expect("sent");
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    app.command(Command::OpenSetup);
    app.command(Command::ToggleCastling(0));
    app.command(Command::FlipBoard);
    let View::Setup(setup) = view(app.session(), app.ui(), "Maia", app.now()) else {
        panic!("setup view");
    };
    assert!(
        setup.board.squares[0]
            .piece
            .expect("white rook on h1")
            .white
    );
    assert!(
        !setup.board.squares[63]
            .piece
            .expect("black rook on a8")
            .white
    );
    assert!(!setup.castling[0].selected);
    assert!(setup.castling[1..].iter().all(|c| c.selected));
    app.command(Command::ToggleCastling(0));
    app.command(Command::StartFromSetup);
    assert_eq!(app.session().human(), Color::Black);
    assert_eq!(app.session().game().current(), &Chess::default());
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    app.tick();
    let Phase::EngineMoveToPlay(mv) = app.session().phase() else {
        panic!("white opening");
    };
    assert!(sent.try_iter().any(|request| request
        == BoardRequest::EngineMove {
            mv,
            before: Box::new(start),
            flip_opening: true,
        }));
    let after = app.session().expected_board();
    events
        .send(BoardEvent::LogicalPieces(codes(&after)))
        .expect("sent");
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    let mut position = app.session().game().current().clone();
    assert_eq!(position.turn(), Color::Black);
    position.play_unchecked(position.legal_moves()[0]);
    events
        .send(BoardEvent::LogicalPieces(codes(position.board())))
        .expect("sent");
    tick_until(&mut app, |app| app.session().game().ply_count() == 2);
    assert_eq!(app.session().game().current(), &position);
    let _ = std::fs::remove_dir_all(card);
}

/// The engine's move to play is lit on the board, from then to, in the board's numbering (here
/// the board turned round: the player has Black, the engine opens); once it stands on the board,
/// the lights go out (PicoChess's `light_squares_on_revelation` and `clear_light_on_revelation`).
#[test]
fn the_engines_move_is_lit_on_the_board() {
    let card = empty_card("lights");
    let (events, board) = mpsc::channel();
    let (requests, lights) = mpsc::channel();
    let mut app = app_lit(&card, board, requests);
    let codes = |b: &Board| codes_from_board(b, Orientation::BlackBottom);
    events
        .send(BoardEvent::Pieces(codes(&Board::new())))
        .expect("sent");
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    app.tick();
    let Phase::EngineMoveToPlay(m) = app.session().phase() else {
        panic!("the engine's move to play");
    };
    let fields: Vec<Field> = move_squares(m)
        .into_iter()
        .map(|s| Orientation::BlackBottom.field(s))
        .collect();
    assert_eq!(lights.try_recv(), Ok(BoardRequest::Lights(fields.clone())));
    assert_eq!(
        lights.try_recv(),
        Ok(BoardRequest::EngineMove {
            mv: m,
            before: Box::new(codes(&Board::new())),
            flip_opening: false,
        })
    );
    app.tick();
    assert!(matches!(lights.try_recv(), Err(mpsc::TryRecvError::Empty)));
    assert_eq!(app.board_lights(), fields);
    // Played on the board: off.
    let after = app.session().expected_board();
    events
        .send(BoardEvent::Pieces(codes(&after)))
        .expect("sent");
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    app.tick();
    assert_eq!(lights.try_recv(), Ok(BoardRequest::Lights(Vec::new())));
    let _ = std::fs::remove_dir_all(card);
}
