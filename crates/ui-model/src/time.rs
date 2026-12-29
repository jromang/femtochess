//! The time on the screens (#170): the top bar's time and date, the clock at rest, and Settings ›
//! Date and time with its time zones and the time set by hand.
//!
//! The application gives the wall clock's time (UTC) at each tick ([`Ui::set_time`]); the screens
//! show it in the player's zone, to the minute. Slint blinks the colon between minute changes.
//! The clock at rest comes after the preferences' minutes without a touch or a piece moved
//! ([`Ui::activity`], [`Ui::rest`]), never in a game in progress; a touch on it only wakes the
//! screen.

use std::time::Duration;

use femtochess_core::commands::Mode;
use femtochess_core::session::{Phase, Session};
use femtochess_core::zones::{self, Region, ZONES, Zone};
use femtochess_platform::{DateTime, KNOWN_FROM, Part, TimeSource};

use crate::command::SetTimeCommand;
use crate::navigation::{Cover, Touch};
use crate::settings::{SettingsPage, SettingsRow, SettingsView};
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

/// The time being set by hand: a local date and time, and the field changed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TimeDraft {
    local: DateTime,
    field: TimeField,
}

impl TimeDraft {
    /// From the local time now, else from noon on the first day of 2026; seconds at zero.
    fn new(now: Option<DateTime>) -> TimeDraft {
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
    /// The backlight is off.
    screen_off: bool,
    /// The last touch or piece moved.
    active_at: Duration,
    last_input: Duration,
    /// The host's delay before the clock at rest, over the preferences' (the scripted runs').
    pub(crate) rest_after: Option<Duration>,
}

impl Ui {
    /// The wall clock's time (UTC) and where it came from, at each tick: `None` while unknown.
    pub(crate) fn set_time(&mut self, utc: Option<u64>, source: Option<TimeSource>) {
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

    /// A touch on the screen, or a piece moved, at `now`: the clock at rest goes, and comes back
    /// after the delay.
    pub(crate) fn activity(&mut self, now: Duration) {
        self.time.last_input = now;
        self.reset_rest(now);
    }

    pub fn dimmed(&self, now: Duration) -> bool {
        self.battery.discharge().is_some()
            && now.saturating_sub(self.time.last_input) >= Duration::from_secs(60)
    }

    pub fn battery_idle_due(&self, session: &Session, now: Duration) -> bool {
        self.battery.discharge().is_some()
            && self.prefs.battery_idle.is_some_and(|minutes| {
                now.saturating_sub(self.time.active_at)
                    >= Duration::from_secs(u64::from(minutes) * 60)
            })
            && self.may_rest(session)
            && self.update_idle()
    }

    fn reset_rest(&mut self, now: Duration) {
        self.time.active_at = now;
        self.time.screen_off = false;
        if self.cover == Cover::Rest {
            self.cover = Cover::Nothing;
        }
    }

    /// The backlight and the simulator's display should be dark.
    pub fn screen_off(&self) -> bool {
        self.time.screen_off
    }

    /// The clock at rest is on the screen.
    pub fn resting(&self) -> bool {
        self.cover == Cover::Rest
    }

    /// Time passes: the clock at rest comes after the delay without a touch or a move, when it
    /// may; it goes when it may no longer (a game started from the board, a phone app).
    pub(crate) fn rest(&mut self, session: &Session, now: Duration) {
        if !self.may_rest(session) || !self.update_idle() {
            // Start a fresh timeout when a game, analysis or update finishes.
            self.reset_rest(now);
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
            if !self.resting() {
                self.enter_home(session);
            }
            self.cover = Cover::Rest;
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
            && !self.phone_mode()
            && self.stack.lichess.is_none()
            && self.computers.pairing.is_none()
            && !matches!(self.network.wifi, WifiState::SettingUp(_))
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
            bluetooth: match (has(Part::Ble), self.phone_mode()) {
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
        let of_region = ZONES.iter().enumerate().filter(|(_, z)| z.region == region);
        let mut zones: Vec<(i32, String, usize, &Zone)> = of_region
            .map(|(i, zone)| (offset(zone), text::city(lang, zone), i, zone))
            .collect();
        zones.sort_by(|(at, city, ..), (other, name, ..)| (at, city).cmp(&(other, name)));
        let chosen = self.zone().name;
        let shown = zones.iter().position(|(.., zone)| zone.name == chosen);
        let items = zones
            .into_iter()
            .map(|(offset, city, i, zone)| {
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
                    name: city,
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
            chosen: shown,
        }
    }

    /// Setting the time by hand.
    pub(crate) fn set_time_view(&self, draft: &TimeDraft) -> SetTimeView {
        let lang = self.language();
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
        SetTimeView {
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
        }
    }

    /// The time set by hand, from the settings' page on show (none: the clock at rest's button),
    /// where it comes back to.
    pub(crate) fn set_time_page(&self) -> SettingsPage {
        let from = match &self.stack.settings {
            Some(SettingsPage::SetTime { from, .. }) => from.clone(),
            page => page.clone().map(Box::new),
        };
        SettingsPage::SetTime {
            draft: TimeDraft::new(self.local_now()),
            from,
        }
    }

    pub(crate) fn set_time_command(&mut self, command: SetTimeCommand, touch: &mut Touch<'_>) {
        let Some(SettingsPage::SetTime { draft, from }) = &mut self.stack.settings else {
            return;
        };
        match command {
            SetTimeCommand::TimeField(field) => draft.field = field,
            SetTimeCommand::TimeDown => draft.step(false),
            SetTimeCommand::TimeUp => draft.step(true),
            // For the wall clock; the screens show it at once.
            SetTimeCommand::SaveTime => {
                let local = draft.local;
                self.stack.settings = from.take().map(|page| *page);
                let utc = self.zone().to_utc(&local);
                if utc.is_some() {
                    self.set_time(utc, Some(TimeSource::Hand));
                }
                touch.applied.set_clock = utc;
            }
        }
    }

    /// A zone of the table chosen: whether the preferences changed.
    pub(crate) fn pick_zone(&mut self, i: usize) -> bool {
        let Some(zone) = ZONES.get(i) else {
            return false;
        };
        // Chosen on its page: back to Date and time. A browser's choice leaves the screen.
        if let Some(SettingsPage::TimeZones(_)) = self.stack.settings {
            self.stack.settings = Some(SettingsPage::DateTime);
        }
        let changed = self.prefs.time_zone != zone.name;
        self.prefs.time_zone = zone.name.to_string();
        changed
    }
}

#[cfg(test)]
mod tests;
