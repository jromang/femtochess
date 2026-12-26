use super::*;
use crate::{RestView, View, view};
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::clock::{Cadence, TimeControl};
use femtochess_core::preferences::Preferences;
use femtochess_core::session::Settings;
use femtochess_core::shakmaty::{Board, Square};
use femtochess_platform::Capabilities;

const EN: Language = Language::En;

fn t(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// A device with Gaia's network, and one without.
fn with_gaia() -> (Session, Ui) {
    let available = vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage];
    let ui = Ui::new(Preferences::default(), available, 1);
    (Session::new(Settings::default()), ui)
}

fn without_gaia() -> (Session, Ui) {
    let ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    (Session::new(Settings::default()), ui)
}

/// The board read, as the application reads it: the session, then the screens.
fn read(s: &mut Session, ui: &mut Ui, board: &Board, now: Duration) -> Vec<Effect> {
    let effects = s.on_board(&codes_from_board(board, Orientation::WhiteBottom), now);
    ui.on_board(s);
    effects
}

/// The starting position after `moves`, each from a square to another.
fn after(moves: &[(Square, Square)]) -> Board {
    let mut board = Board::new();
    for &(from, to) in moves {
        if let Some(piece) = board.remove_piece_at(from) {
            board.set_piece_at(to, piece);
        }
    }
    board
}

fn shown(s: &Session, ui: &Ui, now: Duration) -> View {
    view(s, ui, "Maia 1500", now)
}

fn home(s: &Session, ui: &Ui, now: Duration) -> HomeView {
    match shown(s, ui, now) {
        View::Home(home) => home,
        other => panic!("not Home: {other:?}"),
    }
}

fn commands(actions: &[Action]) -> Vec<Command> {
    actions.iter().map(|a| a.command).collect()
}

/// At start, Home: before the board is read, and over the game its first reading makes ready
/// (the pieces already in the starting position); a move played shows the game.
#[test]
fn home_is_the_root_at_start() {
    let (mut s, mut ui) = without_gaia();
    assert!(matches!(shown(&s, &ui, t(0)), View::Home(_)));
    read(&mut s, &mut ui, &Board::new(), t(0));
    assert_eq!(s.phase(), Phase::HumanToMove, "a game ready");
    let home = home(&s, &ui, t(10));
    assert_eq!(
        (home.play, home.opponent.as_str(), home.set_up),
        (
            text::play_card(EN),
            "Maia 1500 · 15+10",
            text::or_set_up(EN)
        )
    );
    assert!(home.can_set_up);
    assert_eq!(home.bar.board, crate::Light::On);
    let effects = read(
        &mut s,
        &mut ui,
        &after(&[(Square::E2, Square::E4)]),
        t(1000),
    );
    assert!(effects.iter().any(|e| matches!(e, Effect::Search { .. })));
    assert!(matches!(shown(&s, &ui, t(1010)), View::Game(_)));
}

/// The board first read without the starting position: Home; the starting position then set
/// up starts a game, which shows (from the set-up screen too).
#[test]
fn the_starting_position_set_up_shows_the_game() {
    let (mut s, mut ui) = without_gaia();
    read(&mut s, &mut ui, &Board::empty(), t(0));
    assert_eq!(s.phase(), Phase::WaitingForStart);
    ui.apply(&mut s, Command::SetUpPieces, t(10));
    let View::SetUp(set_up) = shown(&s, &ui, t(10)) else {
        panic!("the set-up screen")
    };
    assert_eq!(set_up.title, text::set_up_title(EN));
    read(&mut s, &mut ui, &Board::new(), t(100));
    let View::Game(game) = shown(&s, &ui, t(110)) else {
        panic!("the game")
    };
    // Nothing played: no Undo, the way Home in its place.
    assert_eq!(
        commands(&game.actions),
        [Command::Home, Command::OpenNewGame, Command::OpenMore]
    );
    // Home, its set-up screen closed.
    ui.apply(&mut s, Command::Home, t(200));
    let _ = home(&s, &ui, t(200));
}

/// A game over: its end on the game screen, with the way Home first; Home then, until the
/// starting position set up starts the next game. The clock at rest wakes to Home too.
#[test]
fn home_after_a_game() {
    let (mut s, mut ui) = without_gaia();
    read(&mut s, &mut ui, &Board::empty(), t(0));
    read(&mut s, &mut ui, &Board::new(), t(100));
    read(
        &mut s,
        &mut ui,
        &after(&[(Square::E2, Square::E4)]),
        t(1000),
    );
    // The kings in the centre: White wins.
    let mut declared = after(&[(Square::E8, Square::D5)]);
    declared.discard_piece_at(Square::E2);
    let king = declared
        .remove_piece_at(Square::E1)
        .expect("the white king");
    declared.set_piece_at(Square::E4, king);
    read(&mut s, &mut ui, &declared, t(2000));
    assert!(matches!(s.phase(), Phase::Over(_)));
    let View::Game(game) = shown(&s, &ui, t(2010)) else {
        panic!("the game's end")
    };
    assert!(game.game_over);
    assert_eq!(
        commands(&game.actions),
        [
            Command::Home,
            Command::Undo,
            Command::OpenNewGame,
            Command::OpenSetup
        ]
    );
    ui.apply(&mut s, Command::Home, t(3000));
    let _ = home(&s, &ui, t(3000));
    read(&mut s, &mut ui, &Board::new(), t(4000));
    assert!(matches!(shown(&s, &ui, t(4010)), View::Game(_)));

    // Over again, left on its screen: the clock at rest comes, and wakes to Home.
    let (mut s, mut ui) = without_gaia();
    read(&mut s, &mut ui, &Board::empty(), t(0));
    read(&mut s, &mut ui, &Board::new(), t(100));
    read(&mut s, &mut ui, &declared, t(1000));
    assert!(matches!(shown(&s, &ui, t(1010)), View::Game(_)));
    ui.activity(t(1000));
    ui.rest(&s, t(1000 + 120_000));
    assert!(matches!(
        shown(&s, &ui, t(121_000)),
        View::Rest(RestView { .. })
    ));
    ui.activity(t(121_000));
    let _ = home(&s, &ui, t(121_000));
}

/// Home's ways and their Back: Play to New game, Online to Lichess, Settings, the set-up
/// screen; each comes back to Home.
#[test]
fn home_s_ways_and_back() {
    let (mut s, mut ui) = with_gaia();
    read(&mut s, &mut ui, &Board::new(), t(0));
    let tiles = home(&s, &ui, t(0)).tiles;
    let ways = [
        (Command::OpenNewGame, Command::CloseNewGame),
        (Command::SetUpPieces, Command::Home),
        (tiles[2].command.expect("Online"), Command::CloseLichess),
        (tiles[4].command.expect("Openings"), Command::CloseOpenings),
        (tiles[5].command.expect("Settings"), Command::CloseSettings),
    ];
    for (open, back) in ways {
        ui.apply(&mut s, open, t(10));
        let screen = shown(&s, &ui, t(10));
        assert!(
            match open {
                Command::OpenNewGame => matches!(screen, View::NewGame(_)),
                Command::SetUpPieces => matches!(screen, View::SetUp(_)),
                Command::OpenLichess => matches!(screen, View::Lichess(_)),
                Command::OpenOpenings => matches!(screen, View::Training(_)),
                _ => matches!(screen, View::Settings(_)),
            },
            "{open:?}: {screen:?}"
        );
        ui.apply(&mut s, back, t(20));
        let _ = home(&s, &ui, t(20));
    }
    // Play's Start: the game, against Maia.
    ui.apply(&mut s, Command::OpenNewGame, t(30));
    ui.apply(&mut s, Command::Start, t(30));
    let View::Game(game) = shown(&s, &ui, t(40)) else {
        panic!("the game")
    };
    assert_eq!(game.opponent.name, "Maia 1500");
}

/// Analyse: Gaia watches the game ready, for once (the preferences keep their mode), its
/// analysis with the way Home, never under the clock at rest. Home again: the analysis is
/// left (its move saved), the mode as it was; the starting position set up starts a game
/// against Maia.
#[test]
fn analyse_from_home_is_for_once() {
    let (mut s, mut ui) = with_gaia();
    read(&mut s, &mut ui, &Board::new(), t(0));
    let applied = ui.apply(&mut s, Command::Analyse, t(10));
    assert!(!applied.preferences_changed);
    assert!(
        applied
            .effects
            .iter()
            .any(|e| matches!(e, Effect::Analyze { .. }))
    );
    assert_eq!(
        (ui.preferences().mode, s.mode()),
        (Mode::Normal, Mode::Analysis)
    );
    let View::Analysis(analysis) = shown(&s, &ui, t(20)) else {
        panic!("the analysis")
    };
    assert_eq!(
        commands(&analysis.actions),
        [
            Command::Home,
            Command::OpenNewGame,
            Command::SetMode(Mode::Normal)
        ]
    );
    // Not covered by the clock at rest, moves played or not.
    ui.activity(t(20));
    ui.rest(&s, t(20 + 120_000));
    assert!(!ui.resting());
    let effects = read(
        &mut s,
        &mut ui,
        &after(&[(Square::E2, Square::E4)]),
        t(130_000),
    );
    assert!(!effects.iter().any(|e| matches!(e, Effect::Search { .. })));
    let View::Analysis(analysis) = shown(&s, &ui, t(130_010)) else {
        panic!("the analysis")
    };
    assert_eq!(analysis.actions[0].command, Command::Home);
    assert_eq!(analysis.actions[1].command, Command::Undo);

    let applied = ui.apply(&mut s, Command::Home, t(131_000));
    assert!(
        applied
            .effects
            .iter()
            .any(|e| matches!(e, Effect::GameFinished(f) if f.end.is_none()))
    );
    assert_eq!(
        (ui.preferences().mode, s.mode()),
        (Mode::Normal, Mode::Normal)
    );
    assert_eq!(s.phase(), Phase::WaitingForStart, "the board shows 1. e4");
    let home = home(&s, &ui, t(131_000));
    assert_eq!(home.opponent, "Maia 1500 · 15+10");
    read(&mut s, &mut ui, &Board::new(), t(132_000));
    assert!(matches!(shown(&s, &ui, t(132_010)), View::Game(_)));
    let effects = read(
        &mut s,
        &mut ui,
        &after(&[(Square::E2, Square::E4)]),
        t(133_000),
    );
    assert!(
        effects.iter().any(|e| matches!(e, Effect::Search { .. })),
        "Maia answers"
    );
}

/// The board's white queen on c5 chooses the analysis mode for good: Home over the analysis,
/// whose next game, the starting position set up, Gaia analyses too; Analyse keeps it.
#[test]
fn the_c5_queen_chooses_the_analysis_for_good() {
    let (mut s, mut ui) = with_gaia();
    read(&mut s, &mut ui, &Board::new(), t(0));
    let applied = ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Analysis), t(10));
    assert!(applied.preferences_changed);
    assert!(matches!(shown(&s, &ui, t(20)), View::Analysis(_)));
    read(
        &mut s,
        &mut ui,
        &after(&[(Square::E2, Square::E4)]),
        t(1000),
    );
    ui.apply(&mut s, Command::Home, t(2000));
    let _ = home(&s, &ui, t(2000));
    assert_eq!(
        (ui.preferences().mode, s.mode()),
        (Mode::Analysis, Mode::Analysis)
    );
    read(&mut s, &mut ui, &Board::new(), t(3000));
    assert!(matches!(shown(&s, &ui, t(3010)), View::Analysis(_)));
    ui.apply(&mut s, Command::Home, t(4000));
    ui.apply(&mut s, Command::Analyse, t(4000));
    ui.apply(&mut s, Command::Home, t(5000));
    assert_eq!(
        (ui.preferences().mode, s.mode()),
        (Mode::Analysis, Mode::Analysis)
    );
}

/// Analyse without a game to watch (no starting position on the board): the position setup,
/// whose Start has Gaia analyse the board's position, for once; its Back, Home and the mode
/// as it was.
#[test]
fn analyse_without_a_game_sets_one_up() {
    let (mut s, mut ui) = with_gaia();
    let ending: Board = "8/8/8/4k3/8/8/8/R2K4".parse().expect("a board");
    read(&mut s, &mut ui, &ending, t(0));
    assert_eq!(s.phase(), Phase::WaitingForStart);
    ui.apply(&mut s, Command::Analyse, t(10));
    assert!(matches!(shown(&s, &ui, t(10)), View::Setup(_)));
    assert_eq!(s.mode(), Mode::Analysis);
    // Back: Home, the mode as it was.
    ui.apply(&mut s, Command::CloseSetup, t(20));
    let _ = home(&s, &ui, t(20));
    assert_eq!(s.mode(), Mode::Normal);
    ui.apply(&mut s, Command::Analyse, t(30));
    let applied = ui.apply(&mut s, Command::StartFromSetup, t(40));
    assert!(
        applied
            .effects
            .iter()
            .any(|e| matches!(e, Effect::Analyze { .. }))
    );
    assert!(matches!(shown(&s, &ui, t(50)), View::Analysis(_)));
    assert_eq!(ui.preferences().mode, Mode::Normal);
}

/// The tiles: Analyse with Gaia's network, Online with Wi-Fi, Puzzles with their file, Settings; what
/// the device lacks greyed, with the reason, and its touch does nothing.
#[test]
fn the_tiles_follow_the_device() {
    let tiles = |ui: &Ui, s: &Session| -> Vec<(String, String, bool)> {
        home(s, ui, t(0))
            .tiles
            .into_iter()
            .map(|t| (t.label, t.detail, t.enabled))
            .collect()
    };
    let row = |label: String, detail: String, enabled| (label, detail, enabled);
    let (mut s, mut ui) = with_gaia();
    assert_eq!(
        tiles(&ui, &s),
        [
            row(text::analyse(EN), text::GAIA.into(), true),
            row(text::games_title(EN), text::games_detail(EN), true),
            row(text::online(EN), text::LICHESS.into(), true),
            row(text::puzzles(EN), text::puzzles_missing(EN), false),
            row(text::openings(EN), text::openings_detail(EN), true),
            row(text::settings_tile(EN), text::settings_detail(EN), true),
        ]
    );
    assert_eq!(
        home(&s, &ui, t(0)).tiles[3].command,
        Some(Command::OpenPuzzles)
    );

    let mut capabilities: Capabilities = ui.capabilities().clone();
    capabilities.set(Part::Wifi, false);
    ui.set_capabilities(capabilities.clone());
    assert_eq!(
        tiles(&ui, &s)[2],
        row(
            text::online(EN),
            text::part_absent_short(EN, Part::Wifi),
            false
        )
    );
    capabilities.failed = vec![Part::Wifi];
    ui.set_capabilities(capabilities);
    assert_eq!(
        tiles(&ui, &s)[2],
        row(
            text::online(EN),
            text::part_failed_short(EN, Part::Wifi),
            false
        )
    );
    let applied = ui.apply(&mut s, Command::OpenLichess, t(0));
    assert!(applied.online.is_empty());
    let _ = home(&s, &ui, t(0));

    let (mut s, mut ui) = without_gaia();
    read(&mut s, &mut ui, &Board::new(), t(0));
    assert_eq!(
        tiles(&ui, &s)[0],
        row(text::analyse(EN), text::no_gaia(EN), false)
    );
    let applied = ui.apply(&mut s, Command::Analyse, t(0));
    assert!(applied.effects.is_empty() && !applied.preferences_changed);
    assert_eq!(ui.preferences().mode, Mode::Normal);
    let _ = home(&s, &ui, t(0));
}

/// The Play card: the opponent and the clock New game would start; Maia in place of Gaia
/// the device cannot offer.
#[test]
fn the_play_card_says_the_next_game() {
    let blitz = Cadence::Game(TimeControl::fischer(5, 3));
    let prefs = Preferences {
        opponent: Opponent::Strong,
        cadence: blitz,
        ..Preferences::default()
    };
    let s = Session::new(Settings::default());
    let ui = Ui::new(
        prefs.clone(),
        vec![Opponent::HumanLike, Opponent::Strong],
        1,
    );
    assert_eq!(home(&s, &ui, t(0)).opponent, "Gaia · 5+3");
    let ui = Ui::new(prefs, vec![Opponent::HumanLike], 1);
    assert_eq!(home(&s, &ui, t(0)).opponent, "Maia 1500 · 5+3");
    let prefs = Preferences {
        opponent: Opponent::Vintage,
        vintage: "turochamp".into(),
        ..Preferences::default()
    };
    let ui = Ui::new(prefs, vec![Opponent::HumanLike, Opponent::Vintage], 1);
    assert!(
        home(&s, &ui, t(0)).opponent.starts_with("Turochamp"),
        "{}",
        home(&s, &ui, t(0)).opponent
    );
}

/// The board's settings at Home: they apply (the game ready starts again with them), Home
/// stays and its card says so for a moment; the analysis mode shows Gaia's analysis.
#[test]
fn board_commands_at_home() {
    let (mut s, mut ui) = with_gaia();
    read(&mut s, &mut ui, &Board::new(), t(0));
    let id = s.game_id();
    let applied = ui.on_board_command(&mut s, BoardCommand::Level(2), t(100));
    assert!(applied.preferences_changed);
    assert_ne!(s.game_id(), id, "the game ready, again at Maia's new level");
    let home_now = home(&s, &ui, t(200));
    assert_eq!(home_now.notice, text::maia_level_chosen(EN, 1200));
    let later = home(&s, &ui, t(5000));
    assert_eq!(
        (later.notice.as_str(), later.opponent.as_str()),
        ("", "Maia 1200 · 15+10")
    );
    let blitz = Cadence::Game(TimeControl::fischer(3, 2));
    ui.on_board_command(&mut s, BoardCommand::Time(blitz), t(6000));
    assert_eq!(home(&s, &ui, t(12_000)).opponent, "Maia 1200 · 3+2");
    ui.on_board_command(&mut s, BoardCommand::Engine(1), t(13_000));
    assert_eq!(home(&s, &ui, t(20_000)).opponent, "Gaia · 3+2");
    ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Analysis), t(21_000));
    assert!(matches!(shown(&s, &ui, t(21_100)), View::Analysis(_)));
}

/// A game ready at Home whose board is shown wrong: its corrections, then Home once right.
#[test]
fn a_wrong_board_at_home_gets_its_corrections() {
    let (mut s, mut ui) = without_gaia();
    read(&mut s, &mut ui, &Board::new(), t(0));
    let knocked = after(&[(Square::G1, Square::D5)]);
    read(&mut s, &mut ui, &knocked, t(1000));
    s.on_tick(t(4000));
    assert!(matches!(shown(&s, &ui, t(4000)), View::FixBoard(_)));
    read(&mut s, &mut ui, &Board::new(), t(5000));
    let _ = home(&s, &ui, t(5000));
}
