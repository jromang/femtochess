use super::*;
use crate::{Applied, Found, View, view};
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::preferences::{Opponent, Preferences, TimeFormat};
use femtochess_core::session::Settings;
use femtochess_core::shakmaty::{Board, Square};

const EN: crate::Language = crate::Language::En;

/// 2026-12-16 13:32 UTC: 14:32 in Paris, a Wednesday.
const NOON: u64 = 1_797_427_920;

/// `NOON` in Paris.
fn wednesday() -> DateTime {
    DateTime {
        year: 2026,
        month: 12,
        day: 16,
        hour: 14,
        minute: 32,
        second: 0,
    }
}

/// A zone's city, by the zone's name.
fn city(name: &str) -> String {
    let zone = ZONES.iter().find(|z| z.name == name).expect("a zone");
    text::city(EN, zone)
}

fn ui() -> (Session, Ui) {
    let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    ui.set_time(Some(NOON), Some(TimeSource::Network));
    (Session::new(Settings::default()), ui)
}

fn at(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn settings(ui: &Ui, s: &Session) -> SettingsView {
    match view(s, ui, "Maia 1500", Duration::ZERO) {
        View::Settings(v) => v,
        other => panic!("not the settings: {other:?}"),
    }
}

/// Home's top bar: the time and the short date, "--:--" while unknown, the name when the time
/// is off; the icons as the device is.
#[test]
fn the_top_bar_shows_the_time_and_the_date() {
    let (s, mut ui) = ui();
    let View::Home(home) = view(&s, &ui, "Maia 1500", Duration::ZERO) else {
        panic!("Home")
    };
    assert_eq!(
        (
            home.bar.title.as_str(),
            home.bar.time.as_str(),
            home.bar.date.as_str()
        ),
        ("", "14:32", text::short_date(EN, &wednesday()).as_str())
    );
    assert_eq!(
        (home.bar.board, home.bar.wifi, home.bar.bluetooth),
        (Light::On, Light::Off, Light::Off)
    );
    ui.set_time(None, None);
    let View::Home(home) = view(&s, &ui, "Maia 1500", Duration::ZERO) else {
        panic!("Home")
    };
    assert_eq!(
        (home.bar.time.as_str(), home.bar.date.as_str()),
        ("--:--", "")
    );
    // A clock never set says 1970: unknown.
    ui.set_time(Some(3600), Some(TimeSource::Network));
    assert_eq!(ui.local_now(), None);
    ui.prefs.time_in_bar = false;
    let View::Home(home) = view(&s, &ui, "Maia 1500", Duration::ZERO) else {
        panic!("Home")
    };
    assert_eq!(
        (home.bar.title.as_str(), home.bar.time.as_str()),
        ("FemtoChess", "")
    );
    // On 12 hours.
    ui.prefs.time_in_bar = true;
    ui.prefs.time_format = TimeFormat::H12;
    ui.set_time(Some(NOON), Some(TimeSource::Network));
    let View::Home(home) = view(&s, &ui, "Maia 1500", Duration::ZERO) else {
        panic!("Home")
    };
    let (hour, afternoon) = text::time_of_day(EN, &wednesday(), true);
    assert_eq!(home.bar.time, format!("{hour} {afternoon}"));
    assert!(home.bar.time.starts_with("2:32"));
}

/// After the delay without a touch or a move, out of a game, the clock at rest: the time,
/// the date, the board's state. A touch or a move wakes it; a move played (a game in progress)
/// keeps it away; never, when the preferences say so.
#[test]
fn the_clock_at_rest_comes_out_of_a_game() {
    let (mut s, mut ui) = ui();
    let start = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    s.on_board(&start, Duration::ZERO);
    assert_eq!(s.phase(), Phase::HumanToMove);
    ui.activity(at(0));
    ui.rest(&s, at(119));
    assert!(!ui.resting());
    ui.rest(&s, at(120));
    assert!(ui.resting());
    let View::Rest(rest) = view(&s, &ui, "Maia 1500", at(120)) else {
        panic!("the clock at rest")
    };
    assert_eq!(
        (rest.time.as_str(), rest.date, rest.status, rest.hint),
        (
            "14:32",
            text::long_date(EN, &wednesday()),
            text::board_ready(EN, "Maia 1500", &ui.prefs.cadence),
            text::move_or_touch(EN)
        )
    );
    assert_eq!(rest.set_by_hand, None);
    assert_eq!(rest.bar.bluetooth, Light::Hidden);

    // A touch wakes it to Home (the touch itself does nothing else).
    let applied: Applied = ui.apply(&mut s, Command::Wake, at(121));
    assert!(applied.effects.is_empty() && !applied.preferences_changed);
    ui.activity(at(121));
    assert!(!ui.resting());
    assert!(matches!(view(&s, &ui, "Maia 1500", at(121)), View::Home(_)));

    // A move played: a game in progress, no clock at rest.
    let mut board = Board::new();
    if let Some(pawn) = board.remove_piece_at(Square::E2) {
        board.set_piece_at(Square::E4, pawn);
    }
    s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), at(122));
    ui.activity(at(122));
    assert!(s.game_in_progress().is_some());
    ui.rest(&s, at(1000));
    assert!(!ui.resting() && !ui.screen_off());

    // Never.
    let (s, mut ui) = self::ui();
    ui.prefs.clock_at_rest = None;
    ui.prefs.screen_off = None;
    ui.rest(&s, at(100_000));
    assert!(!ui.resting());
    // The host's delay, over the preferences'.
    ui.found(Found::RestAfter(Some(Duration::from_secs(3))));
    ui.rest(&s, at(100_000));
    assert!(ui.resting());
}

#[test]
fn screen_off_is_independent_of_the_clock() {
    let (mut s, mut ui) = ui();
    ui.rest(&s, at(599));
    assert!(ui.resting() && !ui.screen_off());
    ui.rest(&s, at(600));
    assert!(ui.screen_off());
    ui.activity(at(601));
    assert!(!ui.resting() && !ui.screen_off());
    ui.prefs.clock_at_rest = None;
    ui.rest(&s, at(1200));
    assert!(!ui.screen_off());
    ui.rest(&s, at(1201));
    assert!(ui.screen_off() && !ui.resting());
    ui.on_update(femtochess_update::State::Checking, at(1202));
    ui.rest(&s, at(1202));
    assert!(!ui.screen_off());
    ui.on_update(femtochess_update::State::Idle, at(1203));
    ui.rest(&s, at(1203));
    assert!(!ui.screen_off());
    ui.prefs.screen_off = None;
    ui.rest(&s, at(5000));
    assert!(!ui.screen_off());
    assert!(
        ui.apply(&mut s, Command::NextScreenOff, at(5001))
            .preferences_changed
    );
    assert_eq!(ui.prefs.screen_off, Some(1));
}

/// The time unknown: "--:--", that it is not set, how it sets itself, and the way to set it
/// by hand, which opens over the clock at rest and comes back to the screen it covered.
#[test]
fn the_clock_at_rest_without_a_time() {
    let (mut s, mut ui) = ui();
    ui.set_time(None, None);
    ui.rest(&s, at(120));
    let View::Rest(rest) = view(&s, &ui, "Maia 1500", at(120)) else {
        panic!("the clock at rest")
    };
    assert_eq!(
        (rest.time.as_str(), rest.date, rest.hint, rest.known),
        (
            "--:--",
            text::time_not_set(EN),
            text::sets_itself(EN),
            false
        )
    );
    assert_eq!(rest.set_by_hand, Some(text::set_it_by_hand(EN)));
    assert_eq!(rest.status, "");

    ui.activity(at(121));
    ui.apply(&mut s, Command::OpenSetTime, at(121));
    let View::SetTime(set) = view(&s, &ui, "Maia 1500", at(121)) else {
        panic!("the time set by hand")
    };
    let new_year = DateTime {
        month: 1,
        day: 1,
        ..wednesday()
    };
    assert_eq!(
        (set.time.as_str(), set.date, set.value.as_str()),
        ("12:00", text::full_date(EN, &new_year), "12")
    );
    // 14:32 on Wednesday 16 December 2026.
    let steps = [
        (TimeField::Hour, 2, true),
        (TimeField::Minute, 32, true),
        (TimeField::Day, 15, true),
        (TimeField::Month, 1, false),
    ];
    for (field, times, up) in steps {
        ui.apply(&mut s, Command::TimeField(field), at(122));
        for _ in 0..times {
            ui.apply(
                &mut s,
                if up {
                    Command::TimeUp
                } else {
                    Command::TimeDown
                },
                at(122),
            );
        }
    }
    let View::SetTime(set) = view(&s, &ui, "Maia 1500", at(122)) else {
        panic!("the time set by hand")
    };
    assert_eq!(
        (set.time.as_str(), set.date, set.value),
        (
            "14:32",
            text::full_date(EN, &wednesday()),
            text::month_short(EN, 12)
        )
    );
    assert!(set.fields[3].selected);
    let applied = ui.apply(&mut s, Command::SaveTime, at(123));
    assert_eq!(applied.set_clock, Some(NOON));
    assert_eq!(ui.time.source, Some(TimeSource::Hand));
    // Back to the screen it covered: Home.
    assert!(matches!(view(&s, &ui, "Maia 1500", at(123)), View::Home(_)));
}

/// Settings › Date and time: its rows, each changing its preference in turn.
#[test]
fn the_date_and_time_settings() {
    let (mut s, mut ui) = ui();
    let t = Duration::ZERO;
    ui.apply(&mut s, Command::OpenSettings, t);
    let list = settings(&ui, &s);
    let row = list
        .rows
        .iter()
        .find(|r| r.command == Command::OpenDateTime)
        .expect("the row");
    assert_eq!(row.value, format!("14:32 · {}", city("Europe/Paris")));
    ui.apply(&mut s, row.command, t);
    let page = settings(&ui, &s);
    assert_eq!(page.title, text::date_and_time(EN));
    let format = |format| text::time_format(EN, format);
    let after = |minutes| text::clock_at_rest_after(EN, minutes);
    let values: Vec<(Command, String)> = page
        .rows
        .into_iter()
        .map(|r| (r.command, r.value))
        .collect();
    assert_eq!(
        values,
        [
            (
                Command::OpenTimeZones,
                format!("{} · UTC+1", city("Europe/Paris"))
            ),
            (
                Command::OpenSetTime,
                format!("14:32 · {}", text::from_network(EN))
            ),
            (Command::NextTimeFormat, format(TimeFormat::Auto)),
            (Command::NextClockAtRest, after(Some(2))),
            (Command::ToggleTimeInBar, text::time_and_date(EN)),
            (Command::NextScreenOff, after(Some(10))),
        ]
    );
    for (row, values) in [
        (
            2,
            [TimeFormat::H24, TimeFormat::H12, TimeFormat::Auto].map(format),
        ),
        (3, [Some(5), None, Some(1)].map(after)),
        (
            4,
            [
                text::bar_off(EN),
                text::time_and_date(EN),
                text::bar_off(EN),
            ],
        ),
    ] {
        for value in values {
            let command = settings(&ui, &s).rows[row].command;
            assert!(ui.apply(&mut s, command, t).preferences_changed);
            assert_eq!(settings(&ui, &s).rows[row].value, value);
        }
    }
    // The time set by hand says so.
    ui.set_time(Some(NOON), Some(TimeSource::Hand));
    assert_eq!(
        settings(&ui, &s).rows[1].value,
        format!("14:32 · {}", text::set_by_hand(EN))
    );
    // Back: the settings list.
    ui.apply(&mut s, Command::CloseSettings, t);
    assert_eq!(settings(&ui, &s).title, text::settings(EN));
}

/// The zones by region, from the west, each with its offset and its time; the chosen one
/// ticked and shown; another chosen, the preferences change and Date and time shows it.
#[test]
fn the_time_zones() {
    let (mut s, mut ui) = ui();
    let t = Duration::ZERO;
    ui.apply(&mut s, Command::OpenSettings, t);
    ui.apply(&mut s, Command::OpenDateTime, t);
    ui.apply(&mut s, Command::OpenTimeZones, t);
    let View::TimeZones(europe) = view(&s, &ui, "Maia 1500", t) else {
        panic!("the time zones")
    };
    let tabs: Vec<(String, bool)> = europe
        .tabs
        .into_iter()
        .map(|c| (c.label, c.selected))
        .collect();
    let expected = Region::ALL.map(|r| (text::region(EN, r), r == Region::Europe));
    assert_eq!(tabs, expected);
    let rows: Vec<&VintageRow> = europe
        .items
        .iter()
        .filter_map(|i| match i {
            VintageItem::Row(r) => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(rows[0].name, city("Atlantic/Azores"));
    assert_eq!(rows[0].detail, "UTC−1 · 12:32");
    let paris = europe.chosen.expect("Paris in Europe");
    assert_eq!(rows[paris].name, city("Europe/Paris"));
    assert_eq!(rows[paris].detail, "UTC+1 · 14:32");
    assert_eq!(rows[paris].side, RowSide::Chosen);
    assert_eq!(rows.iter().filter(|r| r.side == RowSide::Chosen).count(), 1);

    ui.apply(&mut s, Command::TimeZoneRegion(Region::Asia), t);
    let View::TimeZones(asia) = view(&s, &ui, "Maia 1500", t) else {
        panic!("the time zones")
    };
    assert_eq!(asia.chosen, None);
    let kolkata = asia
        .items
        .iter()
        .find_map(|i| match i {
            VintageItem::Row(r) if r.name == city("Asia/Kolkata") => Some(r.clone()),
            _ => None,
        })
        .expect("Kolkata");
    assert_eq!(kolkata.detail, "UTC+5:30 · 19:02");
    assert!(ui.apply(&mut s, kolkata.command, t).preferences_changed);
    assert_eq!(ui.preferences().time_zone, "Asia/Kolkata");
    assert_eq!(
        settings(&ui, &s).rows[0].value,
        format!("{} · UTC+5:30", city("Asia/Kolkata"))
    );
    // Back from the zones: Date and time.
    ui.apply(&mut s, Command::OpenTimeZones, t);
    let View::TimeZones(again) = view(&s, &ui, "Maia 1500", t) else {
        panic!("the time zones")
    };
    assert!(again.tabs[2].selected, "on the chosen zone's region");
    ui.apply(&mut s, Command::CloseSettings, t);
    assert_eq!(settings(&ui, &s).title, text::date_and_time(EN));
}

/// A browser chooses the zone wherever the device's screens are: they stay there.
#[test]
fn a_zone_chosen_elsewhere_leaves_the_screen() {
    let (mut s, mut ui) = ui();
    let t = Duration::ZERO;
    let zone = |name| ZONES.iter().position(|z| z.name == name).expect("a zone");
    let paris = Command::PickTimeZone(zone("Europe/Paris"));
    let kolkata = Command::PickTimeZone(zone("Asia/Kolkata"));
    assert!(ui.apply(&mut s, kolkata, t).preferences_changed);
    assert!(matches!(view(&s, &ui, "Maia 1500", t), View::Home(_)));
    for page in [Command::OpenSettings, Command::OpenLanguages] {
        ui.apply(&mut s, page, t);
    }
    let languages = settings(&ui, &s);
    assert!(ui.apply(&mut s, paris, t).preferences_changed);
    assert_eq!(settings(&ui, &s), languages);
    assert_eq!(ui.preferences().time_zone, "Europe/Paris");
}

/// The time set by hand turns each field round its range, the day within its month.
#[test]
fn steps_the_time_set_by_hand() {
    let mut draft = TimeDraft::new(Some(DateTime {
        year: 2028,
        month: 1,
        day: 31,
        hour: 23,
        minute: 59,
        second: 30,
    }));
    assert_eq!(draft.local.second, 0);
    draft.step(true);
    assert_eq!(draft.local.hour, 0);
    draft.field = TimeField::Minute;
    draft.step(true);
    assert_eq!(draft.local.minute, 0);
    draft.field = TimeField::Month;
    draft.step(true);
    // February 2028: 29 days.
    assert_eq!((draft.local.month, draft.local.day), (2, 29));
    draft.field = TimeField::Year;
    draft.step(true);
    assert_eq!((draft.local.year, draft.local.day), (2029, 28));
    draft.field = TimeField::Day;
    draft.step(true);
    assert_eq!(draft.local.day, 1);
    draft.step(false);
    assert_eq!(draft.local.day, 28);
    draft.field = TimeField::Year;
    for _ in 0..10 {
        draft.step(false);
    }
    assert_eq!(draft.local.year, 2026);
}
