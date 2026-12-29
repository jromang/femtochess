use std::time::Duration;

use super::*;
use crate::clock::TimeControl;
use crate::commands::Mode;
use crate::preferences::game;

#[test]
fn each_book_keeps_its_choices_across_restarts() {
    use crate::books::{BookPlay, Selection};
    let play = BookPlay {
        selection: Selection::Highest,
        minimum: 20.try_into().expect("a percentage"),
        moves: NonZeroU8::new(6),
    };
    let mut prefs = Preferences::default();
    prefs.configure_book(play);
    let first = prefs.book.take();
    prefs.book = Some("other.bin".into());
    assert_eq!(prefs.play_from_book(), BookPlay::default());
    let (mut read, problems) = Preferences::from_toml(&prefs.to_toml());
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(prefs, read);
    read.book = first;
    assert_eq!(read.play_from_book(), play);
    read.configure_book(BookPlay::default());
    assert_eq!(read, Preferences::default());
}

#[test]
fn invalid_book_choices_leave_other_settings_intact() {
    for bad in ["minimum = 101", "moves = 0", "selection = 'random'"] {
        let text = format!("[game]\nbook = 'a.bin'\nbook_play = {{ 'a.bin' = {{ {bad} }} }}");
        let (prefs, problems) = Preferences::from_toml(&text);
        assert!(!problems.is_empty(), "{bad}");
        assert_eq!(prefs.book.as_deref(), Some("a.bin"));
        assert_eq!(prefs.play_from_book(), crate::books::BookPlay::default());
    }
}

/// Whatever a name holds, the file written is read back.
#[test]
fn any_text_survives_the_file() {
    for text in [
        r#"a "quoted" name"#,
        r"back\slash",
        "it's",
        "é ü 象",
        "tab\tline\nend",
        "#",
    ] {
        let prefs = Preferences {
            book: Some(text.into()),
            voice: Some(text.into()),
            computer: Some((text.into(), text.into())),
            language: text.into(),
            ..Preferences::default()
        };
        let (read, problems) = Preferences::from_toml(&prefs.to_toml());
        assert!(problems.is_empty(), "{text:?}: {problems:?}");
        assert_eq!(read, prefs, "{text:?}");
    }
    let prefs = Preferences {
        time_zone: r"Odd\Zone".into(),
        ..Preferences::default()
    };
    let (read, _) = Preferences::from_toml(&prefs.to_toml());
    assert_eq!(read.time_zone, prefs.time_zone);
}

/// A line that is not TOML loses its own setting, not the others.
#[test]
fn an_unreadable_line_costs_no_other_setting() {
    let text = Preferences {
        elo: 1900,
        language: "fr".into(),
        ..Preferences::default()
    }
    .to_toml();
    let book = text
        .lines()
        .position(|l| l.starts_with("book"))
        .expect("book");
    let mut lines: Vec<&str> = text.lines().collect();
    lines[book] = r#"book = "My "best" book.bin""#;
    let (read, problems) = Preferences::from_toml(&lines.join("\n"));
    assert_eq!((read.elo, read.language.as_str()), (1900, "fr"));
    assert_eq!(read.book, Preferences::default().book);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        matches!(problems[0], Problem::Line { line, .. } if line == book + 1),
        "{problems:?}"
    );
    // Not TOML at all: the defaults, and an end.
    let (read, problems) = Preferences::from_toml("\0\0[[[\n===\n\"");
    assert_eq!(read, Preferences::default());
    assert!(!problems.is_empty());
}

#[test]
fn round_trips() {
    let prefs = Preferences {
        opponent: Opponent::HumanLike,
        vintage: "microchess".into(),
        vintage_level: 2,
        vintage_module: "hg170".into(),
        vintage_speed: VintageSpeed::Real,
        vintage_recent: vec!["microchess".into(), "mm4".into(), "rebel5".into()],
        vintage_favourites: vec!["sexpertc".into()],
        elo: 1100,
        color: ColorChoice::Random,
        cadence: Cadence::tournament(40, 90, 30, 30),
        maia_follows: Some(-100),
        custom_times: [
            Some(Cadence::Game(TimeControl::fischer(25, 10))),
            Some(Cadence::tournament(40, 75, 15, 30)),
            Some(Cadence::MoveAverage(Duration::from_secs(45))),
            None,
            Some(Cadence::Nodes(5000)),
        ],
        sound: SoundLevel::All,
        voice: Some("fr-f".into()),
        speak: Speak::Both,
        voice_commands: VoiceCommands::Off,
        language: "fr".into(),
        book: Some("performance.bin".into()),
        book_play: std::collections::BTreeMap::new(),
        human_time: false,
        online_rated: true,
        ai_level: 6,
        mode: Mode::Kibitz,
        player_elo: Some(1650),
        tutor: TutorLevel::Players,
        computer: Some(("b1d9e".into(), "Study PC".into())),
        time_zone: "America/Santiago".into(),
        clock_at_rest: None,
        screen_off: Some(30),
        battery_idle: Some(15),
        steady_led_in_game: true,
        time_in_bar: false,
        time_format: TimeFormat::H12,
        web_theme: super::super::WebTheme::Slate,
    };
    let (read, problems) = Preferences::from_toml(&prefs.to_toml());
    assert_eq!(read, prefs);
    assert!(problems.is_empty());
}

#[test]
fn a_wrong_value_keeps_only_its_default() {
    let text =
        "[game]\nelo = 9000\ncolor = \"black\"\ntime = \"fast\"\n[sound]\nlevel = \"loud\"\n";
    let (prefs, problems) = Preferences::from_toml(text);
    assert_eq!(prefs.elo, 1500);
    assert_eq!(prefs.color, ColorChoice::Black);
    assert_eq!(prefs.cadence, game(15, 10));
    assert_eq!(prefs.sound, SoundLevel::Essential);
    assert_eq!(problems.len(), 3);

    let (prefs, problems) = Preferences::from_toml("not toml [");
    assert_eq!(prefs, Preferences::default());
    assert_eq!(problems.len(), 1);
}

/// A vintage machine is live by default; a speed the file names, else the default kept and
/// reported. The settings' row turns them in turn, each with its engines' option.
#[test]
fn reads_the_vintage_speed() {
    assert_eq!(Preferences::default().vintage_speed, VintageSpeed::Live);
    let (prefs, problems) = Preferences::from_toml("[game]\nvintage_speed = \"fast\"\n");
    assert_eq!(prefs.vintage_speed, VintageSpeed::Fast);
    assert!(problems.is_empty());
    let (prefs, problems) = Preferences::from_toml("[game]\nvintage_speed = \"slow\"\n");
    assert_eq!(prefs.vintage_speed, VintageSpeed::Live);
    assert_eq!(problems.len(), 1);
    let turns = [VintageSpeed::Real, VintageSpeed::Fast, VintageSpeed::Live];
    let mut speed = VintageSpeed::Live;
    for (next, option) in turns.into_iter().zip(["real", "off", "live"]) {
        speed = speed.next();
        assert_eq!((speed, speed.option()), (next, option));
    }
}

/// The tutor is off by default, as PicoChess's; a level the file names, else the default
/// kept and reported.
#[test]
fn reads_the_tutor_level() {
    assert_eq!(Preferences::default().tutor, TutorLevel::Off);
    let (prefs, problems) = Preferences::from_toml("[game]\ntutor = \"mistakes\"\n");
    assert_eq!((prefs.tutor, problems.len()), (TutorLevel::Mistakes, 0));
    let (prefs, problems) = Preferences::from_toml("[game]\ntutor = \"coach\"\n");
    assert_eq!((prefs.tutor, problems.len()), (TutorLevel::Off, 1));
}

/// The vintage programs' lists keep the programs the catalogue has, each once, the recent
/// ones six at most; a value that is not a list of names is reported.
#[test]
fn reads_the_vintage_lists() {
    let text = "[game]\n\
                vintage_recent = [\"mm4\", \"nonesuch\", \"mm4\", \"rebel5\", \"mm5\", \
                \"supercon\", \"amsterd\", \"roma16\", \"dallas16\"]\n\
                vintage_favourites = \"mm4\"\n";
    let (prefs, problems) = Preferences::from_toml(text);
    assert_eq!(
        prefs.vintage_recent,
        ["mm4", "rebel5", "mm5", "supercon", "amsterd", "roma16"]
    );
    assert!(prefs.vintage_favourites.is_empty());
    assert_eq!(problems.len(), 1, "{problems:?}");
}

/// The device's time: Europe/Paris, the clock at rest after 2 minutes, the time in the top bar,
/// as the language writes it, by default; each value as read, a zone the device does not
/// offer kept (and reported), a wrong value reported with its default kept.
#[test]
fn reads_the_time_settings() {
    let prefs = Preferences::default();
    assert_eq!(
        (
            prefs.time_zone.as_str(),
            prefs.clock_at_rest,
            prefs.time_in_bar,
            prefs.time_format
        ),
        ("Europe/Paris", Some(2), true, TimeFormat::Auto)
    );
    let text = "[device]\ntime_zone = \"Asia/Kolkata\"\nclock_at_rest = \"never\"\n\
                time_in_bar = false\ntime_format = 12\n";
    let (prefs, problems) = Preferences::from_toml(text);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        (
            prefs.time_zone.as_str(),
            prefs.clock_at_rest,
            prefs.time_in_bar,
            prefs.time_format
        ),
        ("Asia/Kolkata", None, false, TimeFormat::H12)
    );
    assert_eq!(Preferences::from_toml(&prefs.to_toml()).0, prefs);

    // A zone another device may offer: kept as read, and said.
    let (prefs, problems) =
        Preferences::from_toml("[device]\ntime_zone = \"America/Bogota_Nuevo\"\n");
    assert_eq!(prefs.time_zone, "America/Bogota_Nuevo");
    assert_eq!(problems.len(), 1);
    assert!(
        prefs
            .to_toml()
            .contains("time_zone = \"America/Bogota_Nuevo\"")
    );

    let text = "[device]\ntime_zone = \"\"\nclock_at_rest = 0\ntime_in_bar = \"yes\"\n\
                time_format = \"13\"\n";
    let (prefs, problems) = Preferences::from_toml(text);
    assert_eq!(problems.len(), 4, "{problems:?}");
    assert_eq!(prefs, Preferences::default());
    let (prefs, _) = Preferences::from_toml("[device]\nclock_at_rest = 10\n");
    assert_eq!(prefs.clock_at_rest, Some(10));
}

#[test]
fn idle_shutdown_is_opt_in_and_only_accepts_the_offered_delays() {
    let mut prefs = Preferences::default();
    assert_eq!(prefs.battery_idle, None);
    for delay in [Some(15), Some(30), Some(60), None] {
        prefs.next_battery_idle();
        let (saved, problems) = Preferences::from_toml(&prefs.to_toml());
        assert!(problems.is_empty());
        assert_eq!(saved.battery_idle, delay);
    }
    let (saved, problems) = Preferences::from_toml("[device]\nbattery_idle = 1");
    assert_eq!(saved.battery_idle, None);
    assert_eq!(problems.len(), 1);
}

#[test]
fn screen_off_delay() {
    let mut prefs = Preferences::default();
    for delay in [10, 15, 30, 60, 0, 1, 2, 5, 10] {
        assert_eq!(prefs.screen_off.unwrap_or_default(), delay);
        let (parsed, _) = Preferences::from_toml(&prefs.to_toml());
        assert_eq!(parsed.screen_off, prefs.screen_off);
        prefs.next_screen_off();
    }
    for invalid in ["0", "61", "true"] {
        let (parsed, warnings) =
            Preferences::from_toml(&format!("[device]\nscreen_off = {invalid}"));
        assert_eq!(parsed.screen_off, Some(10));
        assert!(!warnings.is_empty());
    }
}
