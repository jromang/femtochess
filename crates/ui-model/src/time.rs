//! The time on the screens (#170): the top bar's time and date, the clock at rest, and Settings ›
//! Date and time with its time zones and the time set by hand.
//!
//! The application gives the wall clock's time (UTC) at each tick ([`Ui::set_time`]); the screens
//! show it in the player's zone, to the minute, so that the screen is drawn again once a minute.
//! The clock at rest comes after the preferences' minutes without a touch or a piece moved
//! ([`Ui::activity`], [`Ui::rest`]), never in a game in progress; a touch on it only wakes the
//! screen.

use std::time::Duration;

use femtochess_core::commands::Mode;
use femtochess_core::session::{Phase, Session};
use femtochess_core::zones::{self, Region, ZONES, Zone};
use femtochess_platform::{DateTime, KNOWN_FROM, Part, TimeSource};

use crate::settings::{SettingsRow, SettingsScreen, SettingsView};
use crate::{Choice, Command, RowSide, Ui, VintageItem, VintageRow, WifiState, text};

/// A status icon of a top bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Hidden,
    /// Dim: off, or not connected.
    Off,
    On,
}

/// A top bar: the time and the short date (or the name), and the board's, Wi-Fi's and Bluetooth's
/// icons.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusBar {
    /// "FemtoChess", when the time is not shown.
    pub title: String,
    /// "14:32", "2:32 PM", "--:--" while unknown; empty when not shown.
    pub time: String,
    /// "Wed 16 Dec".
    pub date: String,
    pub board: Light,
    pub wifi: Light,
    pub bluetooth: Light,
}

/// The clock at rest: the time in large type, the date, the board's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestView {
    /// The icons only.
    pub bar: StatusBar,
    /// "14:32", or "--:--".
    pub time: String,
    /// "PM", on 12 hours.
    pub suffix: String,
    /// "Wednesday 16 December", or that the time is not set.
    pub date: String,
    pub known: bool,
    /// "Board ready · Maia 1500 · 15+10".
    pub status: String,
    pub hint: String,
    /// The way to set the time by hand, while it is unknown.
    pub set_by_hand: Option<String>,
}

/// The time zones of a region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeZoneView {
    pub title: String,
    pub tabs: Vec<Choice>,
    /// Its cities, with their offset and the time they would give.
    pub items: Vec<VintageItem>,
    /// The chosen zone's place in the list, when it is in this region: the list shows it.
    pub chosen: Option<usize>,
}

/// Setting the time by hand: the date and time as they will be set, the field that − and +
/// change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetTimeView {
    pub title: String,
    /// "14:32".
    pub time: String,
    /// "Wednesday 16 December 2026".
    pub date: String,
    /// Hour, minute, day, month, year.
    pub fields: Vec<Choice>,
    /// The chosen field's value: "14", "Dec".
    pub value: String,
    pub save: String,
}

/// A field of the time set by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeField {
    Hour,
    Minute,
    Day,
    Month,
    Year,
}

impl TimeField {
    /// In the order of the screen's buttons.
    pub const ALL: [TimeField; 5] = [
        TimeField::Hour,
        TimeField::Minute,
        TimeField::Day,
        TimeField::Month,
        TimeField::Year,
    ];
}

/// The years the time can be set to by hand.
const YEARS: std::ops::RangeInclusive<i32> = 2026..=2099;

/// The time being set by hand: a local date and time, the field changed, and the settings
/// screen to come back to.
#[derive(Clone, Debug)]
pub(crate) struct TimeDraft {
    local: DateTime,
    field: TimeField,
    back: Option<SettingsScreen>,
}

impl TimeDraft {
    /// From the local time now, else from noon on the first day of 2026; seconds at zero.
    fn new(now: Option<DateTime>, back: Option<SettingsScreen>) -> TimeDraft {
        let local = now.map_or(
            DateTime {
                year: *YEARS.start(),
                month: 1,
                day: 1,
                hour: 12,
                minute: 0,
                second: 0,
            },
            |t| DateTime {
                second: 0,
                year: t.year.clamp(*YEARS.start(), *YEARS.end()),
                ..t
            },
        );
        TimeDraft {
            local,
            field: TimeField::Hour,
            back,
        }
    }

    /// The chosen field one more or one less, round its range (the year within [`YEARS`]); the day
    /// kept within its month.
    fn step(&mut self, up: bool) {
        let t = &mut self.local;
        let turn = |value: u8, low: u8, high: u8| -> u8 {
            match (up, value) {
                (true, v) if v >= high => low,
                (true, v) => v + 1,
                (false, v) if v <= low => high,
                (false, v) => v - 1,
            }
        };
        match self.field {
            TimeField::Hour => t.hour = turn(t.hour, 0, 23),
            TimeField::Minute => t.minute = turn(t.minute, 0, 59),
            TimeField::Day => t.day = turn(t.day, 1, month_days(t.year, t.month)),
            TimeField::Month => t.month = turn(t.month, 1, 12),
            TimeField::Year => {
                t.year =
                    if up { t.year + 1 } else { t.year - 1 }.clamp(*YEARS.start(), *YEARS.end());
            }
        }
        t.day = t.day.min(month_days(t.year, t.month));
    }
}

fn month_days(year: i32, month: u8) -> u8 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The wall clock as the screens know it, and the clock at rest.
#[derive(Clone, Debug, Default)]
pub(crate) struct TimeState {
    /// UTC, when known.
    utc: Option<u64>,
    source: Option<TimeSource>,
    pub(crate) draft: Option<TimeDraft>,
    /// The clock at rest is on the screen.
    resting: bool,
    screen_off: bool,
    /// The last touch or piece moved.
    active_at: Duration,
    /// The host's delay before the clock at rest, over the preferences' (the scripted runs').
    rest_after: Option<Duration>,
}

impl Ui {
    /// The wall clock's time (UTC) and where it came from, at each tick: `None` while unknown.
    pub fn set_time(&mut self, utc: Option<u64>, source: Option<TimeSource>) {
        let utc = utc.filter(|&s| s >= KNOWN_FROM);
        self.time.utc = utc;
        self.time.source = source.filter(|_| utc.is_some());
    }

    /// The player's zone: the preferences', else the default's.
    pub fn zone(&self) -> &'static Zone {
        zones::named(&self.prefs.time_zone)
    }

    /// The local date and time now, when the time is known.
    pub fn local_now(&self) -> Option<DateTime> {
        self.time.utc.map(|utc| self.zone().local(utc))
    }

    /// The time written on 12 hours.
    fn twelve(&self) -> bool {
        self.prefs.time_format.twelve_hour(&self.prefs.language)
    }

    /// The host's delay before the clock at rest, over the preferences' (none: theirs).
    pub fn set_rest_after(&mut self, delay: Option<Duration>) {
        self.time.rest_after = delay;
    }

    /// A touch on the screen, or a piece moved, at `now`: the clock at rest goes, and comes back
    /// after the delay.
    pub fn activity(&mut self, now: Duration) {
        self.time.active_at = now;
        self.time.resting = false;
        self.time.screen_off = false;
    }

    /// The backlight and the simulator's display should be dark.
    pub fn screen_off(&self) -> bool {
        self.time.screen_off
    }

    /// The clock at rest is on the screen.
    pub fn resting(&self) -> bool {
        self.time.resting
    }

    /// Time passes: the clock at rest comes after the delay without a touch or a move, when it
    /// may; it goes when it may no longer (a game started from the board, a phone app).
    pub fn rest(&mut self, session: &Session, now: Duration) {
        if !self.may_rest(session) || !self.update_idle() {
            // Start a fresh timeout when a game, analysis or update finishes.
            self.activity(now);
            return;
        }
        let idle = now.saturating_sub(self.time.active_at);
        self.time.screen_off = self
            .prefs
            .screen_off
            .is_some_and(|minutes| idle >= Duration::from_secs(u64::from(minutes) * 60));
        // Keep the underlying screen intact if the backlight went off before the clock.
        if self.time.screen_off {
            return;
        }
        let delay = self.time.rest_after.or_else(|| {
            self.prefs
                .clock_at_rest
                .map(|m| Duration::from_secs(u64::from(m) * 60))
        });
        if let Some(delay) = delay
            && idle >= delay
        {
            // It wakes to Home (#176).
            if !self.time.resting {
                self.enter_home(session);
            }
            self.time.resting = true;
        }
    }

    /// The clock at rest may show: not in a game in progress ([`Ui::game_in_progress`]), nor
    /// over Gaia's analysis of moves played (out of Home) or Home's analysis for once (it goes
    /// back to Home's mode only through Home), nor while a phone app uses the board, Lichess's
    /// screens or the network's set-up are open.
    fn may_rest(&self, session: &Session) -> bool {
        let analysing = self.analysing_once
            || (session.watching()
                && session.mode() == Mode::Analysis
                && session.game().ply_count() > 0
                && !self.at_home(session));
        !self.game_in_progress(session)
            && !analysing
            && !self.puzzle_on_board()
            && !self.opening_on_board()
            && self.phone.is_none()
            && self.lichess_screen.is_none()
            && self.pairing.is_none()
            && !matches!(self.wifi, WifiState::SettingUp(_))
    }

    /// The top bar: on Home the time and the date, when the preferences show them; the board's,
    /// Wi-Fi's and Bluetooth's icons.
    pub(crate) fn status_bar(&self, session: &Session) -> StatusBar {
        let lang = self.language();
        let (title, time, date) = if self.prefs.time_in_bar {
            match self.local_now() {
                Some(local) => (
                    String::new(),
                    self.clock_text(&local),
                    text::short_date(lang, &local),
                ),
                None => (String::new(), text::UNKNOWN_TIME.to_string(), String::new()),
            }
        } else {
            (text::NAME.to_string(), String::new(), String::new())
        };
        let has = |part| self.capabilities.has(part);
        StatusBar {
            title,
            time,
            date,
            board: match (has(Part::Eboard), session.board_lost()) {
                (false, _) => Light::Hidden,
                (true, true) => Light::Off,
                (true, false) => Light::On,
            },
            wifi: if has(Part::Wifi) && self.online() {
                Light::On
            } else {
                Light::Off
            },
            bluetooth: match (has(Part::Ble), self.phone.is_some()) {
                (false, _) => Light::Hidden,
                (true, true) => Light::On,
                (true, false) => Light::Off,
            },
        }
    }

    /// The clock at rest, `opponent` the engine's name.
    pub(crate) fn rest_view(&self, session: &Session, opponent: &str) -> RestView {
        let lang = self.language();
        let bar = StatusBar {
            title: String::new(),
            time: String::new(),
            date: String::new(),
            bluetooth: Light::Hidden,
            ..self.status_bar(session)
        };
        let status = if session.board_lost() {
            text::board_disconnected(lang)
        } else {
            match session.phase() {
                Phase::WaitingForStart => text::set_up_title(lang),
                Phase::Over(end) => text::game_end(lang, end, session.human()),
                _ if session.corrections().is_some() => text::fix_the_board(lang),
                _ => text::board_ready(lang, opponent, &session.settings().cadence),
            }
        };
        match self.local_now() {
            Some(local) => {
                let (time, suffix) = text::time_of_day(lang, &local, self.twelve());
                RestView {
                    bar,
                    time,
                    suffix,
                    date: text::long_date(lang, &local),
                    known: true,
                    status,
                    hint: text::move_or_touch(lang),
                    set_by_hand: None,
                }
            }
            None => RestView {
                bar,
                time: text::UNKNOWN_TIME.to_string(),
                suffix: String::new(),
                date: text::time_not_set(lang),
                known: false,
                status: String::new(),
                // Without Wi-Fi, only by hand.
                hint: if self.capabilities.has(Part::Wifi) {
                    text::sets_itself(lang)
                } else {
                    String::new()
                },
                set_by_hand: Some(text::set_it_by_hand(lang)),
            },
        }
    }

    /// The settings list's row: "14:32 · Paris".
    pub(crate) fn date_time_summary(&self) -> String {
        let lang = self.language();
        let city = text::city(lang, self.zone());
        match self.local_now() {
            Some(local) => format!("{} · {city}", self.clock_text(&local)),
            None => format!("{} · {city}", text::not_set(lang)),
        }
    }

    /// "14:32", "2:32 PM".
    fn clock_text(&self, local: &DateTime) -> String {
        let lang = self.language();
        let (time, suffix) = text::time_of_day(lang, local, self.twelve());
        if suffix.is_empty() {
            time
        } else {
            format!("{time} {suffix}")
        }
    }

    /// Settings › Date and time.
    pub(crate) fn date_time_view(&self) -> SettingsView {
        let lang = self.language();
        let zone = self.zone();
        let offset = self
            .time
            .utc
            .map_or_else(|| zone.rule().standard, |utc| zone.offset_at(utc));
        let time = match (self.local_now(), self.time.source) {
            (Some(local), Some(TimeSource::Hand)) => {
                format!("{} · {}", self.clock_text(&local), text::set_by_hand(lang))
            }
            (Some(local), _) => {
                format!("{} · {}", self.clock_text(&local), text::from_network(lang))
            }
            (None, _) => format!("{} · {}", text::UNKNOWN_TIME, text::not_set(lang)),
        };
        SettingsView {
            title: text::date_and_time(lang),
            rows: vec![
                SettingsRow::new(
                    text::time_zone(lang),
                    format!("{} · {}", text::city(lang, zone), text::utc_offset(offset)),
                    Command::OpenTimeZones,
                ),
                SettingsRow::new(text::time(lang), time, Command::OpenSetTime),
                SettingsRow::new(
                    text::format_label(lang),
                    text::time_format(lang, self.prefs.time_format),
                    Command::NextTimeFormat,
                ),
                SettingsRow::new(
                    text::clock_at_rest(lang),
                    text::clock_at_rest_after(lang, self.prefs.clock_at_rest),
                    Command::NextClockAtRest,
                ),
                SettingsRow::new(
                    text::in_the_top_bar(lang),
                    if self.prefs.time_in_bar {
                        text::time_and_date(lang)
                    } else {
                        text::bar_off(lang)
                    },
                    Command::ToggleTimeInBar,
                ),
                SettingsRow::new(
                    text::screen_off(lang),
                    text::clock_at_rest_after(lang, self.prefs.screen_off),
                    Command::NextScreenOff,
                ),
            ],
        }
    }

    /// The zones of `region`, from the west, each with its offset and its time now.
    pub(crate) fn time_zone_view(&self, region: Region) -> TimeZoneView {
        let lang = self.language();
        let utc = self.time.utc;
        let offset = |zone: &Zone| utc.map_or_else(|| zone.rule().standard, |t| zone.offset_at(t));
        let mut zones: Vec<(usize, &Zone)> = ZONES
            .iter()
            .enumerate()
            .filter(|(_, z)| z.region == region)
            .collect();
        zones.sort_by_cached_key(|&(_, z)| (offset(z), text::city(lang, z)));
        let chosen = self.zone().name;
        let items = zones
            .iter()
            .map(|&(i, zone)| {
                let offset = offset(zone);
                let detail = match utc {
                    Some(t) => format!(
                        "{} · {}",
                        text::utc_offset(offset),
                        self.clock_text(&zone.local(t))
                    ),
                    None => text::utc_offset(offset),
                };
                let selected = zone.name == chosen;
                VintageItem::Row(VintageRow {
                    name: text::city(lang, zone),
                    detail,
                    elo: String::new(),
                    side: if selected {
                        RowSide::Chosen
                    } else {
                        RowSide::None
                    },
                    selected,
                    missing: false,
                    command: Command::PickTimeZone(i),
                })
            })
            .collect();
        TimeZoneView {
            title: text::time_zone(lang),
            tabs: Region::ALL
                .iter()
                .map(|&r| Choice {
                    label: text::region(lang, r),
                    selected: r == region,
                    enabled: true,
                })
                .collect(),
            items,
            chosen: zones.iter().position(|(_, z)| z.name == chosen),
        }
    }

    /// Setting the time by hand.
    pub(crate) fn set_time_view(&self) -> Option<SetTimeView> {
        let lang = self.language();
        let draft = self.time.draft.as_ref()?;
        let t = &draft.local;
        let value = match draft.field {
            // "2 PM".
            TimeField::Hour if self.twelve() => {
                let (time, suffix) = text::time_of_day(lang, t, true);
                format!("{} {suffix}", time.split(':').next().unwrap_or_default())
            }
            TimeField::Hour => format!("{:02}", t.hour),
            TimeField::Minute => format!("{:02}", t.minute),
            TimeField::Day => t.day.to_string(),
            TimeField::Month => text::month_short(lang, t.month),
            TimeField::Year => t.year.to_string(),
        };
        Some(SetTimeView {
            title: text::set_the_time(lang),
            time: self.clock_text(t),
            date: text::full_date(lang, t),
            fields: TimeField::ALL
                .iter()
                .zip(text::time_fields(lang))
                .map(|(&f, label)| Choice {
                    label,
                    selected: f == draft.field,
                    enabled: true,
                })
                .collect(),
            value,
            save: text::set(lang),
        })
    }

    /// Opens the time set by hand, from the settings screen on show (none: the clock at rest's
    /// button), where it comes back to.
    pub(crate) fn open_set_time(&mut self) {
        let back = self.settings;
        self.time.draft = Some(TimeDraft::new(self.local_now(), back));
        self.settings = Some(SettingsScreen::SetTime);
    }

    pub(crate) fn time_field(&mut self, field: TimeField) {
        if let Some(draft) = self.time.draft.as_mut() {
            draft.field = field;
        }
    }

    pub(crate) fn time_step(&mut self, up: bool) {
        if let Some(draft) = self.time.draft.as_mut() {
            draft.step(up);
        }
    }

    /// The time set by hand: its UTC time, for the wall clock (the screens show it at once), and
    /// back where it was opened.
    pub(crate) fn save_time(&mut self) -> Option<u64> {
        let draft = self.time.draft.take()?;
        self.settings = draft.back;
        let utc = self.zone().to_utc(&draft.local)?;
        self.set_time(Some(utc), Some(TimeSource::Hand));
        Some(utc)
    }

    /// Back from the time set by hand, unchanged: where it was opened.
    pub(crate) fn close_set_time(&mut self) {
        if let Some(draft) = self.time.draft.take() {
            self.settings = draft.back;
        }
    }

    /// A zone of the table chosen: whether the preferences changed.
    pub(crate) fn pick_zone(&mut self, i: usize) -> bool {
        let Some(zone) = ZONES.get(i) else {
            return false;
        };
        self.settings = Some(SettingsScreen::DateTime);
        let changed = self.prefs.time_zone != zone.name;
        self.prefs.time_zone = zone.name.to_string();
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Applied, View, view};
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
        ui.set_rest_after(Some(Duration::from_secs(3)));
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

    /// The time set by hand turns each field round its range, the day within its month.
    #[test]
    fn steps_the_time_set_by_hand() {
        let mut draft = TimeDraft::new(
            Some(DateTime {
                year: 2028,
                month: 1,
                day: 31,
                hour: 23,
                minute: 59,
                second: 30,
            }),
            None,
        );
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
}
