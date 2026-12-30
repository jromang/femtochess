//! The files that the releases 0.2.0 to 0.3.1 wrote (`released/`, made by their own code) are read
//! with the same meaning. Each is named after the first release that wrote it so; the next one of
//! its kind, or 0.3.1, is where it ends.

use std::time::Duration;

use femtochess_core::board::Orientation;
use femtochess_core::clock::{Cadence, TimeControl};
use femtochess_core::commands::Mode;
use femtochess_core::estimate::{self, Estimate};
use femtochess_core::game::Game;
use femtochess_core::interrupted::Interrupted;
use femtochess_core::personal::Problem;
use femtochess_core::preferences::{
    ColorChoice, Opponent, Preferences, SoundLevel, Speak, TimeFormat, TutorLevel, VintageSpeed,
    VoiceCommands, WebTheme,
};
use femtochess_core::session::Aids;
use femtochess_core::{puzzle, repertoire};
use shakmaty::uci::UciMove;
use shakmaty::{ByColor, Color};

macro_rules! released {
    ($name:literal) => {
        include_str!(concat!("released/", $name, ".toml"))
    };
}

/// What was read, without a problem.
fn whole<T>((read, problems): (T, Vec<Problem>)) -> T {
    assert!(problems.is_empty(), "{problems:?}");
    read
}

fn settings(text: &str) -> Preferences {
    whole(Preferences::from_toml(text))
}

fn rating(text: &str) -> Estimate {
    whole(Estimate::from_toml(text))
}

fn puzzles(text: &str) -> puzzle::Progress {
    whole(puzzle::Progress::from_toml(text, 900))
}

fn openings(text: &str) -> repertoire::Progress {
    whole(repertoire::Progress::from_toml(text))
}

fn interrupted(text: &str) -> Interrupted {
    Interrupted::parse(text).expect("a game")
}

/// What the releases' player chose, all of it other than the default.
fn chosen() -> Preferences {
    Preferences {
        opponent: Opponent::Vintage,
        vintage: "mm4".into(),
        vintage_level: 3,
        vintage_module: "hg170".into(),
        vintage_speed: VintageSpeed::Real,
        vintage_recent: vec!["mm4".into(), "rebel5".into()],
        vintage_favourites: vec!["supercon".into(), "mm5".into()],
        elo: 1850,
        color: ColorChoice::Random,
        maia_follows: Some(-100),
        custom_times: [
            Some(Cadence::Game(TimeControl::fischer(25, 10))),
            Some(Cadence::tournament(40, 75, 15, 30)),
            Some(Cadence::MoveAverage(Duration::from_secs(45))),
            None,
            Some(Cadence::Nodes(5000)),
        ],
        cadence: Cadence::tournament(40, 90, 30, 30),
        sound: SoundLevel::All,
        voice: Some("fr-siwis".into()),
        speak: Speak::Both,
        voice_commands: VoiceCommands::Off,
        language: "fr".into(),
        web_theme: WebTheme::default(),
        book: Some("performance.bin".into()),
        book_play: std::collections::BTreeMap::new(),
        human_time: false,
        online_rated: true,
        ai_level: 6,
        mode: Mode::Kibitz,
        player_elo: Some(1650),
        tutor: TutorLevel::Players,
        computer: Some(("b1d9e0f2".into(), "Study PC".into())),
        time_zone: "America/Santiago".into(),
        clock_at_rest: None,
        screen_off: Some(30),
        battery_idle: None,
        steady_led_in_game: false,
        time_in_bar: false,
        time_format: TimeFormat::H12,
    }
}

#[test]
fn settings_are_read() {
    let default = Preferences::default();
    for text in [
        released!("settings-default-0.2.0"),
        released!("settings-default-0.2.1"),
        released!("settings-default-0.2.2"),
        released!("settings-default-0.2.6"),
        released!("settings-default-0.3.1"),
    ] {
        assert_eq!(settings(text), default);
    }

    // What a release did not know yet has its default.
    let of_0_2_6 = Preferences {
        voice_commands: default.voice_commands,
        ..chosen()
    };
    let of_0_2_2 = Preferences {
        maia_follows: None,
        custom_times: [None; 5],
        ..of_0_2_6.clone()
    };
    let of_0_2_1 = Preferences {
        vintage_module: "auto".into(),
        ..of_0_2_2.clone()
    };
    let of_0_2_0 = Preferences {
        screen_off: default.screen_off,
        ..of_0_2_1.clone()
    };
    assert_eq!(settings(released!("settings-0.2.0")), of_0_2_0);
    assert_eq!(settings(released!("settings-0.2.1")), of_0_2_1);
    assert_eq!(settings(released!("settings-0.2.2")), of_0_2_2);
    assert_eq!(settings(released!("settings-0.2.6")), of_0_2_6);
    assert_eq!(settings(released!("settings-0.3.1")), chosen());

    let escaped = Preferences {
        book: Some(r#"My "best" book.bin"#.into()),
        computer: Some(("b1d9e0f2".into(), r#"L'atelier \ "é""#.into())),
        ..default
    };
    assert_eq!(settings(released!("settings-escaped-0.2.9")), escaped);
    assert_eq!(settings(released!("settings-escaped-0.3.1")), escaped);
}

/// The player's rating after three games.
fn rated() -> Estimate {
    let mut estimate = Estimate::default();
    for (rating, score) in [(1400, 1.0), (1600, 0.0), (1500, 0.5)] {
        estimate.count(&estimate::Result {
            opponent: format!("Maia {rating}"),
            rating,
            deviation: estimate::MAIA_DEVIATION,
            score,
        });
    }
    estimate
}

#[test]
fn ratings_are_read() {
    assert_eq!(rating(released!("rating-new-0.2.6")), Estimate::default());
    assert_eq!(rating(released!("rating-0.2.6")), rated());
}

fn solved() -> puzzle::Progress {
    let mut progress = puzzle::Progress::new(1500);
    progress.score("00008", 1500, true);
    progress.score("0000D", 1600, true);
    progress.score("000Vc", 1700, false);
    progress.score("0009B", 1450, true);
    progress.theme = Some("fork".into());
    progress.level = puzzle::Level::Harder;
    progress.few = true;
    progress
}

#[test]
fn puzzles_are_read() {
    let new = puzzle::Progress::new(1500);
    assert_eq!(puzzles(released!("puzzles-new-0.2.4")), new);
    assert_eq!(puzzles(released!("puzzles-new-0.2.8")), new);
    let mut before_the_history = solved();
    before_the_history.history.clear();
    assert_eq!(puzzles(released!("puzzles-0.2.4")), before_the_history);
    assert_eq!(puzzles(released!("puzzles-0.2.8")), solved());
}

/// Some lines of a file, another file's other side; and a book.
fn trained() -> (repertoire::Progress, repertoire::Progress) {
    const GAME: &[u8] =
        b"1. e4 e5 (1... c5 2. Nf3 d6 3. d4) 2. Nf3 Nc6 (2... d6 3. d4) 3. Bc4 Bc5 \
        (3... Nf6 4. d3) 4. c3 *";
    let tree = repertoire::Tree::read(GAME).expect("read");
    let file = "Italian [C50] é.pgn";
    let mut of_files = repertoire::Progress::default();
    of_files.source = Some(repertoire::Source::File(file.into()));
    of_files.shown = true;
    let lines = of_files.opened(file, &tree);
    of_files.score(file, lines[0], true, &lines);
    of_files.score(file, lines[1], false, &lines);
    of_files.seen(file, lines[2], &lines);
    of_files.opened("Other.pgn", &tree);
    of_files.set_side(Color::Black, Some(&tree));
    let mut of_a_book = repertoire::Progress::default();
    of_a_book.source = Some(repertoire::Source::Book("h-varied.bin".into()));
    of_a_book.set_side(Color::Black, None);
    (of_files, of_a_book)
}

#[test]
fn openings_are_read() {
    let (of_files, of_a_book) = trained();
    assert_eq!(openings(released!("repertoires-0.2.5")), of_files);
    assert_eq!(openings(released!("repertoires-book-0.2.5")), of_a_book);
    assert_eq!(
        openings(released!("repertoires-new-0.2.5")),
        repertoire::Progress::default()
    );
}

fn game(start: &str, moves: &str) -> Game {
    let mut game = Game::from_position(femtochess_test_support::position(start));
    for uci in moves.split(' ') {
        let uci: UciMove = uci.parse().expect("UCI");
        game.play(uci.to_move(game.current()).expect("legal"));
    }
    game
}

/// A game of a tournament, Gaia's move to make; and one from a position, the board turned.
fn cut() -> [Interrupted; 2] {
    let tournament = game(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        "e2e4 e7e5 g1f3 b8c6 f1c4 g8f6 e1g1",
    );
    let reply: UciMove = "f8c5".parse().expect("UCI");
    let reply = reply.to_move(tournament.current()).expect("legal");
    [
        Interrupted {
            game: tournament,
            human: Color::White,
            orientation: Orientation::WhiteBottom,
            cadence: Cadence::tournament(40, 90, 30, 30),
            mode: Mode::Brain,
            time: ByColor {
                white: Duration::from_millis(5_398_500),
                black: Duration::from_secs(5371),
            },
            moves: ByColor { white: 4, black: 3 },
            engine_move: Some(reply),
            aids: Aids {
                hint: true,
                moved_now: true,
                ..Aids::default()
            },
        },
        Interrupted {
            game: game("4k3/8/8/8/8/8/4P3/4K3 b - - 0 1", "e8d7 e2e4"),
            human: Color::Black,
            orientation: Orientation::BlackBottom,
            cadence: Cadence::Game(TimeControl::fischer(5, 3)),
            mode: Mode::Normal,
            time: ByColor {
                white: Duration::from_secs(290),
                black: Duration::from_secs(301),
            },
            moves: ByColor { white: 1, black: 1 },
            engine_move: None,
            aids: Aids::default(),
        },
    ]
}

fn same_game(read: &Interrupted, expected: &Interrupted) {
    let seen = |i: &Interrupted| {
        (
            i.game.positions().to_vec(),
            i.game.moves().to_vec(),
            (i.human, i.orientation, i.cadence, i.mode),
            (i.time, i.moves, i.engine_move, i.aids),
        )
    };
    assert_eq!(seen(read), seen(expected));
}

#[test]
fn interrupted_games_are_read() {
    let [tournament, set_up] = cut();
    let before_the_aids = Interrupted {
        aids: Aids::default(),
        ..tournament.clone()
    };
    same_game(
        &interrupted(released!("interrupted-0.2.0")),
        &before_the_aids,
    );
    same_game(&interrupted(released!("interrupted-0.2.6")), &tournament);
    same_game(&interrupted(released!("interrupted-set-up-0.2.0")), &set_up);
}

/// What is written is, to the byte, what 0.3.1 writes: it is read by the releases, and passes from
/// one device to another through FemtoChess Web whichever has the newer release.
#[test]
fn the_files_written_are_those_of_the_last_release() {
    assert_eq!(chosen().to_toml(), released!("settings-0.3.1"));
    let default = Preferences::default();
    assert_eq!(default.to_toml(), released!("settings-default-0.3.1"));
    let escaped = released!("settings-escaped-0.3.1");
    assert_eq!(settings(escaped).to_toml(), escaped);
    assert_eq!(rated().to_toml(), released!("rating-0.2.6"));
    assert_eq!(Estimate::default().to_toml(), released!("rating-new-0.2.6"));
    assert_eq!(solved().to_toml(), released!("puzzles-0.2.8"));
    let new = puzzle::Progress::new(1500);
    assert_eq!(new.to_toml(), released!("puzzles-new-0.2.8"));
    let (of_files, of_a_book) = trained();
    assert_eq!(of_files.to_toml(), released!("repertoires-0.2.5"));
    assert_eq!(of_a_book.to_toml(), released!("repertoires-book-0.2.5"));
    let new = repertoire::Progress::default();
    assert_eq!(new.to_toml(), released!("repertoires-new-0.2.5"));
    let [tournament, set_up] = cut();
    assert_eq!(tournament.to_text(), released!("interrupted-0.2.6"));
    assert_eq!(set_up.to_text(), released!("interrupted-set-up-0.2.0"));
}
