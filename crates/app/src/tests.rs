use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::preferences::{self, Opponent, Preferences};
use femtochess_core::reader::{BoardEvent, BoardRequest};
use femtochess_core::session::{Effect, Phase, Session, Settings};
use femtochess_core::shakmaty::{Board, Chess, Color, Position, Square};
use femtochess_engines::Engine;
use femtochess_engines::worker::EngineWorker;
use femtochess_platform::{
    AudioSource, Capabilities, Connection, Found, HttpRequest, HttpResponse, Secrets, Store,
    Threads, TimeSource, WallClock, WifiFailure, WifiNetwork,
};

use super::engines::{engine_limits, rom_programs};
use super::*;
use femtochess_wifi::service::State as WifiState;

/// Every program offered on a ROM is played by a machine of `femtochess_retro`.
#[test]
fn every_rom_program_is_played_by_a_machine() {
    for set in rom_programs() {
        assert!(femtochess_retro::machines::plays(set), "{set}");
    }
}

/// Exercise the actual menu values, including non-consecutive levels.
#[test]
#[ignore = "needs the ROMs"]
fn hmcs_menu_levels_play_from_their_roms() {
    check_menu_levels(&["cpchess2", "pchess", "electrio", "mk12", "pmicrodx"]);
    check_menu_levels(&["sjunior", "sroyal", "granada", "supra"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn elite_2265_menu_levels_play_from_their_roms() {
    check_menu_levels(&["feagv2", "feagv3"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn elite_2325_menu_levels_play_from_their_roms() {
    check_menu_levels(&["feagv6", "feagv6_oc", "feagv7a_oc", "feagv7c_oc"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn elite_v9_menu_levels_play_from_their_roms() {
    check_menu_levels(&[
        "feagv9",
        "feagv9_oc",
        "feagv9a",
        "feagv9a_oc",
        "feagv9b",
        "feagv9b_oc",
        "feagv9c",
        "feagv9c_oc",
    ]);
}

#[test]
#[ignore = "needs the ROMs"]
fn genius66_menu_levels_play_from_their_roms() {
    check_menu_levels(&["gen32_oc", "gen32a_oc", "gen32l_oc"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn modular24_menu_levels_play_from_their_roms() {
    check_menu_levels(&[
        "port32_oc",
        "port32a_oc",
        "port32b_oc",
        "lyon32_oc",
        "van32_oc",
        "lond32_oc",
    ]);
}

#[test]
#[ignore = "needs the ROMs"]
fn berlin24_menu_levels_play_from_their_roms() {
    check_menu_levels(&["berl16_oc", "berl16a_oc", "berl16l_oc"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn cc1_menu_levels_play_from_their_roms() {
    check_menu_levels(&["cc1", "cc1x"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn conic_menu_levels_play_from_their_roms() {
    check_menu_levels(&["cncchess2", "cncchess2x"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn saitek_dpp_menu_levels_play_from_their_roms() {
    check_menu_levels(&["coronax", "tkingx"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn milano_menu_levels_play_from_their_roms() {
    check_menu_levels(&["milano10", "milanoa10", "nshort10", "nshort20"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn amsterdam_menu_levels_play_from_their_roms() {
    check_menu_levels(&["concams", "concams5", "concams8"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn osa_menu_levels_play_from_their_roms() {
    check_menu_levels(&[
        "osa_maestroa",
        "osa_maestro",
        "osa_maestroa2",
        "osa_maestrob1",
        "osa_maestrob2",
        "osa_maestrob3",
        "osa_maestroc1",
        "osa_maestroc2",
        "osa_maestroc3",
        "osa_maestrod2",
        "osa_maestrodp",
        "osa_maestrodpp",
        "osa_analystb",
        "osa_analystc1",
        "osa_analystc2",
        "osa_analystc3",
        "osa_analystd1",
        "osa_analyst",
        "osa_analystdp",
        "osa_analystdpp",
        "osa_bforce",
        "osa_sparc",
        "osa_sparc512a",
    ]);
}

#[test]
#[ignore = "needs the ROMs"]
fn arm_menu_levels_play_from_their_roms() {
    check_menu_levels(&[
        "risc2500",
        "risc2500a",
        "montreux",
        "tascr30",
        "tascr30a",
        "tascr30b",
        "tascr30g",
        "tascr40",
        "tascr40a",
        "tascr40b",
        "tascr40g",
        "mrisc",
        "mrisca",
        "mrisc2",
    ]);
}

#[test]
#[ignore = "needs the ROMs"]
fn u880_menu_levels_play_from_their_roms() {
    check_menu_levels(&["lc80e", "poly880s", "slc1a"]);
}

#[test]
#[ignore = "needs the ROMs"]
fn h8s_menu_levels_play_from_their_roms() {
    check_menu_levels(&["sdiamond", "ssapphire"]);
}

fn check_menu_levels(sets: &[&str]) {
    use femtochess_core::shakmaty::uci::UciMove;
    use femtochess_retro::{machines, rom};

    let start = Chess::default();
    let mut position = start.clone();
    let e4 = "e2e4"
        .parse::<UciMove>()
        .expect("e4")
        .to_move(&position)
        .expect("legal");
    position.play_unchecked(e4);
    let history = [start, position.clone()];
    for &set in sets {
        let archive = femtochess_test_support::rom_archive(rom::archive_set(set));
        let bytes = rom::load_set(&archive, set).expect(set);
        let mut engine = machines::engine(set, &bytes).expect(set);
        let levels = preferences::vintage_levels(set);
        assert!(!levels.is_empty());
        for level in levels {
            engine.set_option("Level", level.option);
            let result = engine.go(&position, &history, &femtochess_engines::Limits::default());
            assert!(
                result.is_some_and(|r| position.is_legal(r.best)),
                "{set} level {}",
                level.option
            );
        }
    }
}

/// std's threads, as the PC starts them.
#[derive(Debug)]
struct StdThreads;

impl Threads for StdThreads {
    fn spawn(&self, name: &str, run: Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>> {
        std::thread::Builder::new().name(name.into()).spawn(run)
    }
}

/// A store in memory, shared by the applications of a test (a board switched off and on).
#[derive(Clone, Debug, Default)]
struct SharedStore(Arc<Mutex<HashMap<String, Vec<u8>>>>);

impl Store for SharedStore {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.0.lock().ok()?.get(key).cloned()
    }

    fn set(&mut self, key: &str, value: &[u8]) -> std::io::Result<()> {
        if let Ok(mut values) = self.0.lock() {
            values.insert(key.to_string(), value.to_vec());
        }
        Ok(())
    }

    fn remove(&mut self, key: &str) -> std::io::Result<()> {
        if let Ok(mut values) = self.0.lock() {
            values.remove(key);
        }
        Ok(())
    }
}

/// 2026-12-15 23:30:05 UTC: 00:30 on the 16th in Paris.
const DEC_15_2330: u64 = 1_797_377_405;

/// A wall clock that stands still at its time (none: not known), shared by its copies; set by
/// hand, it says so.
#[derive(Clone, Debug)]
struct TestClock(Arc<Mutex<(Option<u64>, Option<TimeSource>)>>);

impl TestClock {
    fn at(seconds: Option<u64>) -> TestClock {
        let source = seconds.map(|_| TimeSource::Network);
        TestClock(Arc::new(Mutex::new((seconds, source))))
    }
}

impl WallClock for TestClock {
    fn now(&self) -> Option<u64> {
        self.0.lock().ok()?.0
    }

    fn source(&self) -> Option<TimeSource> {
        self.0.lock().ok()?.1
    }

    fn set(&mut self, seconds: u64) -> std::io::Result<()> {
        if let Ok(mut clock) = self.0.lock() {
            *clock = (Some(seconds), Some(TimeSource::Hand));
        }
        Ok(())
    }
}

/// A board with a screen and an e-board link, nothing else: no sound, no radio.
fn capabilities(eboard: bool) -> Capabilities {
    Capabilities {
        screen: Some(femtochess_platform::Screen {
            width: 480,
            height: 480,
            pixel_pitch_um: 99,
            touch: true,
        }),
        eboard,
        card: true,
        ble: false,
        wifi: false,
        audio_out: false,
        microphone: false,
        engine_memory: 32 << 20,
        maia_and_gaia: false,
        cores: 2,
        failed: Vec::new(),
    }
}

/// An empty card of its own, in the temporary folder.
fn empty_card(name: &str) -> PathBuf {
    let card = std::env::temp_dir().join(format!("femtochess-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    card
}

/// Progress counts checked sets, even if the card is missing all of them.
#[test]
fn rom_scan_completes_on_an_empty_card() {
    let mut next = 0;
    let offered =
        crate::rom_cache::vintages(&empty_card("rom-scan"), None, false, |checked, total| {
            assert_eq!(total, rom_programs().len());
            assert_eq!(checked, next);
            next += 1;
        });
    assert_eq!(next, rom_programs().len() + 1);
    assert_eq!(offered.programs, ["turochamp", "microchess"]);
    assert!(offered.modules.is_empty());
}

/// The application on `card`, with `store` as its NVS and the e-board's events from `board`.
fn app(card: &Path, store: SharedStore, board: Option<Receiver<BoardEvent>>) -> App {
    let capabilities = capabilities(board.is_some());
    app_with(card, store, board, capabilities)
}

/// The same, with these capabilities.
fn app_with(
    card: &Path,
    store: SharedStore,
    board: Option<Receiver<BoardEvent>>,
    capabilities: Capabilities,
) -> App {
    app_clocked(
        card,
        store,
        board,
        capabilities,
        TestClock::at(Some(DEC_15_2330)),
    )
}

/// The same, on `clock`.
fn app_clocked(
    card: &Path,
    store: SharedStore,
    board: Option<Receiver<BoardEvent>>,
    capabilities: Capabilities,
    clock: TestClock,
) -> App {
    app_overridden(
        card,
        store,
        board,
        capabilities,
        clock,
        Overrides::default(),
    )
}

/// The same, with the host's `overrides`.
fn app_overridden(
    card: &Path,
    store: SharedStore,
    board: Option<Receiver<BoardEvent>>,
    capabilities: Capabilities,
    clock: TestClock,
    overrides: Overrides,
) -> App {
    let parts = Parts {
        capabilities,
        card: card.to_path_buf(),
        store: Box::new(store),
        clock: Box::new(clock),
        secrets: Box::new(|| Box::new(MemorySecrets::default()) as Box<dyn Secrets>),
        threads: Arc::new(StdThreads),
        board,
        board_requests: None,
        speaker: None,
        phone: None,
        network: None,
        free_space: None,
        update: None,
    };
    let config = Config {
        seed: 1,
        overrides,
        ..Config::default()
    };
    App::new(config, parts).expect("the application")
}

/// The application on an empty card, the e-board's events from `board`, its requests to
/// `requests`.
fn app_lit(card: &Path, board: Receiver<BoardEvent>, requests: Sender<BoardRequest>) -> App {
    let parts = Parts {
        capabilities: capabilities(true),
        card: card.to_path_buf(),
        store: Box::new(SharedStore::default()),
        clock: Box::new(TestClock::at(Some(DEC_15_2330))),
        secrets: Box::new(|| Box::new(MemorySecrets::default()) as Box<dyn Secrets>),
        threads: Arc::new(StdThreads),
        board: Some(board),
        board_requests: Some(requests),
        speaker: None,
        phone: None,
        network: None,
        free_space: None,
        update: None,
    };
    let config = Config {
        seed: 1,
        ..Config::default()
    };
    App::new(config, parts).expect("the application")
}

/// Ticks until `done`, for at most a few seconds.
fn tick_until(app: &mut App, done: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(app) {
        assert!(Instant::now() < deadline, "not done in time");
        app.tick();
        std::thread::sleep(Duration::from_millis(10));
    }
}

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

fn install_test_puzzle(card: &Path) {
    let mut builder = femtochess_puzzles::Builder::new();
    let added = builder.add(
        "0000H",
        "r4rk1/pp3ppp/8/2bqp2b/3N4/P2Bn2P/1PPN1P2/R1BQ1RK1 w - - 1 15",
        "d1h5 d5g2",
        916,
        femtochess_puzzles::themes(["mateIn1"]),
    );
    assert!(added.is_some());
    let path = card.join(femtochess_puzzles::PATH);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("created");
    let mut file = std::fs::File::create(path).expect("created");
    builder.write("test", &mut file).expect("written");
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

/// The time before the switch-off or restart: none at first.
#[test]
fn no_power_change_is_due_at_first() {
    let card = empty_card("power");
    let app = app(&card, SharedStore::default(), None);
    assert_eq!(app.power_due(), None);
    assert!(app.timings().start >= app.timings().engine);
    let _ = std::fs::remove_dir_all(card);
}

/// Secrets shared by the applications of a test (a board switched off and on).
#[derive(Clone, Debug, Default)]
struct SharedSecrets(Arc<Mutex<HashMap<String, String>>>);

impl Secrets for SharedSecrets {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().ok()?.get(key).cloned()
    }

    fn set(&mut self, key: &str, value: &str) -> std::io::Result<()> {
        if let Ok(mut values) = self.0.lock() {
            values.insert(key.to_string(), value.to_string());
        }
        Ok(())
    }

    fn remove(&mut self, key: &str) -> std::io::Result<()> {
        if let Ok(mut values) = self.0.lock() {
            values.remove(key);
        }
        Ok(())
    }
}

/// A radio that finds no network, nor anything on it.
#[derive(Debug)]
struct Silent;

impl Wifi for Silent {
    fn scan(&mut self) -> std::io::Result<Vec<WifiNetwork>> {
        Ok(Vec::new())
    }

    fn connect(&mut self, _: &str, _: &str) -> Result<std::net::IpAddr, WifiFailure> {
        Err(WifiFailure::NotFound)
    }

    fn disconnect(&mut self) {}

    fn is_connected(&mut self) -> bool {
        false
    }

    fn start_access_point(&mut self, _: &str, _: &str) -> std::io::Result<std::net::IpAddr> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn stop_access_point(&mut self) {}
}

impl Http for Silent {
    fn send(&self, _: &HttpRequest<'_>) -> std::io::Result<HttpResponse> {
        Err(std::io::ErrorKind::NotConnected.into())
    }
}

impl LocalNetwork for Silent {
    fn connect(&self, _: &str, _: u16, _: Duration) -> std::io::Result<Box<dyn Connection>> {
        Err(std::io::ErrorKind::NotConnected.into())
    }

    fn browse(&self, _: &str, _: Duration) -> Vec<Found> {
        Vec::new()
    }
}

/// The network's parts, on a radio that finds nothing.
fn silent_network() -> Network {
    Network {
        wifi: Some(Box::new(Silent)),
        wifi_port: 0,
        http: Arc::new(Silent),
        local: Arc::new(Silent),
    }
}

/// The application on `card`, without an e-board, with `secrets` and the network's parts: Wi-Fi
/// as `capabilities` say.
fn app_on_network(card: &Path, secrets: &SharedSecrets, capabilities: Capabilities) -> App {
    let secrets = secrets.clone();
    let parts = Parts {
        capabilities,
        card: card.to_path_buf(),
        store: Box::new(SharedStore::default()),
        clock: Box::new(TestClock::at(Some(DEC_15_2330))),
        secrets: Box::new(move || Box::new(secrets.clone()) as Box<dyn Secrets>),
        threads: Arc::new(StdThreads),
        board: None,
        board_requests: None,
        speaker: None,
        phone: None,
        network: Some(silent_network()),
        free_space: None,
        update: None,
    };
    let config = Config {
        seed: 1,
        ..Config::default()
    };
    App::new(config, parts).expect("the application")
}

/// The preferences on the card.
fn card_preferences(card: &Path) -> Preferences {
    let text = std::fs::read_to_string(card.join(preferences::PATH)).expect("the preferences");
    Preferences::from_toml(&text).0
}

/// The computer of the network chosen, its pairing's token in the secrets, and the strong
/// opponent; a device without Wi-Fi keeps them through a save of another preference (Maia plays,
/// no computer is used), and uses them again once Wi-Fi is up, or on a device that has it.
#[test]
fn a_start_without_the_network_keeps_the_computer_chosen() {
    let card = empty_card("computer");
    let computer = ("b1d9e".to_string(), "Study PC".to_string());
    let chosen = Preferences {
        computer: Some(computer.clone()),
        opponent: Opponent::Strong,
        ..Preferences::default()
    };
    std::fs::create_dir_all(card.join("config")).expect("a folder");
    std::fs::write(card.join(preferences::PATH), chosen.to_toml()).expect("written");
    let mut secrets = SharedSecrets::default();
    secrets
        .set(&femtochess_remote::service::token_key("b1d9e"), "token")
        .expect("kept");
    let used = |app: &App| app.engines.computer.as_ref().map(|c| c.0.clone());

    let mut app = app_on_network(&card, &secrets, capabilities(false));
    assert!(!app.capabilities().wifi);
    assert_eq!(used(&app), None, "no network: not used");
    assert_eq!(
        app.kind.0,
        Opponent::HumanLike,
        "Maia plays in Gaia's place"
    );
    assert_eq!(app.ui().preferences().computer, Some(computer.clone()));
    assert_eq!(app.ui().preferences().opponent, Opponent::Strong);
    // Another preference changed: the file keeps the computer and the strong opponent.
    app.command(Command::ToggleHumanTime);
    let saved = card_preferences(&card);
    assert!(!saved.human_time);
    assert_eq!(saved.computer, Some(computer.clone()));
    assert_eq!(saved.opponent, Opponent::Strong);
    // A new game against Maia a level up, the strong opponent not offered on New game: the
    // strong one stays chosen.
    app.command(Command::OpenNewGame);
    app.command(Command::Stronger);
    app.command(Command::Start);
    let saved = card_preferences(&card);
    assert_eq!(saved.elo, Preferences::default().elo + 100);
    assert_eq!(saved.opponent, Opponent::Strong);
    assert_eq!(app.kind.0, Opponent::HumanLike);

    // Wi-Fi up late: its services start, and the computer is used again, in Gaia's place.
    let mut with_wifi = capabilities(false);
    with_wifi.wifi = true;
    app.set_capabilities(with_wifi.clone());
    assert!(app.capabilities().wifi && app.ui().capabilities().wifi);
    assert!(app.lichess.is_some() && app.wifi().is_some());
    assert_eq!(used(&app), Some(computer.0.clone()));
    assert_eq!(app.kind.0, Opponent::Strong);
    // Lost again: kept, unused.
    app.set_capabilities(capabilities(false));
    assert_eq!(used(&app), None);
    assert_eq!(app.ui().preferences().computer, Some(computer.clone()));
    drop(app);

    // The same card in a device with Wi-Fi: used from the start.
    let app = app_on_network(&card, &secrets, with_wifi);
    assert_eq!(used(&app), Some(computer.0.clone()));
    assert_eq!(app.kind.0, Opponent::Strong);
    let _ = std::fs::remove_dir_all(card);
}

/// A file in the place of Gaia's network that is not its network (another network's, a copy cut
/// short): Gaia is not offered and Maia plays in its place, as without the file; the strong
/// opponent stays chosen.
#[test]
fn a_file_that_is_not_gaias_network_leaves_gaia_out() {
    let card = empty_card("not-gaia");
    let chosen = Preferences {
        opponent: Opponent::Strong,
        ..Preferences::default()
    };
    std::fs::create_dir_all(card.join("config")).expect("a folder");
    std::fs::write(card.join(preferences::PATH), chosen.to_toml()).expect("written");
    let network = card.join(femtochess_gaia::NETWORK);
    std::fs::create_dir_all(network.parent().expect("its folder")).expect("a folder");
    std::fs::write(&network, b"not a network").expect("written");
    let app = app(&card, SharedStore::default(), None);
    assert!(app.engines.gaia_network().exists() && !app.engines.has_gaia());
    assert_eq!(
        app.kind.0,
        Opponent::HumanLike,
        "Maia plays in Gaia's place"
    );
    assert_eq!(app.ui().preferences().opponent, Opponent::Strong);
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

/// At each request, the wall clock's time and the live machine's (none before it is live).
type Seen = Arc<Mutex<Vec<(f64, Option<f64>)>>>;

/// The Stratos, its machine's time noted at each request with the wall clock's.
struct Watched {
    machine: femtochess_retro::stratos::Stratos,
    started: Instant,
    seen: Seen,
}

impl Engine for Watched {
    fn name(&self) -> &str {
        self.machine.name()
    }

    fn set_option(&mut self, name: &str, value: &str) {
        self.machine.set_option(name, value);
    }

    fn new_game(&mut self) {
        self.machine.new_game();
    }

    fn idle(&mut self) -> Option<Duration> {
        self.machine.idle()
    }

    fn go(
        &mut self,
        position: &femtochess_core::shakmaty::Chess,
        history: &[femtochess_core::shakmaty::Chess],
        limits: &femtochess_engines::Limits,
    ) -> Option<femtochess_engines::SearchResult> {
        let seen = (
            self.started.elapsed().as_secs_f64(),
            self.machine.live_seconds(),
        );
        if let Ok(mut all) = self.seen.lock() {
            all.push(seen);
        }
        self.machine.go(position, history, limits)
    }
}

/// A vintage game in real time as the application plays it: the Stratos from the card at a
/// five-minute game (its `c1`), live as the preferences have it by default, on an engine
/// worker, against the session's clocks; the player moves after eight seconds each time
/// (longer than the hands take on the machine's board). The machine's time keeps pace with
/// the wall clock, so with the game's clocks, which count all of it, and its side's clock
/// counts its thinking.
#[test]
#[ignore = "needs the ROMs"]
fn a_live_machine_keeps_time_with_the_games_clocks() {
    use femtochess_core::shakmaty::Position;
    use femtochess_core::shakmaty::uci::UciMove;

    let archive = femtochess_test_support::rom_archive("stratos");
    let rom = femtochess_retro::rom::load_set(&archive, "stratos").expect("the Stratos's ROMs");
    let level = preferences::vintage_levels("stratos")
        .iter()
        .position(|level| level.option == "c1")
        .expect("c1");
    let prefs = Preferences {
        opponent: Opponent::Vintage,
        vintage: "stratos".into(),
        vintage_level: u8::try_from(level + 1).expect("a level"),
        ..Preferences::default()
    };
    let started = Instant::now();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut machine = Watched {
        machine: femtochess_retro::stratos::Stratos::new(
            femtochess_retro::stratos::Model::Stratos,
            &rom,
            "c1",
        ),
        started,
        seen: seen.clone(),
    };
    machine.set_option(
        femtochess_retro::follow::REAL_TIME,
        prefs.vintage_speed.option(),
    );
    let (tx, replies) = mpsc::channel();
    let mut worker = EngineWorker::spawn(Box::new(machine), tx, MIN_THINKING).expect("thread");
    let mut session = Session::new(Settings {
        cadence: prefs.game_cadence(),
        ..Settings::default()
    });
    let game = prefs.game_cadence();
    let now = || started.elapsed();
    let board = |board: &Board| codes_from_board(board, Orientation::WhiteBottom);
    session.on_board(&board(&Board::new()), now());
    let mut took = Vec::new();
    for ply in 0..5 {
        std::thread::sleep(Duration::from_secs(8));
        // The player's move: the first legal one in UCI order, shifted by the ply.
        let position = session.game().current().clone();
        let mut moves: Vec<_> = position.legal_moves().into_iter().collect();
        moves.sort_by_key(|m| UciMove::from_standard(*m).to_string());
        let mut after = position.clone();
        after.play_unchecked(moves[(ply * 5) % moves.len()]);
        let effects = session.on_board(&board(after.board()), now());
        let Some(Effect::Search {
            id,
            position,
            history,
            limits,
        }) = effects
            .into_iter()
            .find(|e| matches!(e, Effect::Search { .. }))
        else {
            panic!("no search")
        };
        let asked = now();
        worker.search(id, position, history, engine_limits(limits));
        let reply = replies
            .recv_timeout(Duration::from_secs(120))
            .expect("the machine's move");
        took.push(now().checked_sub(asked).unwrap().as_secs_f64());
        let best = reply.result.expect("no failure").expect("a move").best;
        session.on_engine_move(id, best, now());
        session.on_board(&board(&session.expected_board()), now());
    }
    let at = now();
    let left = |color| session.clock().remaining(color, at).as_secs_f64();
    let femtochess_core::clock::Cadence::Game(control) = game else {
        panic!("a game in five minutes")
    };
    let base = control.base.as_secs_f64();
    let seen = seen.lock().map(|s| s.clone()).unwrap_or_default();
    // The machine's time against the wall clock's at each move of the player, once live.
    let ahead: Vec<f64> = seen
        .iter()
        .filter_map(|&(wall, machine)| machine.map(|m| m - wall))
        .collect();
    let thought: f64 = took.iter().sum();
    eprintln!("the machine's moves took {took:.2?} s, its time ahead of the wall {ahead:.3?}");
    eprintln!(
        "clocks: White used {:.2} s, Black {:.2} s; {:.2} s since the game began",
        base - left(Color::White),
        base - left(Color::Black),
        at.as_secs_f64()
    );
    assert_eq!(ahead.len(), 4, "{seen:?}");
    let spread = ahead.iter().copied().fold(f64::MIN, f64::max)
        - ahead.iter().copied().fold(f64::MAX, f64::min);
    assert!(spread < 0.2, "{ahead:?}");
    assert!(((base - left(Color::Black)) - thought).abs() < 0.1);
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

/// A loudspeaker at 24 kHz that keeps what it is given to play, for the test to take its samples.
struct TestSpeaker(Arc<Mutex<Option<Box<dyn AudioSource>>>>);

impl AudioOut for TestSpeaker {
    fn sample_rate(&self) -> u32 {
        24_000
    }

    fn play(&mut self, source: Box<dyn AudioSource>) {
        if let Ok(mut given) = self.0.lock() {
            *given = Some(source);
        }
    }
}

/// Everything `source` plays until nothing more is to come, 256 samples at a time.
fn take_all(source: &mut dyn AudioSource) -> Vec<i16> {
    let mut out = Vec::new();
    loop {
        let mut chunk = [0i16; 256];
        let more = source.fill(&mut chunk);
        out.extend(chunk);
        if !more {
            return out;
        }
    }
}

/// The engine's move is heard as before the voice had its own thread: its cue, then the voice's
/// sentence (with the English man's voice, which the preferences' "en-m" stands for), sample for sample, and the application's tick does not wait for the
/// decoding.
#[test]
#[ignore = "needs the fetched data"]
fn the_engines_move_is_heard_its_cue_then_the_voice() {
    let card = empty_card("heard");
    let source = femtochess_test_support::data("");
    let voices = card_voices(&FolderFiles::new(source.clone()));
    let (sound, index) = voice::paths(voices.pack("en-m").expect("an English man's voice"));
    std::fs::create_dir_all(card.join(voice::DIR)).expect("folder");
    for path in [&sound, &index] {
        std::fs::copy(source.join(path), card.join(path)).expect("copied");
    }
    let given = Arc::new(Mutex::new(None));
    let speaker = given.clone();
    let mut capabilities = capabilities(true);
    capabilities.audio_out = true;
    let (events, board) = mpsc::channel();
    let parts = Parts {
        capabilities,
        card: card.clone(),
        store: Box::new(SharedStore::default()),
        clock: Box::new(TestClock::at(Some(DEC_15_2330))),
        secrets: Box::new(|| Box::new(MemorySecrets::default()) as Box<dyn Secrets>),
        threads: Arc::new(StdThreads),
        board: Some(board),
        board_requests: None,
        speaker: Some(Box::new(move || {
            Ok(Box::new(TestSpeaker(speaker)) as Box<dyn AudioOut>)
        })),
        phone: None,
        network: None,
        free_space: None,
        update: None,
    };
    let config = Config {
        seed: 1,
        ..Config::default()
    };
    let mut app = App::new(config, parts).expect("the application");
    let mut source = given
        .lock()
        .expect("given")
        .take()
        .expect("the loudspeaker plays the application's sounds");
    assert!(app.voice.is_some());
    // The board turned round: the player has Black, the engine opens. What the start says is
    // taken before the engine has moved (it thinks for 0.8 s at least).
    let codes = codes_from_board(&Board::new(), Orientation::BlackBottom);
    events.send(BoardEvent::Pieces(codes)).expect("sent");
    app.tick();
    take_all(source.as_mut());
    let mut longest = Duration::ZERO;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !matches!(app.session().phase(), Phase::EngineMoveToPlay(_)) {
        assert!(Instant::now() < deadline, "the engine did not move");
        let tick = Instant::now();
        app.tick();
        longest = longest.max(tick.elapsed());
        std::thread::sleep(Duration::from_millis(10));
    }
    let Phase::EngineMoveToPlay(m) = app.session().phase() else {
        panic!("the engine's move to play");
    };
    let mut expected = femtochess_audio::synth::render(Cue::EngineMove, 24_000);
    let files = FolderFiles::new(card.clone());
    let voices = card_voices(&files);
    let mut pack = open_voice(&files, voices.pack("en-m").expect("a pack"))
        .map_err(voice::Error::from)
        .and_then(|open| open())
        .expect("the voice");
    let ids = voice::move_clips(app.session().game().current(), m);
    let said = pack.sentence(&ids, 24_000).expect("read");
    expected.extend(said.expect("said"));
    let player = app.speaker.as_ref().expect("the loudspeaker");
    while !player.decoded() {
        assert!(Instant::now() < deadline, "the voice decodes too slowly");
        std::thread::sleep(Duration::from_millis(2));
    }
    let played = take_all(source.as_mut());
    assert!(played.len() >= expected.len());
    assert!(
        played[..expected.len()] == expected[..],
        "not the same sound"
    );
    assert!(played[expected.len()..].iter().all(|&s| s == 0));
    eprintln!("the longest tick: {longest:?}");
    let _ = std::fs::remove_dir_all(card);
}

/// What the stand-ins for Maia and Gaia saw: each one built and dropped, in order, and the most
/// of them alive at once.
#[derive(Clone, Debug, Default)]
struct Census(Arc<Mutex<(Vec<String>, usize, usize)>>);

impl Census {
    fn built(&self, name: &str) {
        if let Ok(mut census) = self.0.lock() {
            census.0.push(format!("{name} built"));
            census.1 += 1;
            census.2 = census.2.max(census.1);
        }
    }

    fn dropped(&self, name: &str) {
        if let Ok(mut census) = self.0.lock() {
            census.0.push(format!("{name} dropped"));
            census.1 -= 1;
        }
    }

    fn events(&self) -> Vec<String> {
        self.0.lock().map(|c| c.0.clone()).unwrap_or_default()
    }

    fn most(&self) -> usize {
        self.0.lock().map(|c| c.2).unwrap_or_default()
    }

    /// The makers of the stand-ins, counted here; Gaia's network told by its file's presence.
    fn makers(&self) -> engines::Makers {
        let (maia, gaia) = (self.clone(), self.clone());
        engines::Makers {
            maia: Arc::new(move |_, _, _, _| Ok(Counted::boxed("Maia", &maia))),
            gaia: Arc::new(move |_| Ok(Counted::boxed("Gaia", &gaia))),
            is_network: Arc::new(std::path::Path::exists),
        }
    }
}

/// A stand-in for Maia or Gaia: the provisional engine's moves, counted while it is alive.
struct Counted {
    name: &'static str,
    census: Census,
    engine: femtochess_engines::provisional::Provisional,
}

impl Counted {
    fn boxed(name: &'static str, census: &Census) -> Box<dyn Engine> {
        census.built(name);
        Box::new(Counted {
            name,
            census: census.clone(),
            engine: femtochess_engines::provisional::Provisional::new(1),
        })
    }
}

impl Engine for Counted {
    fn policy(
        &mut self,
        position: &Chess,
        _history: &[Chess],
        rating: u32,
        opponent: u32,
        stop: &femtochess_engines::StopFlag,
    ) -> Option<Vec<(femtochess_core::shakmaty::Move, f32)>> {
        if self.name != "Maia" || rating != opponent || stop.is_stopped() {
            return None;
        }
        let mv = femtochess_core::shakmaty::uci::UciMove::from_ascii(b"e2e4")
            .ok()?
            .to_move(position)
            .ok()?;
        Some(vec![(mv, if rating == 1600 { 0.625 } else { 0.375 })])
    }

    fn name(&self) -> &str {
        self.name
    }

    fn go(
        &mut self,
        position: &femtochess_core::shakmaty::Chess,
        history: &[femtochess_core::shakmaty::Chess],
        limits: &femtochess_engines::Limits,
    ) -> Option<femtochess_engines::SearchResult> {
        self.engine.go(position, history, limits)
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.census.dropped(self.name);
    }
}

/// An application whose Maia and Gaia are stand-ins counted in `census`, Maia's weights and
/// Gaia's network on its card: `opponent` plays (Maia, unless told otherwise); the e-board's
/// events from `board`, the board at its start, the player White and to move. Maia and Gaia do
/// not fit together (one big engine at a time).
fn counted_app(
    name: &str,
    census: &Census,
    opponent: Opponent,
    board: Receiver<BoardEvent>,
    events: &Sender<BoardEvent>,
) -> (App, PathBuf) {
    counted_app_fitting(name, census, opponent, false, board, events)
}

/// [`counted_app`], Maia and Gaia fitting `together` or not.
fn counted_app_fitting(
    name: &str,
    census: &Census,
    opponent: Opponent,
    together: bool,
    board: Receiver<BoardEvent>,
    events: &Sender<BoardEvent>,
) -> (App, PathBuf) {
    let card = empty_card(name);
    let mut caps = capabilities(true);
    caps.maia_and_gaia = together;
    let mut app = app_with(&card, SharedStore::default(), Some(board), caps);
    for file in [
        "engines/maia3/maia3-5m.safetensors",
        femtochess_gaia::NETWORK,
    ] {
        let path = card.join(file);
        std::fs::create_dir_all(path.parent().expect("its folder")).expect("a folder");
        std::fs::write(&path, b"a stand-in").expect("written");
    }
    app.engines.makers = census.makers();
    let kind = (opponent, app.kind.1.clone(), app.kind.2, app.kind.3.clone());
    app.replace_opponent(kind, 1500);
    let start = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    events.send(BoardEvent::Pieces(start)).expect("sent");
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    (app, card)
}

/// Plays `uci` on the board, from the game's position.
fn play_on_board(events: &Sender<BoardEvent>, app: &App, uci: &str) {
    use femtochess_core::shakmaty::uci::UciMove;
    let mut position = app.session().game().current().clone();
    let m = UciMove::from_ascii(uci.as_bytes())
        .expect("UCI")
        .to_move(&position)
        .expect("legal");
    femtochess_core::shakmaty::Position::play_unchecked(&mut position, m);
    let codes = codes_from_board(
        femtochess_core::shakmaty::Position::board(&position),
        Orientation::WhiteBottom,
    );
    events.send(BoardEvent::Pieces(codes)).expect("sent");
}

/// An engine whose computer answers only once `failures` searches have failed.
struct Failing {
    failures: usize,
    engine: femtochess_engines::provisional::Provisional,
    failed: bool,
}

impl Engine for Failing {
    fn name(&self) -> &'static str {
        "Failing"
    }

    fn go(
        &mut self,
        position: &femtochess_core::shakmaty::Chess,
        history: &[femtochess_core::shakmaty::Chess],
        limits: &femtochess_engines::Limits,
    ) -> Option<femtochess_engines::SearchResult> {
        self.failed = self.failures > 0;
        if self.failed {
            self.failures -= 1;
            return None;
        }
        self.engine.go(position, history, limits)
    }

    fn failure(&self) -> Option<femtochess_engines::EngineError> {
        self.failed
            .then(|| femtochess_engines::EngineError::Unreachable("cut".into()))
    }
}

/// A computer lost during its engine's search ends no game: the game waits and says so, asks
/// again, and goes on once the computer answers.
#[test]
fn an_engine_out_of_reach_does_not_lose_the_game() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app("out-of-reach", &census, Opponent::HumanLike, board, &events);
    app.engines.makers.maia = Arc::new(|_, _, _, _| {
        Ok(Box::new(Failing {
            failures: 1,
            engine: femtochess_engines::provisional::Provisional::new(1),
            failed: false,
        }))
    });
    let kind = (
        Opponent::HumanLike,
        app.kind.1.clone(),
        app.kind.2,
        app.kind.3.clone(),
    );
    app.replace_opponent(kind, 1500);
    play_on_board(&events, &app, "e2e4");
    tick_until(&mut app, |app| app.session().engine_lost());
    assert_eq!(app.session().phase(), Phase::EngineThinking);
    let now = app.now();
    let ui_model::View::Game(view) = ui_model::view(&app.session, &app.ui, &app.opponent, now)
    else {
        panic!("the game's screen");
    };
    assert!(view.detail.contains(&app.opponent), "{}", view.detail);
    assert!(!view.hurry);

    app.ask_again = Some(Duration::ZERO);
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    assert!(!app.session().engine_lost());
    let _ = std::fs::remove_dir_all(card);
}

/// A hint during a game against Maia: Maia is put away before Gaia is built for it, and comes
/// back once the hint is given, Gaia gone first; never both at once. Maia then plays its move.
#[test]
fn a_hint_against_maia_puts_maia_away_for_gaia() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app("hint", &census, Opponent::HumanLike, board, &events);
    assert_eq!(census.events(), ["Maia built"]);
    let hint = app.session.hint();
    assert!(app.game_pgn().contains("[FemtoAids \"hint\"]"));
    assert!(!hint.is_empty());
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    tick_until(&mut app, |_| census.events().len() == 5);
    assert_eq!(
        census.events(),
        [
            "Maia built",
            "Maia dropped",
            "Gaia built",
            "Gaia dropped",
            "Maia built"
        ]
    );
    // Maia plays: no engine built or dropped for it.
    play_on_board(&events, &app, "e2e4");
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    assert_eq!(census.events().len(), 5);
    assert_eq!(census.most(), 1, "{:?}", census.events());
    let _ = std::fs::remove_dir_all(card);
}

/// Gaia watching a game against Maia (the analysis mode): Maia is put away once for it, Gaia
/// analyses every move without being built again, and Maia comes back when Gaia no longer
/// watches; before Gaia is built again for a hint, Maia goes again (also when Maia's move is
/// asked while it is away).
#[test]
fn gaia_watching_a_game_against_maia_takes_its_place_once() {
    use femtochess_core::commands::Mode;
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app("watching", &census, Opponent::HumanLike, board, &events);
    let effects = app.session.set_mode(Mode::Analysis, app.now());
    app.run(effects);
    for uci in ["e2e4", "e7e5", "g1f3"] {
        let plies = app.session().game().ply_count();
        play_on_board(&events, &app, uci);
        tick_until(&mut app, |app| {
            app.session().game().ply_count() == plies + 1
        });
    }
    tick_until(&mut app, |_| census.events().len() == 3);
    assert!(app.engine.is_none(), "Maia away");
    assert_eq!(
        census.events(),
        ["Maia built", "Maia dropped", "Gaia built"]
    );
    // Back to a game against Maia, its move to play: Gaia goes, Maia comes back and moves.
    let effects = app.session.set_mode(Mode::Normal, app.now());
    app.run(effects);
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    assert_eq!(
        census.events(),
        [
            "Maia built",
            "Maia dropped",
            "Gaia built",
            "Gaia dropped",
            "Maia built"
        ]
    );
    // Maia put away again by force, then asked for its move: Gaia (none now) is not built for it.
    app.put_away();
    let effects = vec![Effect::Search {
        id: 1000,
        position: app.session().game().current().clone(),
        history: app.session().game().positions().to_vec(),
        limits: femtochess_core::session::SearchLimits::default(),
    }];
    app.run(effects);
    tick_until(&mut app, |_| census.events().len() == 7);
    assert_eq!(census.events()[5..], ["Maia dropped", "Maia built"]);
    assert_eq!(census.most(), 1, "{:?}", census.events());
    let _ = std::fs::remove_dir_all(card);
}

/// The opponent changed: the old engine goes before the new one is built, the analysing Gaia too
/// before Maia; a Gaia opponent is its own analyst (a hint builds nothing); a vintage machine,
/// small, stays when Gaia is built to give a hint.
#[test]
fn a_new_opponent_is_built_once_the_old_one_is_gone() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app("opponents", &census, Opponent::Strong, board, &events);
    assert_eq!(census.events(), ["Gaia built"]);
    let hint = app.session.hint();
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    assert_eq!(census.events(), ["Gaia built"], "Gaia gives its own hints");
    let vintage = (Opponent::Vintage, "turochamp".to_string(), 1, "auto".into());
    app.replace_opponent(vintage, 1500);
    assert_eq!(census.events(), ["Gaia built", "Gaia dropped"]);
    // A hint against Turochamp: Gaia is built for it, Turochamp stays.
    let hint = app.session.hint();
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    assert!(app.engine.is_some(), "Turochamp stays");
    assert_eq!(app.opponent, femtochess_retro::turochamp::NAME);
    assert_eq!(census.events()[2..], ["Gaia built"]);
    // Maia now: the analysing Gaia goes first.
    let maia = (
        Opponent::HumanLike,
        "turochamp".to_string(),
        1,
        "auto".into(),
    );
    app.replace_opponent(maia, 1500);
    assert_eq!(census.events()[3..], ["Gaia dropped", "Maia built"]);
    assert_eq!(app.opponent, "Maia");
    // And Gaia again in Maia's place: Maia goes first.
    let strong = (Opponent::Strong, "turochamp".to_string(), 1, "auto".into());
    app.replace_opponent(strong, 1500);
    assert_eq!(census.events()[5..], ["Maia dropped", "Gaia built"]);
    assert_eq!(census.most(), 1, "{:?}", census.events());
    let _ = std::fs::remove_dir_all(card);
}

/// Where Maia and Gaia fit together (the PC, the CoreP4X with Maia in int8): a hint against Maia
/// builds Gaia beside it, Maia never dropped nor read again; Maia then plays at once, and a second
/// hint asks the same Gaia.
#[test]
fn a_hint_against_maia_keeps_maia_where_both_fit() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app_fitting(
        "hint-together",
        &census,
        Opponent::HumanLike,
        true,
        board,
        &events,
    );
    assert_eq!(census.events(), ["Maia built"]);
    let hint = app.session.hint();
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    tick_until(&mut app, |_| census.events().len() == 2);
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    assert!(app.engine.is_some(), "Maia stays beside Gaia");
    // Maia plays: nothing built or dropped for it.
    play_on_board(&events, &app, "e2e4");
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    let Phase::EngineMoveToPlay(reply) = app.session().phase() else {
        unreachable!("Maia's move");
    };
    let uci = reply.to_uci(CastlingMode::Standard).to_string();
    play_on_board(&events, &app, &uci);
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    // Another hint: the same Gaia.
    let hint = app.session.hint();
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    assert_eq!(census.most(), 2, "together");
    let _ = std::fs::remove_dir_all(card);
}

/// Where both fit, Gaia watching a game against Maia (the analysis mode) is built beside Maia,
/// which stays: back to the game, Maia plays without being read again.
#[test]
fn gaia_watching_a_game_against_maia_stays_beside_it_where_both_fit() {
    use femtochess_core::commands::Mode;
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app_fitting(
        "watching-together",
        &census,
        Opponent::HumanLike,
        true,
        board,
        &events,
    );
    let effects = app.session.set_mode(Mode::Analysis, app.now());
    app.run(effects);
    for uci in ["e2e4", "e7e5", "g1f3"] {
        let plies = app.session().game().ply_count();
        play_on_board(&events, &app, uci);
        tick_until(&mut app, |app| {
            app.session().game().ply_count() == plies + 1
        });
    }
    tick_until(&mut app, |_| census.events().len() == 2);
    assert!(app.engine.is_some(), "Maia stays");
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    let effects = app.session.set_mode(Mode::Normal, app.now());
    app.run(effects);
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    assert_eq!(census.most(), 2, "together");
    let _ = std::fs::remove_dir_all(card);
}

/// Where both fit, a new opponent: the old one goes first, and the analysing Gaia before Gaia
/// (one Gaia at a time) but not before Maia, beside which it stays.
#[test]
fn a_new_opponent_where_both_fit() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = counted_app_fitting(
        "opponents-together",
        &census,
        Opponent::Vintage,
        true,
        board,
        &events,
    );
    assert!(census.events().is_empty(), "Turochamp is small");
    // A hint against Turochamp: Gaia built beside it.
    let hint = app.session.hint();
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    assert_eq!(census.events(), ["Gaia built"]);
    // Maia now: the analysing Gaia stays beside it.
    let maia = (
        Opponent::HumanLike,
        "turochamp".to_string(),
        1,
        "auto".into(),
    );
    app.replace_opponent(maia, 1500);
    assert_eq!(census.events(), ["Gaia built", "Maia built"]);
    assert!(app.analyst.is_some(), "Gaia stays beside Maia");
    // Gaia in Maia's place: Maia goes, and the analysing Gaia before the new one.
    let strong = (Opponent::Strong, "turochamp".to_string(), 1, "auto".into());
    app.replace_opponent(strong, 1500);
    assert_eq!(
        census.events()[2..],
        ["Maia dropped", "Gaia dropped", "Gaia built"]
    );
    assert_eq!(census.most(), 2, "{:?}", census.events());
    let _ = std::fs::remove_dir_all(card);
}

/// The tutor's stand-in judge (Gaia in its place): before 1. g4 it sees three lines, e4, d4 and
/// Nf3, at first sight (depth 5) then deeper (12, 14); after 1. g4, Black's e5 at +3.0; anywhere
/// else, its first legal move at 0. Its moves the provisional engine's. It takes `pause` between
/// its first sight and its deeper lines, and over a move with a time (a hint's), unless stopped.
struct Seer {
    census: Census,
    engine: femtochess_engines::provisional::Provisional,
    pause: Duration,
}

impl Seer {
    /// Waits for its pause, or until `stop`; whether it was stopped.
    fn wait(&self, stop: &femtochess_engines::StopFlag) -> bool {
        let until = Instant::now() + self.pause;
        while Instant::now() < until {
            if stop.is_stopped() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        stop.is_stopped()
    }
}

/// What the Seer sees of `position`.
fn seen_by_seer(position: &Chess) -> Vec<femtochess_engines::Line> {
    use femtochess_core::shakmaty::uci::UciMove;
    let line = |cp: i32, moves: &[&str]| {
        let mut p = position.clone();
        let moves = moves
            .iter()
            .filter_map(|m| {
                let m = UciMove::from_ascii(m.as_bytes()).ok()?.to_move(&p).ok()?;
                p.play_unchecked(m);
                Some(m)
            })
            .collect();
        femtochess_engines::Line {
            score: Some(femtochess_engines::Score::Centipawns(cp)),
            moves,
        }
    };
    let start = Chess::default();
    let mut g4 = start.clone();
    g4.play_unchecked(
        femtochess_core::shakmaty::uci::UciMove::from_ascii(b"g2g4")
            .expect("uci")
            .to_move(&start)
            .expect("legal"),
    );
    if *position == start {
        vec![
            line(30, &["e2e4", "e7e5"]),
            line(25, &["d2d4", "d7d5"]),
            line(20, &["g1f3", "g8f6"]),
        ]
    } else if *position == g4 {
        vec![line(300, &["e7e5", "f2f3"])]
    } else {
        let first = position.legal_moves()[0];
        vec![femtochess_engines::Line {
            score: Some(femtochess_engines::Score::Centipawns(0)),
            moves: vec![first],
        }]
    }
}

impl Engine for Seer {
    fn name(&self) -> &'static str {
        "Gaia"
    }

    fn go(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &femtochess_engines::Limits,
    ) -> Option<femtochess_engines::SearchResult> {
        if limits.movetime.is_some() && self.wait(&limits.stop) {
            return None;
        }
        self.engine.go(position, history, limits)
    }

    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &femtochess_engines::Limits,
        lines: usize,
        report: &mut (dyn FnMut(femtochess_engines::Analysis) + Send),
    ) -> Option<femtochess_engines::SearchResult> {
        for depth in [5, 12, 14] {
            if depth > 5 && self.wait(&limits.stop) {
                return None;
            }
            let mut seen = seen_by_seer(position);
            seen.truncate(lines.max(1));
            report(femtochess_engines::Analysis { depth, lines: seen });
        }
        self.engine.go(position, history, limits)
    }

    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &femtochess_engines::Limits,
        report: &mut (dyn FnMut(femtochess_engines::Analysis) + Send),
    ) -> Option<femtochess_engines::SearchResult> {
        self.analyze(position, history, limits, 1, report)
    }
}

impl Drop for Seer {
    fn drop(&mut self) {
        self.census.dropped("Gaia");
    }
}

/// A stand-in Maia with a policy: every legal move as likely.
struct Policied(Box<dyn Engine>);

impl Engine for Policied {
    fn name(&self) -> &str {
        self.0.name()
    }

    fn go(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &femtochess_engines::Limits,
    ) -> Option<femtochess_engines::SearchResult> {
        self.0.go(position, history, limits)
    }

    fn policy(
        &mut self,
        position: &Chess,
        _history: &[Chess],
        _rating: u32,
        _opponent: u32,
        _stop: &femtochess_engines::StopFlag,
    ) -> Option<Vec<(femtochess_core::shakmaty::Move, f32)>> {
        let moves = position.legal_moves();
        let each = 1.0 / moves.len() as f32;
        Some(moves.iter().map(|&m| (m, each)).collect())
    }
}

/// The tutor's makers: Maia with a policy, the Seer for Gaia (taking `pause`), counted.
fn tutor_makers(census: &Census, pause: Duration) -> engines::Makers {
    let (maia, gaia) = (census.clone(), census.clone());
    engines::Makers {
        maia: Arc::new(move |_, _, _, _| {
            Ok(Box::new(Policied(Counted::boxed("Maia", &maia))) as Box<dyn Engine>)
        }),
        gaia: Arc::new(move |_| {
            gaia.built("Gaia");
            Ok(Box::new(Seer {
                census: gaia.clone(),
                engine: femtochess_engines::provisional::Provisional::new(1),
                pause,
            }) as Box<dyn Engine>)
        }),
        is_network: Arc::new(std::path::Path::exists),
    }
}

/// An application for the tutor's tests: Maia's weights and Gaia's network on its card, the
/// stand-ins in their place, `opponent` playing, the tutor at the mistakes' level, Maia and Gaia
/// fitting together or not; the board at its start, the player White and to move.
fn tutor_app(
    name: &str,
    census: &Census,
    opponent: Opponent,
    together: bool,
    board: Receiver<BoardEvent>,
    events: &Sender<BoardEvent>,
) -> (App, PathBuf) {
    tutor_app_pausing(
        name,
        census,
        opponent,
        together,
        board,
        events,
        Duration::ZERO,
    )
}

/// [`tutor_app`], its Gaia taking `pause` over its deeper lines and its hints.
fn tutor_app_pausing(
    name: &str,
    census: &Census,
    opponent: Opponent,
    together: bool,
    board: Receiver<BoardEvent>,
    events: &Sender<BoardEvent>,
    pause: Duration,
) -> (App, PathBuf) {
    let card = empty_card(name);
    let mut caps = capabilities(true);
    caps.maia_and_gaia = together;
    let mut app = app_with(&card, SharedStore::default(), Some(board), caps.clone());
    for file in [
        "engines/maia3/maia3-5m.safetensors",
        femtochess_gaia::NETWORK,
    ] {
        let path = card.join(file);
        std::fs::create_dir_all(path.parent().expect("its folder")).expect("a folder");
        std::fs::write(&path, b"a stand-in").expect("written");
    }
    app.engines.makers = tutor_makers(census, pause);
    let kind = (opponent, app.kind.1.clone(), app.kind.2, app.kind.3.clone());
    app.replace_opponent(kind, 1500);
    // The screens as they would be with these on the card at the start.
    let prefs = Preferences {
        opponent,
        tutor: preferences::TutorLevel::Mistakes,
        ..Preferences::default()
    };
    app.ui = Ui::new(prefs, vec![Opponent::HumanLike, Opponent::Strong], 1);
    app.ui.set_capabilities(caps);
    app.ui.set_maia(true);
    let start = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    events.send(BoardEvent::Pieces(start)).expect("sent");
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    (app, card)
}

/// The view on the screen.
fn shown(app: &App) -> ui_model::View {
    ui_model::view(app.session(), app.ui(), &app.opponent, app.now())
}

/// The whole tutor, as on the PC and the CoreP4X (Maia and Gaia together): Gaia beside Maia
/// judges the player's position while they think, Maia gives its policy; 1. g4, outside Gaia's
/// lines, waits for the score after it, which Gaia's search gives once Maia has answered: a
/// blunder, the tutor's screen; Take back sets the game back to the start, Maia and Gaia both
/// kept.
#[test]
fn the_tutor_against_maia_with_gaia_beside() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = tutor_app(
        "tutor-pc",
        &census,
        Opponent::HumanLike,
        true,
        board,
        &events,
    );
    let sources = app.ui().tutor_sources(app.session());
    assert_eq!(
        (sources.judge, sources.share),
        (
            ui_model::tutor::Judge::Beside,
            ui_model::tutor::ShareFrom::Opponent
        )
    );
    // The judge built beside Maia, and its lines seen, before the move.
    tick_until(&mut app, |app| {
        app.ui().tutor_work(app.session()).judge.is_none()
            && app.ui().tutor_work(app.session()).share.is_none()
    });
    play_on_board(&events, &app, "g2g4");
    // While Maia searches, the judge waits: none of its jobs runs.
    tick_until(&mut app, |app| {
        app.session().phase() == Phase::EngineThinking
    });
    app.tick();
    assert!(
        app.tutor_idle(),
        "the judge works while the opponent searches"
    );
    tick_until(&mut app, |app| app.ui().tutor_verdict(0).is_some());
    let verdict = app.ui().tutor_verdict(0).expect("a verdict");
    assert_eq!(verdict.mark, Some(ui_model::tutor::Mark::Blunder));
    assert_eq!(
        app.ui().tutor_share(0).map(|s| (s.share * 20.0).round()),
        Some(1.0),
        "1 move in 20"
    );
    let ui_model::View::Tutor(screen) = shown(&app) else {
        panic!("the tutor's screen: {:?}", shown(&app))
    };
    assert_eq!(
        (screen.mark.as_str(), screen.eval.as_str()),
        ("??", "+0.3 → \u{2212}3.0")
    );
    assert_eq!(screen.players, "5% of players at 1500 play it");
    // What the voice says of it: the chime, "very bad move", the threat, the better move.
    let verdict = app.ui().tutor_verdict(0).cloned().expect("a verdict");
    let mut after = Chess::default();
    after.play_unchecked(app.session().game().moves()[0]);
    let said = ui_model::tutor::Said {
        mark: ui_model::tutor::Mark::Blunder,
        threat: verdict.reply.first().map(|&t| (after.clone(), t)),
        better: verdict.best.first().map(|&b| (Chess::default(), b)),
    };
    assert_eq!(
        super::tutor::sentences(&said),
        [
            vec!["pico.picotutor_notify"],
            vec!["pico.verybadmove"],
            vec!["pico.picotutor_threatmove", "sq.e5.end"],
            vec!["pico.picotutor_hintmove", "sq.e4.end"],
        ]
    );
    // Take back: the game at its start again, once the board is.
    app.command(Command::Undo);
    let start = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    events.send(BoardEvent::Pieces(start)).expect("sent");
    tick_until(&mut app, |app| {
        app.session().game().ply_count() == 0 && app.session().phase() == Phase::HumanToMove
    });
    assert!(!matches!(shown(&app), ui_model::View::Tutor(_)));
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    assert_eq!(census.most(), 2, "together");
    let _ = std::fs::remove_dir_all(card);
}

/// A hint while the tutor's judge analyses on the same Gaia (Maia and Gaia together): the judge
/// waits for the hint, which comes (its analysis would have taken the hint's place), then goes
/// on to its end.
#[test]
fn a_hint_while_the_tutors_judge_works() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = tutor_app_pausing(
        "tutor-hint",
        &census,
        Opponent::HumanLike,
        true,
        board,
        &events,
        Duration::from_millis(300),
    );
    // The judge at work, its deeper lines to come.
    tick_until(&mut app, |app| {
        app.analyst
            .as_ref()
            .is_some_and(|gaia| gaia.current_id().is_some())
    });
    assert!(app.ui().tutor_work(app.session()).judge.is_some());
    let hint = app.session.hint();
    assert!(!hint.is_empty());
    app.run(hint);
    tick_until(&mut app, |app| app.ui().hint_move(app.session()).is_some());
    tick_until(&mut app, |app| {
        app.ui().tutor_work(app.session()).judge.is_none()
    });
    assert_eq!(census.events(), ["Maia built", "Gaia built"]);
    let _ = std::fs::remove_dir_all(card);
}

/// Where Maia and Gaia do not fit together (other boards; the CoreP4X while Maia was in f32),
/// against Maia without a computer of the network: Maia's policy only, no Gaia ever built for the
/// tutor, and the game's news says once that there is no verdict.
#[test]
fn the_tutor_against_maia_where_gaia_does_not_fit() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = tutor_app(
        "tutor-board",
        &census,
        Opponent::HumanLike,
        false,
        board,
        &events,
    );
    let sources = app.ui().tutor_sources(app.session());
    assert_eq!(
        sources.judge,
        ui_model::tutor::Judge::Missing(ui_model::tutor::Missing::Room)
    );
    tick_until(&mut app, |app| {
        app.ui().tutor_work(app.session()).share.is_none()
    });
    play_on_board(&events, &app, "g2g4");
    tick_until(&mut app, |app| {
        matches!(app.session().phase(), Phase::EngineMoveToPlay(_))
    });
    for _ in 0..10 {
        app.tick();
    }
    assert!(app.ui().tutor_verdict(0).is_none());
    assert!(app.ui().tutor_share(0).is_some(), "Maia's policy");
    assert_eq!(census.events(), ["Maia built"], "no Gaia beside Maia");
    let ui_model::View::EngineMove(_) = shown(&app) else {
        panic!("the engine's move: {:?}", shown(&app))
    };
    let _ = std::fs::remove_dir_all(card);
}

/// Against Gaia where Maia and Gaia fit together (the PC, the CoreP4X): a Maia of the tutor's own
/// beside Gaia gives the players' share, Gaia judging as the opponent.
#[test]
fn the_tutor_against_gaia_with_its_maia_beside() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = tutor_app(
        "tutor-gaia-maia",
        &census,
        Opponent::Strong,
        true,
        board,
        &events,
    );
    let sources = app.ui().tutor_sources(app.session());
    assert_eq!(
        (sources.judge, sources.share),
        (
            ui_model::tutor::Judge::Opponent,
            ui_model::tutor::ShareFrom::Beside
        )
    );
    tick_until(&mut app, |app| {
        let work = app.ui().tutor_work(app.session());
        work.judge.is_none() && work.share.is_none()
    });
    play_on_board(&events, &app, "g2g4");
    tick_until(&mut app, |app| app.ui().tutor_verdict(0).is_some());
    assert_eq!(
        app.ui().tutor_verdict(0).and_then(|v| v.mark),
        Some(ui_model::tutor::Mark::Blunder)
    );
    let share = app.ui().tutor_share(0).cloned().expect("a share");
    assert!(share.maia, "from the tutor's Maia");
    assert_eq!((share.share * 20.0).round(), 1.0, "1 move in 20");
    assert_eq!(census.events(), ["Gaia built", "Maia built"]);
    assert_eq!(census.most(), 2, "together");
    let _ = std::fs::remove_dir_all(card);
}

/// Against Gaia (any board): Gaia judges as the opponent, analysing the player's position on
/// their time; its own search after 1. g4 tells the score after it: the blunder's screen, Keep
/// it, and the game goes on; its saved game has the mark, the comment and the better line.
#[test]
fn the_tutor_against_gaia() {
    let census = Census::default();
    let (events, board) = mpsc::channel();
    let (mut app, card) = tutor_app(
        "tutor-gaia",
        &census,
        Opponent::Strong,
        false,
        board,
        &events,
    );
    let sources = app.ui().tutor_sources(app.session());
    assert_eq!(
        (sources.judge, sources.share),
        (
            ui_model::tutor::Judge::Opponent,
            ui_model::tutor::ShareFrom::Tree
        )
    );
    tick_until(&mut app, |app| {
        app.ui().tutor_work(app.session()).judge.is_none()
    });
    play_on_board(&events, &app, "g2g4");
    tick_until(&mut app, |app| app.ui().tutor_verdict(0).is_some());
    assert_eq!(
        app.ui().tutor_verdict(0).and_then(|v| v.mark),
        Some(ui_model::tutor::Mark::Blunder)
    );
    assert!(matches!(shown(&app), ui_model::View::Tutor(_)));
    app.command(Command::KeepMove);
    assert!(!matches!(shown(&app), ui_model::View::Tutor(_)));
    assert_eq!(app.session().game().ply_count(), 1, "kept");
    assert_eq!(census.events(), ["Gaia built"], "Gaia alone");
    app.close();
    let file = std::fs::read_dir(card.join("games"))
        .expect("games")
        .next()
        .expect("a game")
        .expect("its entry")
        .path();
    let pgn = std::fs::read_to_string(file).expect("the game");
    assert!(
        pgn.contains("1. g4 $4 { +0.3 → \u{2212}3.0. Better: e4 (+0.3). } ( 1. e4 e5 )"),
        "{pgn}"
    );
    let _ = std::fs::remove_dir_all(card);
}

/// The firmware's side of the updates: its version, and what it was asked (installs, confirms);
/// why its last install failed, said once.
#[derive(Clone, Debug)]
struct FakeUpdate {
    version: String,
    asked: Arc<Mutex<Vec<String>>>,
    failed: Option<String>,
}

impl Update for FakeUpdate {
    fn version(&self) -> String {
        self.version.clone()
    }

    fn install(&mut self, image: &str) -> std::io::Result<()> {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(format!("install {image}"));
        }
        Ok(())
    }

    fn confirm(&mut self) -> std::io::Result<()> {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push("confirm".into());
        }
        Ok(())
    }

    fn failed_install(&mut self) -> Option<String> {
        self.failed.take()
    }
}

/// The releases' server: each URL's body, and the URLs asked.
#[derive(Clone, Debug, Default)]
struct Releases {
    bodies: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Http for Releases {
    fn send(&self, request: &HttpRequest<'_>) -> std::io::Result<HttpResponse> {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(request.url.to_string());
        }
        let body = self
            .bodies
            .lock()
            .ok()
            .and_then(|bodies| bodies.get(request.url).cloned());
        Ok(HttpResponse {
            status: if body.is_some() { 200 } else { 404 },
            headers: Vec::new(),
            body: Box::new(std::io::Cursor::new(body.unwrap_or_default())),
        })
    }
}

const RELEASES: &str = "https://releases.test/main";
/// Release 0.2.0's firmware image, and its one file for the card.
const IMAGE: &[u8] = b"FemtoChess 0.2.0";
const NOTES: &[u8] = b"Notes of release 0.2.0";

impl Releases {
    /// Release 0.2.0 published, signed with the test key: a firmware, and a file for the card.
    fn publish() -> Releases {
        use ed25519_dalek::Signer as _;
        use sha2::Digest as _;
        let sha = |bytes: &[u8]| femtochess_sdpack::hex(&sha2::Sha256::digest(bytes));
        let version = |v: &str| femtochess_sdpack::Version::parse(v).expect("a version");
        let manifest = femtochess_sdpack::Manifest {
            schema: 2,
            release: Some(version("0.2.0")),
            comment: None,
            firmware: Some(femtochess_sdpack::Firmware {
                board: femtochess_update::BOARD.into(),
                version: version("0.2.0"),
                url: "https://files.test/femtochess.bin".into(),
                size: IMAGE.len() as u64,
                sha256: sha(IMAGE),
            }),
            items: vec![femtochess_sdpack::Item {
                id: "notes".into(),
                title: "Release notes".into(),
                detail: String::new(),
                default: true,
                files: vec![femtochess_sdpack::File {
                    path: "books/notes.txt".into(),
                    url: Some("https://files.test/notes.txt".into()),
                    join: None,
                    parts: Vec::new(),
                    size: NOTES.len() as u64,
                    sha256: sha(NOTES),
                }],
            }],
        };
        let json = manifest.to_json();
        let seed = femtochess_sdpack::parse_key(include_bytes!("../../sdpack/keys/test.key"))
            .expect("the test key");
        let signature = ed25519_dalek::SigningKey::from_bytes(&seed).sign(&json);
        let releases = Releases::default();
        if let Ok(mut bodies) = releases.bodies.lock() {
            bodies.insert(format!("{RELEASES}/latest.json"), json);
            bodies.insert(
                format!("{RELEASES}/latest.json.sig"),
                signature.to_bytes().to_vec(),
            );
            bodies.insert("https://files.test/femtochess.bin".into(), IMAGE.to_vec());
            bodies.insert("https://files.test/notes.txt".into(), NOTES.to_vec());
        }
        releases
    }

    fn asked(&self) -> usize {
        self.asked.lock().map_or(0, |asked| asked.len())
    }
}

/// The application on `card` with Wi-Fi, its releases from `releases` (trusting the test key),
/// its firmware 0.1.0 (`asked` gets what the firmware's side is asked), `store` as its NVS.
fn app_updating(
    card: &Path,
    store: &SharedStore,
    releases: &Releases,
    asked: &Arc<Mutex<Vec<String>>>,
) -> App {
    let mut capabilities = capabilities(false);
    capabilities.wifi = true;
    let parts = Parts {
        capabilities,
        card: card.to_path_buf(),
        store: Box::new(store.clone()),
        clock: Box::new(TestClock::at(Some(DEC_15_2330))),
        secrets: Box::new(|| Box::new(MemorySecrets::default()) as Box<dyn Secrets>),
        threads: Arc::new(StdThreads),
        board: None,
        board_requests: None,
        speaker: None,
        phone: None,
        network: Some(Network {
            http: Arc::new(releases.clone()),
            ..silent_network()
        }),
        free_space: Some(Arc::new(|| Ok(1 << 30))),
        update: Some(Box::new(FakeUpdate {
            version: "0.1.0".into(),
            asked: asked.clone(),
            failed: None,
        })),
    };
    let config = Config {
        seed: 1,
        updates: Updates {
            source: femtochess_update::Source {
                base: RELEASES.into(),
                trusted: femtochess_sdpack::Trusted::ReleaseAndTest,
                board: femtochess_update::BOARD.into(),
            },
            automatic: true,
        },
        ..Config::default()
    };
    App::new(config, parts).expect("the application")
}

/// The Wi-Fi up, as its service would say once on a network.
fn wifi_up(app: &mut App) {
    // Its first news (no network remembered) first.
    tick_until(app, |app| *app.ui().wifi() != WifiState::Starting);
    app.ui.on_wifi(WifiState::Connected {
        ssid: "Home".into(),
        ip: std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 20)),
    });
}

/// With Wi-Fi up, the application looks for a release by itself, once that day; the player
/// downloads it from Settings › Updates, then says to install it: the firmware is installed and
/// the board restarts.
#[test]
fn a_release_found_downloaded_and_installed_as_the_player_says() {
    let card = empty_card("update");
    let store = SharedStore::default();
    let releases = Releases::publish();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut app = app_updating(&card, &store, &releases, &asked);
    assert_eq!(app.version(), "0.1.0");
    app.tick();
    assert_eq!(releases.asked(), 0, "not without Wi-Fi");
    wifi_up(&mut app);
    tick_until(&mut app, |app| {
        matches!(app.ui().update_state(), UpdateState::Available(_))
    });
    assert_eq!(
        app.ui().notice(app.now()),
        Some("FemtoChess 0.2.0 is available: Settings › Updates")
    );
    assert_eq!(
        store.get(CHECKED_KEY).as_deref(),
        Some(DEC_15_2330.to_string().as_bytes()),
        "the check's time kept"
    );
    // Not again that day.
    let asked_before = releases.asked();
    for _ in 0..5 {
        app.tick();
    }
    assert_eq!(releases.asked(), asked_before);
    // Downloaded from the settings.
    app.command(Command::OpenSettings);
    app.command(Command::OpenUpdates);
    let ui_model::View::Updates(page) = shown(&app) else {
        panic!("the updates' page")
    };
    assert_eq!(page.headline, "FemtoChess 0.2.0 is available");
    // The card has no record: the release's notes are offered; taken.
    let rows: Vec<(&str, Option<bool>)> = page
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.ticked))
        .collect();
    assert_eq!(
        rows,
        [("Firmware 0.2.0", None), ("Release notes", Some(false))]
    );
    app.command(Command::ToggleOffer(0));
    app.command(Command::DownloadUpdate);
    tick_until(&mut app, |app| {
        *app.ui().update_state() == UpdateState::Ready { firmware: true }
    });
    let read = |path: &str| std::fs::read(card.join(path)).ok();
    assert_eq!(read("update/femtochess.bin").as_deref(), Some(IMAGE));
    assert_eq!(read("books/notes.txt").as_deref(), Some(NOTES));
    assert!(read("femtochess/pack.json").is_some(), "the card's record");
    // Installed as the player says, its screen drawn first; then the board restarts.
    app.command(Command::RestartToUpdate);
    assert_eq!(*app.ui().update_state(), UpdateState::Installing);
    app.tick();
    assert!(asked.lock().is_ok_and(|a| a.is_empty()));
    app.tick();
    assert_eq!(
        asked.lock().map(|a| a.clone()).unwrap_or_default(),
        ["install update/femtochess.bin"]
    );
    assert_eq!(app.power(), Some(Power::Restart));
    let _ = std::fs::remove_dir_all(card);
}

/// A check made the day before at this start: none by itself until a day has passed.
#[test]
fn no_check_by_itself_twice_a_day() {
    let card = empty_card("update-day");
    let mut store = SharedStore::default();
    let _ = store.set(CHECKED_KEY, (DEC_15_2330 - 3600).to_string().as_bytes());
    let releases = Releases::publish();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut app = app_updating(&card, &store, &releases, &asked);
    wifi_up(&mut app);
    for _ in 0..5 {
        app.tick();
    }
    assert_eq!(releases.asked(), 0);
    assert_eq!(*app.ui().update_state(), UpdateState::Idle);
    // A day later: checked.
    let _ = store.set(CHECKED_KEY, (DEC_15_2330 - 86_400).to_string().as_bytes());
    let mut app = app_updating(&card, &store, &releases, &asked);
    wifi_up(&mut app);
    tick_until(&mut app, |app| {
        matches!(app.ui().update_state(), UpdateState::Available(_))
    });
    let _ = std::fs::remove_dir_all(card);
}

/// A new firmware's first start: said once, and confirmed after a while; the next start says
/// nothing, and is confirmed after a while too (a board's rescue counts it as one that did not
/// fail), the version kept as it was.
#[test]
fn a_new_firmware_is_said_once_and_confirmed_after_a_while() {
    let card = empty_card("update-confirm");
    let mut store = SharedStore::default();
    let _ = store.set(RAN_KEY, b"0.0.9");
    let releases = Releases::default();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut app = app_updating(&card, &store, &releases, &asked);
    assert_eq!(
        app.ui().notice(app.now()),
        Some("Updated to FemtoChess 0.1.0")
    );
    app.tick();
    assert!(asked.lock().is_ok_and(|a| a.is_empty()), "not yet");
    app.confirm_after = Duration::ZERO;
    app.tick();
    app.tick();
    assert_eq!(
        asked.lock().map(|a| a.clone()).unwrap_or_default(),
        ["confirm"]
    );
    assert_eq!(store.get(RAN_KEY).as_deref(), Some(&b"0.1.0"[..]));
    let mut again = app_updating(&card, &store, &releases, &asked);
    again.confirm_after = Duration::ZERO;
    assert_eq!(again.ui().notice(again.now()), None);
    again.tick();
    again.tick();
    assert_eq!(
        asked.lock().map(|a| a.clone()).unwrap_or_default(),
        ["confirm", "confirm"]
    );
    assert_eq!(store.get(RAN_KEY).as_deref(), Some(&b"0.1.0"[..]));
    let _ = std::fs::remove_dir_all(card);
}

/// An install the board did not make (or a firmware it went back from): Home and the updates'
/// page say so, once.
#[test]
fn a_failed_install_is_said_once() {
    let card = empty_card("update-failed-install");
    let store = SharedStore::default();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut capabilities = capabilities(false);
    capabilities.wifi = true;
    let app = App::new(
        Config {
            seed: 1,
            ..Config::default()
        },
        Parts {
            capabilities,
            card: card.clone(),
            store: Box::new(store.clone()),
            clock: Box::new(TestClock::at(Some(DEC_15_2330))),
            secrets: Box::new(|| Box::new(MemorySecrets::default()) as Box<dyn Secrets>),
            threads: Arc::new(StdThreads),
            board: None,
            board_requests: None,
            speaker: None,
            phone: None,
            network: None,
            free_space: None,
            update: Some(Box::new(FakeUpdate {
                version: "0.1.0".into(),
                asked: asked.clone(),
                failed: Some("the image's SHA-256 is not the manifest's".into()),
            })),
        },
    )
    .expect("an application");
    assert_eq!(
        app.ui().notice(app.now()),
        Some("The new firmware could not be installed.")
    );
    assert!(matches!(
        app.ui().update_state(),
        UpdateState::Failed(femtochess_update::Failure::Install)
    ));
    let _ = std::fs::remove_dir_all(card);
}

#[test]
#[ignore = "needs the ROMs"]
fn final_chesscard_menu_levels_play_from_their_roms() {
    check_menu_levels(&["fcc20", "fcc36", "fcc10", "fcc15"]);
}

#[test]
fn shared_profiles_survive_restart_and_only_start_replaces_play() {
    use femtochess_core::preferences::{ColorChoice, TutorLevel};
    use serde_json::json;
    let root = empty_card("playing-profiles");
    let store = SharedStore::default();
    let mut device = app(&root, store.clone(), None);
    let status = device
        .browser_action(&json!({"op":"state"}), false)
        .expect("state");
    let mut save = json!({
        "op":"saveProfile","value":"Rapide [B90] {x}","revision":0,"engine":"HumanLike",
        "elo":1650,"color":"Black","clock":"5+3","tutor":"mistakes",
        "id":status["id"],"ply":status["ply"],"position":status["fen"]
    });
    let before = device.ui.preferences().clone();
    assert!(device.browser_action(&save, true).is_none());
    assert_eq!(device.browser_action(&save, false), Some(json!(true)));
    save["value"] = json!("Stale");
    assert!(device.browser_action(&save, false).is_none());
    save["revision"] = json!(1);
    save["voicePack"] = json!("missing-voice");
    assert!(device.browser_action(&save, false).is_none());
    save["voicePack"] = json!("");
    save["clock"] = json!("999999999999999999+0");
    assert!(device.browser_action(&save, false).is_none());
    device.command(Command::OpenNewGame);
    device.command(Command::Color(ColorChoice::White));
    device.command(Command::SetElo(1250));
    device.command(Command::OpenSettings);
    device.command(Command::OpenProfiles);
    device.command(Command::SaveProfile);
    assert_eq!(device.ui.profiles().len(), 2);
    assert_eq!(device.ui.preferences(), &before);
    drop(device);
    let mut device = app(&root, store, None);
    assert_eq!(device.ui.profiles().len(), 2);
    let id = device.session.game_id();
    for (i, elo) in [(0, 1650), (1, 1250), (0, 1650)] {
        device.command(Command::OpenSettings);
        device.command(Command::OpenProfiles);
        device.command(Command::PickProfile(i));
        assert_eq!(device.ui.current_profile().elo, elo);
        assert_eq!(device.session.game_id(), id);
        assert_eq!(device.ui.preferences(), &before);
    }
    device.command(Command::Start);
    let p = device.ui.preferences();
    assert_eq!(p.color, ColorChoice::Black);
    assert_eq!(p.tutor, TutorLevel::Mistakes);
    assert_eq!(p.cadence.text(), "5+3");
    assert_eq!(p.elo, 1650);
    let id = device.session.game_id();
    device.command(Command::OpenSettings);
    device.command(Command::OpenProfiles);
    device.command(Command::PickProfile(1));
    device.command(Command::CloseNewGame);
    assert_eq!(device.session.game_id(), id);
    assert_eq!(device.ui.preferences().elo, 1650);
    drop(device);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn damaged_profile_file_is_kept() {
    let root = empty_card("broken-profiles");
    std::fs::create_dir_all(root.join("config")).expect("dir");
    let path = root.join("config/profiles.json");
    std::fs::write(&path, "bad profile").expect("write");
    let mut device = app(&root, SharedStore::default(), None);
    device.command(Command::OpenSettings);
    device.command(Command::OpenProfiles);
    device.command(Command::SaveProfile);
    assert!(device.ui.profiles().is_empty());
    assert_eq!(std::fs::read_to_string(path).expect("read"), "bad profile");
    std::fs::remove_dir_all(root).expect("cleanup");
}

fn web_updater(card: &Path, releases: &Releases, asked: &Arc<Mutex<Vec<String>>>) -> App {
    let mut device = app_updating(card, &SharedStore::default(), releases, asked);
    device.update_config.automatic = false;
    wifi_up(&mut device);
    device
}

fn web_update_request(device: &mut App, op: &str) -> serde_json::Value {
    use serde_json::json;
    let state = device
        .browser_action(&json!({"op":"state"}), false)
        .expect("live");
    json!({"op":op,"lang":"fr","revision":device.ui.update_revision(),
        "id":state["id"],"ply":state["ply"],"position":state["fen"]})
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one scenario, told from start to end"
)]
fn web_updates_share_the_selection_and_stop_before_restart() {
    use serde_json::json;
    let card = empty_card("web-update");
    let releases = Releases::publish();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut device = web_updater(&card, &releases, &asked);
    let status = json!({"op":"updateStatus","lang":"fr"});
    assert!(device.browser_action(&status, true).is_none());
    let initial = device.browser_action(&status, false).expect("status");
    assert_eq!(initial["version"], "0.1.0");
    assert_eq!(initial["check"], "Vérifier");
    assert_eq!(device.ui.language(), ui_model::Language::En);
    let check = web_update_request(&mut device, "check");
    assert!(device.browser_action(&check, true).is_none());
    assert!(device.browser_action(&check, false).is_some());
    assert!(device.browser_action(&check, false).is_none());
    tick_until(&mut device, |app| {
        matches!(app.ui().update_state(), UpdateState::Available(_))
    });

    // A failed recheck must not allow a download against the previous plan.
    let key = format!("{RELEASES}/latest.json.sig");
    let signature = releases
        .bodies
        .lock()
        .expect("server")
        .insert(key.clone(), vec![0; 64])
        .expect("signature");
    let check = web_update_request(&mut device, "check");
    assert!(device.browser_action(&check, false).is_some());
    tick_until(&mut device, |app| {
        matches!(
            app.ui().update_state(),
            UpdateState::Failed(UpdateFailure::Signature)
        )
    });
    let failed = device.browser_action(&status, false).expect("status");
    assert_eq!(failed["problem"], true);
    assert!(failed["download"].is_null());
    let download = web_update_request(&mut device, "downloadUpdate");
    assert!(device.browser_action(&download, false).is_none());
    releases
        .bodies
        .lock()
        .expect("server")
        .insert(key, signature);
    let retry = web_update_request(&mut device, "check");
    assert!(device.browser_action(&retry, false).is_some());
    tick_until(&mut device, |app| {
        matches!(app.ui().update_state(), UpdateState::Available(_))
    });
    let plan = device.browser_action(&status, false).expect("plan");
    assert_eq!(plan["rows"][1]["selected"], false);
    let stale = web_update_request(&mut device, "downloadUpdate");
    device.command(Command::ToggleOffer(0));
    assert!(device.browser_action(&stale, false).is_none());
    device.command(Command::ToggleOffer(0));
    let mut choice = web_update_request(&mut device, "updateChoice");
    choice["value"] = json!(0);
    choice["selected"] = json!(true);
    assert!(device.browser_action(&choice, false).is_some());
    assert!(device.browser_action(&choice, false).is_none());
    assert_eq!(
        device.browser_action(&status, false).expect("chosen")["rows"][1]["selected"],
        true
    );
    // Lose the connection halfway through the image. Keep the choice, discard partial files.
    let url = "https://files.test/femtochess.bin";
    releases
        .bodies
        .lock()
        .expect("server")
        .insert(url.into(), IMAGE[..8].to_vec());
    let interrupted = web_update_request(&mut device, "downloadUpdate");
    assert!(device.browser_action(&interrupted, false).is_some());
    tick_until(&mut device, |app| {
        matches!(
            app.ui().update_state(),
            UpdateState::Failed(UpdateFailure::Cut)
        )
    });
    let failed = device.browser_action(&status, false).expect("interrupted");
    assert_eq!(failed["problem"], true);
    assert_eq!(failed["rows"][1]["selected"], true);
    assert!(failed["download"].is_string());
    assert!(!card.join("update/femtochess.bin").exists());
    assert!(!card.join("books/notes.txt").exists());
    releases
        .bodies
        .lock()
        .expect("server")
        .insert(url.into(), IMAGE.to_vec());
    let download = web_update_request(&mut device, "downloadUpdate");
    assert!(device.browser_action(&download, false).is_some());
    assert!(device.browser_action(&download, false).is_none());
    tick_until(&mut device, |app| {
        matches!(
            app.ui().update_state(),
            UpdateState::Ready { firmware: true }
        )
    });
    assert_eq!(
        std::fs::read(card.join("update/femtochess.bin")).expect("image"),
        IMAGE
    );
    assert_eq!(
        std::fs::read(card.join("books/notes.txt")).expect("content"),
        NOTES
    );
    let ready = device.browser_action(&status, false).expect("ready");
    assert_eq!(ready["ready"], true);
    assert!(ready["download"].is_null());
    for op in [
        "restartToUpdate",
        "restart",
        "install",
        "downloadUpdate",
        "check",
    ] {
        let request = web_update_request(&mut device, op);
        assert!(device.browser_action(&request, false).is_none());
    }
    let open = web_update_request(&mut device, "updates");
    assert!(device.browser_action(&open, false).is_some());
    assert!(matches!(shown(&device), ui_model::View::Updates(_)));
    device.tick();
    device.tick();
    assert!(asked.lock().expect("firmware").is_empty());
    assert_eq!(device.power(), None);
    std::fs::remove_dir_all(card).expect("cleanup");
}

#[test]
fn web_update_progress_is_cancellable_and_a_game_blocks_changes() {
    use serde_json::json;
    let card = empty_card("web-update-game");
    let mut device = web_updater(&card, &Releases::default(), &Arc::default());
    let status = json!({"op":"updateStatus"});
    let progress = |done| UpdateState::Downloading {
        done,
        total: 100,
        file: "private/books/demo.bin".into(),
    };
    device.ui.on_update(progress(25), Duration::ZERO);
    let data = device.browser_action(&status, false).expect("progress");
    assert_eq!(data["progress"], 0.25);
    assert!(!data.to_string().contains("private/"));
    let cancel = web_update_request(&mut device, "cancelUpdate");
    device.ui.on_update(progress(50), Duration::ZERO);
    assert!(device.browser_action(&cancel, false).is_some());
    device
        .ui
        .on_update(UpdateState::Failed(UpdateFailure::Cut), Duration::ZERO);
    assert!(device.browser_action(&cancel, false).is_none());
    let start = device.session.play_on(
        &femtochess_core::game::Game::new(),
        Color::Black,
        Orientation::WhiteBottom,
        femtochess_core::commands::Mode::Normal,
        Duration::ZERO,
    );
    assert!(!start.is_empty());
    assert!(device.ui.game_in_progress(&device.session));
    let active = device.browser_action(&status, false).expect("game");
    assert!(active["check"].is_null());
    assert_eq!(active["open"], false);
    for op in ["updates", "check", "downloadUpdate", "updateChoice"] {
        let request = web_update_request(&mut device, op);
        assert!(device.browser_action(&request, false).is_none());
    }
    assert!(
        !card.exists(),
        "a blocked request must leave the card untouched"
    );
}

#[test]
fn web_diagrams_need_a_legal_confirmed_position_and_the_same_game() {
    use serde_json::json;
    let card = empty_card("web-diagram");
    let (events, board) = mpsc::channel();
    let (tx, requests) = mpsc::channel();
    let mut device = app_lit(&card, board, tx);
    let status = json!({"op":"state"});
    let codes = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    events
        .send(BoardEvent::Occupancy(codes.map(|p| !p.is_empty())))
        .expect("fields");
    events.send(BoardEvent::Pieces(codes)).expect("position");
    device.tick();
    let state = device.browser_action(&status, false).expect("state");
    assert!(state.get("actual").is_none());
    assert_eq!(
        state["occupied"],
        format!("{}{}{}", "1".repeat(16), "0".repeat(32), "1".repeat(16))
    );
    assert!(
        device
            .browser_action(&status, true)
            .expect("spectator")
            .get("occupied")
            .is_none()
    );
    let id = device.session.game_id();
    let legal = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2";
    let mut play = json!({"op":"position","id":id,"position":state["fen"],"ply":0,"value":legal,"paused":false});
    assert!(device.browser_action(&play, false).is_none());
    play["confirmed"] = json!(true);
    assert!(device.browser_action(&play, true).is_none());
    for bad in [
        "4k3/8/8/8/8/8/8/8 w - - 0 1",
        "4k3/4K3/8/8/8/8/8/8 w - - 0 1",
        "4k3/8/8/8/8/8/4P3/4K3 w K - 0 1",
        "4k3/8/8/8/8/8/4P3/4K3 w - e6 0 1",
        "4k3/8/8/8/8/8/4R3/4K3 w - - 0 1",
    ] {
        play["value"] = json!(bad);
        assert_eq!(
            device.browser_action(&json!({"op":"validatePosition","value":bad}), false),
            Some(json!(false)),
            "{bad}"
        );
        assert!(device.browser_action(&play, false).is_none());
    }
    assert_eq!(device.session.game_id(), id);
    assert!(
        !requests
            .try_iter()
            .any(|r| matches!(r, BoardRequest::Follow(_)))
    );
    assert_eq!(
        device.browser_action(&json!({"op":"validatePosition","value":legal}), false),
        Some(json!(true))
    );
    device.command(Command::OpenSetup);
    play["value"] = json!(legal);
    assert!(
        device.browser_action(&play, false).is_none(),
        "changed pause state"
    );
    play["paused"] = json!(true);
    assert_eq!(device.browser_action(&play, false), Some(json!(true)));
    assert!(!device.session.suspended());
    assert!(device.browser_action(&play, false).is_none(), "stale game");
    assert_eq!(
        device.browser_action(&status, false).expect("live")["fen"],
        legal
    );
    assert!(
        requests.try_iter().any(
            |r| matches!(r,BoardRequest::Follow(pos) if *pos==*device.session.game().current())
        )
    );
    events
        .send(BoardEvent::Disconnected(Lost::Unplugged))
        .expect("offline");
    device.tick();
    let lost = device.browser_action(&status, false).expect("offline");
    assert!(lost.get("occupied").is_none() && lost.get("actual").is_none());
    let _ = std::fs::remove_dir_all(card);
}

#[test]
fn web_practice_never_plays_a_trial_move_or_stops_a_live_game() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-practice", board, &events);
    let status = json!({"op":"state"});
    let request = |state: &serde_json::Value| {
        json!({"op":"practice","id":state["id"],
         "position":state["fen"],"ply":state["ply"],"paused":state["paused"],"confirmed":true})
    };
    let original = device.game_pgn();
    let state = device.browser_action(&status, false).unwrap();
    assert_eq!(state["practiceReady"], true);
    let mut req = request(&state);
    assert!(device.browser_action(&req, true).is_none());
    req["confirmed"] = json!(false);
    assert!(device.browser_action(&req, false).is_none());
    req["confirmed"] = json!(true);
    device.browser_action(&req, false).unwrap();
    assert!(device.session.suspended());
    assert!(device.browser_action(&req, false).is_none());
    play_on_board(&events, &device, "d2d4");
    device.tick();
    let reading = device.browser_action(&status, false).unwrap();
    assert_ne!(reading["actual"], state["actual"]);
    assert_eq!(reading["fen"], state["fen"]);
    assert_eq!(reading["practiceReady"], true);
    assert_eq!(original, device.game_pgn());
    device.command(Command::CloseSetup);
    assert_eq!(original, device.game_pgn());
    events
        .send(BoardEvent::Pieces(codes_from_board(
            &Board::new(),
            Orientation::WhiteBottom,
        )))
        .unwrap();
    device.tick();
    play_on_board(&events, &device, "e2e4");
    device.tick();
    let live = device.browser_action(&status, false).unwrap();
    assert_eq!(live["practiceReady"], false);
    assert!(device.browser_action(&request(&live), false).is_none());
    assert!(!device.session.suspended());
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_reads_piece_sensors_in_the_sessions_orientation() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let mut device = app(
        &empty_card("web-flipped"),
        SharedStore::default(),
        Some(board),
    );
    events
        .send(BoardEvent::Pieces(codes_from_board(
            &Board::new(),
            Orientation::BlackBottom,
        )))
        .expect("start");
    device.tick();
    assert_eq!(device.session.orientation(), Orientation::BlackBottom);
    device.command(Command::OpenSetup);
    let placement = "4k3/8/8/8/4P3/8/8/4K3";
    events
        .send(BoardEvent::Pieces(codes_from_board(
            &placement.parse().expect("diagram"),
            Orientation::BlackBottom,
        )))
        .expect("sensors");
    device.tick();
    let live = device
        .browser_action(&json!({"op":"state"}), false)
        .expect("live");
    assert_eq!(live["actual"], placement);
    assert!(live.get("occupied").is_none());
}

/// Live application harness for the headless browser smoke test.
#[test]
#[ignore = "use tools/web/smoke.py"]
fn web_browser_fixture() {
    let dir = empty_card("web-browser");
    if std::env::var_os("WEB_PROGRESS_FIXTURE").is_some() {
        install_test_puzzle(&dir);
        std::fs::create_dir_all(dir.join("config")).unwrap();
        let mut training = puzzle::Progress::new(1500);
        let mut rating = estimate::Estimate::default();
        for solved in [true, false, true] {
            training.score("0000H", 916, solved);
            rating.count(&estimate::Result {
                opponent: "Maia".into(),
                rating: 1500,
                deviation: 80.,
                score: f64::from(solved),
            });
        }
        std::fs::write(dir.join(puzzle::PATH), training.to_toml()).unwrap();
        std::fs::write(dir.join(estimate::PATH), rating.to_toml()).unwrap();
    }
    if std::env::var_os("WEB_PERSONAL_FIXTURE").is_some() {
        std::fs::create_dir_all(dir.join("config")).expect("config");
        let p = Preferences {
            language: "fr".into(),
            computer: Some(("private-bridge".into(), "Private study".into())),
            ..Preferences::default()
        };
        let mut training = puzzle::Progress::new(1520);
        training.solved = 12;
        for (path, text) in [
            (preferences::PATH, p.to_toml()),
            (estimate::PATH, estimate::Estimate::default().to_toml()),
            (puzzle::PATH, training.to_toml()),
            (repertoire::PATH, repertoire::Progress::default().to_toml()),
            ("config/private.toml", "never-export".into()),
        ] {
            std::fs::write(dir.join(path), text).expect("fixture");
        }
    }
    let (events, board) = mpsc::channel();
    let (requests, _receiver) = mpsc::channel();
    let mut device = if std::env::var_os("WEB_VARIATION_FIXTURE").is_some() {
        variation_device("web-variation-fixture", board, &events).0
    } else if std::env::var_os("WEB_OCCUPANCY_FIXTURE").is_some() {
        let device = app_lit(&dir, board, requests);
        let codes = codes_from_board(&Board::new(), Orientation::WhiteBottom);
        events
            .send(BoardEvent::Occupancy(codes.map(|p| !p.is_empty())))
            .expect("fields");
        events.send(BoardEvent::Pieces(codes)).expect("start");
        device
    } else if std::env::var_os("WEB_UPDATES_FIXTURE").is_some() {
        web_updater(&dir, &Releases::publish(), &Arc::default())
    } else {
        let device = app(&dir, SharedStore::default(), Some(board));
        events
            .send(BoardEvent::Pieces(codes_from_board(
                &Board::new(),
                Orientation::WhiteBottom,
            )))
            .expect("start");
        device
    };
    let server =
        femtochess_web::Server::start([127, 0, 0, 1].into(), 0, Some(dir.clone())).expect("listen");
    println!(
        "WEB_FIXTURE {}#pair={}",
        server.address,
        server.pairing_code().expect("pin")
    );
    device.web = Some(server);
    // The browser test can send physical moves and complete setup positions.
    let (tx, physical) = mpsc::sync_channel(1);
    if std::env::var_os("WEB_PRACTICE_FIXTURE").is_some() {
        std::thread::spawn(move || {
            for line in std::io::stdin().lines() {
                if tx.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(180) {
        if let Ok(line) = physical.try_recv() {
            if let Some(fen) = line.strip_prefix("fen ") {
                let position = web::diagram(fen).unwrap();
                events
                    .send(BoardEvent::Pieces(codes_from_board(
                        position.board(),
                        Orientation::WhiteBottom,
                    )))
                    .unwrap();
            } else {
                play_on_board(&events, &device, line.trim());
            }
        }
        device.tick();
        std::thread::sleep(TICK);
    }
}

fn variation_device(
    name: &str,
    board: Receiver<BoardEvent>,
    events: &Sender<BoardEvent>,
) -> (App, PathBuf) {
    use femtochess_core::shakmaty::uci::UciMove;
    let (mut device, card) = counted_app_fitting(
        name,
        &Census::default(),
        Opponent::HumanLike,
        true,
        board,
        events,
    );
    let mut builder = femtochess_otree::Builder::new(8, 64);
    let mv = UciMove::from_ascii(b"e2e4")
        .unwrap()
        .to_move(&Chess::default())
        .unwrap();
    builder.add_game(&[mv], 1600, 1650, Some(Color::White));
    let other = UciMove::from_ascii(b"g1f3")
        .unwrap()
        .to_move(&Chess::default())
        .unwrap();
    builder.add_game(&[other], 1100, 1100, None);
    let mut bytes = Vec::new();
    builder.write(&mut bytes, 1, "fixture").unwrap();
    let source: Box<dyn femtochess_platform::ReadSeek> = Box::new(std::io::Cursor::new(bytes));
    device
        .ui
        .set_tree(femtochess_otree::Tree::open(source).unwrap());
    (device, card)
}

#[test]
fn web_opening_uses_the_physical_training_session_and_keeps_the_game() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-opening", board, &events);
    let status = device
        .browser_action(&json!({"op":"state"}), false)
        .unwrap();
    let tree = || repertoire::Tree::read(&b"1. e4 e5 (1... c5) 2. Nf3 *"[..]).unwrap();
    let mut req = json!({"op":"trainOpening","value":"study.pgn","side":"white","confirmed":true,
       "paused":status["paused"],"id":status["id"],"position":status["fen"],"ply":55});
    assert!(device.start_web_opening(&req, tree()).is_none());
    req["ply"] = status["ply"].clone();
    assert!(device.browser_action(&req, true).is_none());
    assert!(device.browser_action(&req, false).is_none());
    let original = device.game_pgn();
    assert_eq!(device.start_web_opening(&req, tree()), Some(json!(true)));
    assert!(device.session.suspended());
    assert!(device.ui.opening_line().is_some());
    assert_eq!(
        device.ui.repertoires().of_file("study.pgn"),
        Some((Color::White, 0, 1))
    );
    assert!(device.start_web_opening(&req, tree()).is_none());
    assert_eq!(
        device.browser_action(&json!({"op":"editOpening"}), false),
        Some(json!(false))
    );
    tick_until(&mut device, |app| {
        app.ui
            .opening_line()
            .is_some_and(|line| line.stage() == femtochess_core::exercise::Stage::Find)
    });
    play_on_board(&events, &device, "e2e4");
    tick_until(&mut device, |app| {
        app.ui
            .opening_line()
            .is_some_and(|line| line.game().ply_count() > 0)
    });
    assert_eq!(original, device.game_pgn());
    assert!(card.join(repertoire::PATH).is_file());
    let _ = std::fs::remove_dir_all(card);
}

#[test]
fn web_progress_follows_counted_games_in_order() {
    use femtochess_core::estimate::{Estimate, Result};
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-stats", board, &events);
    let request = json!({"op":"progress"});
    assert!(device.browser_action(&request, true).is_none());
    let mut estimate = Estimate::default();
    let mut history = Vec::new();
    for i in 0..12 {
        estimate.count(&Result {
            opponent: "Maia".into(),
            rating: 1500,
            deviation: 80.,
            score: f64::from(i % 2),
        });
        history.push(estimate.elo().unwrap());
    }
    device.ui.set_estimate(&estimate.to_toml());
    let progress = device.browser_action(&request, false).unwrap();
    assert_eq!(progress["history"], json!(&history[2..]));
    assert_eq!(progress["games"], 12);
    assert!(progress["puzzles"].is_null());
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_game_analysis_yields_to_the_first_live_move_without_pausing() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-review", board, &events);
    let pgn = device.game_pgn();
    let request = |device: &mut App| {
        let state = device
            .browser_action(&json!({"op":"state"}), false)
            .unwrap();
        json!({"op":"reviewPosition","id":state["id"],"ply":state["ply"],"position":state["fen"], "value":state["fen"]})
    };
    let mut req = request(&mut device);
    assert!(device.browser_action(&req, true).is_none());
    let first = device.browser_action(&req, false).unwrap();
    assert!(device.browser_action(&req, false).is_none());
    req["revision"] = first;
    req["op"] = json!("explore");
    assert!(device.browser_action(&req, false).is_none());
    req["op"] = json!("exploreStatus");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        device.tick();
        let reply = device.browser_action(&req, false).unwrap();
        if reply["busy"] == false {
            assert!(
                reply["share"].is_number() && reply["best"].is_string(),
                "{reply}"
            );
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(device.game_pgn(), pgn);
    assert!(!device.session.suspended());
    req["op"] = json!("endExplore");
    assert_eq!(device.browser_action(&req, false), Some(json!(true)));
    assert!(device.browser_action(&req, false).is_none());
    let mut trial = request(&mut device);
    trial["revision"] = device.browser_action(&trial, false).unwrap();
    device.tick();
    assert!(device.analyst.as_ref().unwrap().current_id().is_some());
    play_on_board(&events, &device, "e2e4");
    device.tick();
    assert_eq!(device.session.game().ply_count(), 1);
    assert!(!device.session.suspended());
    assert!(device.analyst.as_ref().unwrap().current_id().is_none());
    trial["op"] = json!("exploreStatus");
    assert!(device.browser_action(&trial, false).is_none());
    let fresh = request(&mut device);
    assert!(device.browser_action(&fresh, false).is_none());
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_game_analysis_distinguishes_mate_draw_and_a_missing_engine() {
    use serde_json::json;
    let card = empty_card("web-mate");
    let mut device = app(&card, SharedStore::default(), None);
    let state = device
        .browser_action(&json!({"op":"state"}), false)
        .unwrap();
    let mut req = json!({"id":state["id"],"ply":state["ply"],"position":state["fen"]});
    for (fen, score, share) in [
        ("7k/6Q1/6K1/8/8/8/8/8 b - - 0 1", "1-0", json!(1.0)),
        ("8/8/8/8/8/6k1/6q1/7K w - - 0 1", "0-1", json!(0.0)),
        ("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1", "½-½", json!(0.5)),
        (state["fen"].as_str().unwrap(), "", json!(null)),
    ] {
        req["value"] = json!(fen);
        req["op"] = json!("reviewPosition");
        req["revision"] = device.browser_action(&req, false).unwrap();
        device.tick();
        req["op"] = json!("exploreStatus");
        let data = device.browser_action(&req, false).unwrap();
        assert_eq!(data["busy"], false);
        assert_eq!(data["share"], share);
        assert_eq!(data["score"], score);
    }
    req["op"] = json!("endExplore");
    device.browser_action(&req, false).unwrap();
    assert!(!device.session.suspended());
}

fn comparison_request(device: &mut App) -> serde_json::Value {
    use serde_json::json;
    let state = device
        .browser_action(&json!({"op":"state"}), false)
        .unwrap();
    json!({"op":"explore","id":state["id"],"ply":state["ply"],"position":state["fen"],
        "value":state["fen"],"paused":state["paused"],"confirmed":true,"elo":1600,"band":true})
}

fn compare_moves(device: &mut App, request: &mut serde_json::Value) -> serde_json::Value {
    use serde_json::json;
    request["revision"] = device.browser_action(request, false).unwrap();
    let mut poll = request.clone();
    poll["op"] = json!("exploreStatus");
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        device.tick();
        let data = device.browser_action(&poll, false).unwrap();
        if data["busy"] == false {
            return data;
        }
        assert!(Instant::now() < deadline, "{data}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn web_comparison_changes_rating_without_changing_the_game() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-compare", board, &events);
    let pgn = device.game_pgn();
    let mut req = comparison_request(&mut device);
    assert!(device.browser_action(&req, true).is_none());
    for bad in [
        json!(599),
        json!(2601),
        json!(1600.5),
        json!("1600"),
        json!(null),
    ] {
        req["elo"] = bad;
        assert!(device.browser_action(&req, false).is_none());
        assert!(!device.session.suspended());
    }
    req["elo"] = json!(1600);
    req["revision"] = device.browser_action(&req, false).unwrap();
    device.tick();
    let stale = req.clone();
    req["elo"] = json!(1100);
    let low = compare_moves(&mut device, &mut req);
    assert!(device.browser_action(&stale, false).is_none());
    assert_eq!(low["maia"][0]["probability"], 0.375, "{low}");
    assert_eq!(
        low["sample"],
        json!({"range":[1000,1199],"source":"fixture","games":1})
    );
    assert_eq!(low["moves"][0]["uci"], "g1f3");
    assert!(low["moves"][0]["rating"].is_null());
    req["elo"] = json!(1600);
    req["band"] = json!(false);
    let all = compare_moves(&mut device, &mut req);
    assert_eq!(all["source"], "Gaia");
    assert!(all["lines"][0]["moves"][0].is_string());
    assert_eq!(all["sample"]["games"], 2);
    assert_eq!(all["maia"], json!([{"uci":"e2e4","probability":0.625}]));
    req["op"] = json!("endExplore");
    device.browser_action(&req, false).unwrap();
    assert!(!device.session.suspended());
    assert_eq!(device.game_pgn(), pgn);
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_comparison_filters_before_ranking_and_counts_the_long_tail() {
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-compare-tail", board, &events);
    let mut builder = femtochess_otree::Builder::new(8, 64);
    let moves = Chess::default().legal_moves();
    for &mv in &moves[..8] {
        for _ in 0..2 {
            builder.add_game(&[mv], 1100, 1100, None);
        }
    }
    builder.add_game(&[moves[8]], 1600, 1600, None);
    let mut bytes = Vec::new();
    builder.write(&mut bytes, 1, "tail").unwrap();
    let source: Box<dyn femtochess_platform::ReadSeek> = Box::new(std::io::Cursor::new(bytes));
    device
        .ui
        .set_tree(femtochess_otree::Tree::open(source).unwrap());
    let mut req = comparison_request(&mut device);
    let filtered = compare_moves(&mut device, &mut req);
    assert_eq!(filtered["sample"]["games"], 1);
    assert_eq!(filtered["moves"][0]["draws"], 1);
    req["band"] = serde_json::json!(false);
    let all = compare_moves(&mut device, &mut req);
    assert_eq!(all["sample"]["games"], 17);
    let top = all["moves"].as_array().unwrap();
    assert_eq!(top.len(), 8);
    assert!(top.iter().all(|m| m["draws"] == 2));
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_comparison_degrades_per_source_and_reuses_workers() {
    for (name, together) in [("web-both", true), ("web-one", false)] {
        let census = Census::default();
        let (events, board) = mpsc::channel();
        let (mut device, card) =
            counted_app_fitting(name, &census, Opponent::Strong, together, board, &events);
        let mut req = comparison_request(&mut device);
        for _ in 0..2 {
            let data = compare_moves(&mut device, &mut req);
            assert!(data["sample"].is_null());
            assert!(data["lines"][0]["moves"][0].is_string());
            assert_eq!(data["maia"][0]["uci"].is_string(), together, "{data}");
        }
        assert_eq!(census.most(), if together { 2 } else { 1 });
        std::fs::remove_dir_all(card).unwrap();
    }
    let card = empty_card("web-missing-models");
    std::fs::create_dir_all(&card).unwrap();
    let mut device = app(&card, SharedStore::default(), None);
    let mut req = comparison_request(&mut device);
    let data = compare_moves(&mut device, &mut req);
    assert_eq!(data["maia"], serde_json::json!([]));
    assert_eq!(data["lines"], serde_json::json!([]));
    assert!(data["sample"].is_null());
    std::fs::remove_dir_all(card).unwrap();
}

/// Run alone so the process high-water mark excludes other tests.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the fetched data"]
fn web_comparison_memory() {
    let report = |stage: &str| {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        for line in status
            .lines()
            .filter(|l| l.starts_with("VmRSS:") || l.starts_with("VmHWM:"))
        {
            eprintln!("{stage} {line}");
        }
    };
    let root = femtochess_test_support::data("");
    let card = empty_card("web-real-comparison");
    for file in [
        "engines/maia3/maia3-5m-int8.safetensors",
        femtochess_gaia::NETWORK,
    ] {
        let dest = card.join(file);
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::copy(root.join(file), dest).unwrap();
    }
    let (events, board) = mpsc::channel();
    let mut caps = capabilities(true);
    caps.maia_and_gaia = true;
    report("before");
    let mut device = app_overridden(
        &card,
        SharedStore::default(),
        Some(board),
        caps,
        TestClock::at(Some(DEC_15_2330)),
        Overrides {
            engine: Some("maia3-5m-int8".into()),
            ..Default::default()
        },
    );
    events
        .send(BoardEvent::Pieces(codes_from_board(
            &Board::new(),
            Orientation::WhiteBottom,
        )))
        .unwrap();
    tick_until(&mut device, |app| {
        app.session().phase() == Phase::HumanToMove
    });
    let mut req = comparison_request(&mut device);
    let data = compare_moves(&mut device, &mut req);
    report("both");
    assert!(
        data["maia"][0]["probability"].is_number() && data["lines"][0]["moves"][0].is_string(),
        "{data}"
    );
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_variations_keep_the_game_and_reject_late_results() {
    use serde_json::json;
    let (events, board) = mpsc::channel();
    let (mut device, card) = variation_device("web-variation", board, &events);
    let pgn = device.game_pgn();
    let state = json!({"op":"state"});
    let before = device.browser_action(&state, false).unwrap();
    let mut req = json!({"id":before["id"],"ply":before["ply"],"position":before["fen"],
        "op":"explore","paused":false,"confirmed":true,"value":"bad"});
    assert!(device.browser_action(&req, false).is_none());
    assert!(!device.session.suspended());
    req["value"] = before["fen"].clone();
    assert!(device.browser_action(&req, true).is_none());
    let first = device.browser_action(&req, false).unwrap();
    assert!(device.session.suspended());
    assert!(device.browser_action(&req, false).is_none());
    device.tick();
    req["revision"] = first.clone();
    let second = device.browser_action(&req, false).unwrap();
    req["op"] = json!("endExplore");
    assert!(device.browser_action(&req, false).is_none());
    req["revision"] = second;
    req["op"] = json!("exploreStatus");
    let deadline = Instant::now() + Duration::from_secs(5);
    let data = loop {
        device.tick();
        let data = device.browser_action(&req, false).unwrap();
        if data["busy"] == false {
            break data;
        }
        assert!(Instant::now() < deadline, "{data}");
        std::thread::sleep(Duration::from_millis(10));
    };
    let e4 = data["moves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["uci"] == "e2e4")
        .unwrap();
    assert_eq!(e4["wins"], 1);
    assert!(data["lines"][0]["moves"][0].is_string(), "{data}");
    assert_eq!(device.game_pgn(), pgn);
    req["op"] = json!("endExplore");
    device.browser_action(&req, false).unwrap();
    let after = device.browser_action(&state, false).unwrap();
    for field in ["id", "ply", "fen", "phase", "paused"] {
        assert_eq!(before[field], after[field], "{field}");
    }
    assert_eq!(device.game_pgn(), pgn);
    req["op"] = json!("explore");
    req["revision"] = json!(null);
    req["revision"] = device.browser_action(&req, false).unwrap();
    play_on_board(&events, &device, "e2e4");
    device.tick();
    req["op"] = json!("endExplore");
    device.browser_action(&req, false).unwrap();
    assert!(device.session.suspended());
    device.command(Command::CloseSetup);
    assert_eq!(device.game_pgn(), pgn);
    assert!(device.session.to_set_up());
    events
        .send(BoardEvent::Pieces(codes_from_board(
            &Board::new(),
            Orientation::WhiteBottom,
        )))
        .unwrap();
    device.tick();
    assert!(!device.session.to_set_up());

    device.command(Command::OpenSetup);
    req["op"] = json!("explore");
    req["paused"] = json!(true);
    req["revision"] = json!(null);
    req["revision"] = device.browser_action(&req, false).unwrap();
    req["op"] = json!("endExplore");
    device.browser_action(&req, false).unwrap();
    assert!(device.session.suspended());
    std::fs::remove_dir_all(card).unwrap();
}

#[test]
fn web_observers_stale_commands_and_online_games_are_read_only() {
    use femtochess_core::clock::TimeControl;
    use serde_json::json;
    let card = empty_card("web-safety");
    let mut device = app(&card, SharedStore::default(), None);
    let status = json!({"op":"state"});
    let guest = device.browser_action(&status, true).expect("guest view");
    for key in ["actual", "lines", "expected", "pending", "switchSides"] {
        assert!(guest.get(key).is_none());
    }
    let change = |state: &serde_json::Value| {
        json!({"op":"language","value":"fr",
        "id":state["id"],"ply":state["ply"],"position":state["fen"]})
    };
    let valid = change(&guest);
    assert!(device.browser_action(&valid, true).is_none());
    let mut stale = valid.clone();
    stale["ply"] = json!(30);
    assert!(device.browser_action(&stale, false).is_none());
    assert_eq!(device.ui.language(), ui_model::Language::En);
    assert!(device.browser_action(&valid, false).is_some());
    assert_eq!(device.ui.language(), ui_model::Language::Fr);
    device.session.start_remote(
        Chess::default(),
        &[],
        Color::White,
        TimeControl::fischer(5, 0),
        Duration::ZERO,
    );
    let online = device.browser_action(&status, false).expect("live");
    assert_eq!(online["online"], true);
    assert!(
        device
            .browser_action(&json!({"op":"progress"}), false)
            .is_none()
    );
    assert!(online.get("lines").is_none());
    assert!(device.browser_action(&change(&online), false).is_none());
    let mut trial = change(&online);
    trial["op"] = json!("explore");
    trial["confirmed"] = json!(true);
    trial["paused"] = online["paused"].clone();
    trial["value"] = online["fen"].clone();
    assert!(device.browser_action(&trial, false).is_none());
    trial["op"] = json!("reviewPosition");
    assert!(device.browser_action(&trial, false).is_none());
    trial["op"] = json!("practice");
    assert!(device.browser_action(&trial, false).is_none());
    assert!(device.browser_action(&json!({"op":"pgn"}), false).is_none());
}

#[test]
fn web_settings_open_pair_and_revoke() {
    let dir = empty_card("web-settings");
    let mut parts = capabilities(true);
    parts.wifi = true;
    let mut device = app_on_network(&dir, &SharedSecrets::default(), parts);
    let server = femtochess_web::Server::start([127, 0, 0, 1].into(), 0, None).expect("loopback");
    let url = server.address.clone();
    device.command(Command::OpenSettings);
    device.command(Command::OpenWeb);
    let page = |app: &App| {
        let ui_model::View::Wifi(view) = ui_model::view(&app.session, &app.ui, "Maia", app.now())
        else {
            panic!("expected pairing screen")
        };
        view
    };
    assert_eq!(page(&device).actions[0].command, Command::ToggleWeb);
    assert!(page(&device).qr.is_none());
    device
        .ui
        .web_start_error(server.ip, &std::io::Error::other("TCP 8647"));
    let failure = page(&device);
    assert!(failure.problem && failure.qr.is_none());
    assert_eq!(failure.text, "TCP 8647");
    assert_eq!(failure.detail, server.ip.to_string());
    assert_eq!(failure.actions[0].command, Command::ToggleWeb);
    device
        .ui
        .web_status(Some(&url), server.pairing_code(), false);
    assert!(page(&device).qr.is_some());
    assert_eq!(page(&device).text, url);
    device.ui.web_status(Some(&url), Some(""), false);
    assert!(page(&device).qr.is_none());
    assert!(page(&device).detail.is_empty());
    device.web = Some(server);
    device.command(Command::ToggleWeb);
    assert!(device.web.is_none());
    assert_ne!(page(&device).text, url);
}
