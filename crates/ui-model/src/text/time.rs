//! The texts of the date and time: the clock at rest, the time zones, the time set by hand.

use super::{Arg, Language, message, never};

// The date and time (#170).
texts! {
    date_and_time = "date-and-time";
    time_zone = "time-zone";
    time = "time";
    format_label = "format-label";
    clock_at_rest = "clock-at-rest";
    screen_off = "screen-off";
    in_the_top_bar = "in-the-top-bar";
    time_and_date = "time-and-date";
    /// Nothing in the top bar: neither the time nor the date.
    bar_off = "bar-off";
    /// Where the time came from, after it: "14:32 · from the network".
    from_network = "from-network";
    set_by_hand = "set-by-hand";
    not_set = "not-set";
    time_not_set = "time-not-set";
    sets_itself = "sets-itself";
    set_it_by_hand = "set-it-by-hand";
    move_or_touch = "move-or-touch";
    set_the_time = "set-the-time";
    /// Keeps the time set by hand.
    set = "set";
}

/// The time set by hand's fields: hour, minute, day, month, year.
pub fn time_fields(lang: Language) -> [String; 5] {
    [
        message!(lang, "time-field-hour"),
        message!(lang, "time-field-minute"),
        message!(lang, "time-field-day"),
        message!(lang, "time-field-month"),
        message!(lang, "time-field-year"),
    ]
}

pub(super) const WEEKDAYS: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];
pub(super) const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// The day of the week, in full or short: "Wednesday", "Wed".
fn weekday(lang: Language, t: &femtochess_platform::DateTime, short: bool) -> String {
    t.weekday().map_or(String::new(), |d| {
        let day = WEEKDAYS[usize::from(d) % 7];
        lang.text(&if short {
            format!("weekday-short-{day}")
        } else {
            format!("weekday-{day}")
        })
    })
}

fn month(lang: Language, m: u8) -> String {
    lang.text(&format!(
        "month-{}",
        MONTHS[usize::from(m.clamp(1, 12)) - 1]
    ))
}

/// A month, short: "Dec".
pub fn month_short(lang: Language, m: u8) -> String {
    lang.text(&format!(
        "month-short-{}",
        MONTHS[usize::from(m.clamp(1, 12)) - 1]
    ))
}

/// The time: "14:32", or on 12 hours "2:32" and "PM".
pub fn time_of_day(
    lang: Language,
    t: &femtochess_platform::DateTime,
    twelve: bool,
) -> (String, String) {
    if twelve {
        let hour = match t.hour % 12 {
            0 => 12,
            h => h,
        };
        let suffix = if t.hour < 12 {
            message!(lang, "time-am")
        } else {
            message!(lang, "time-pm")
        };
        (format!("{hour}:{:02}", t.minute), suffix)
    } else {
        (format!("{:02}:{:02}", t.hour, t.minute), String::new())
    }
}

/// "Wed 16 Dec".
pub fn short_date(lang: Language, t: &femtochess_platform::DateTime) -> String {
    message!(
        lang,
        "date-short",
        weekday = &weekday(lang, t, true),
        day = day(t),
        month = &month_short(lang, t.month)
    )
}

/// "Wednesday 16 December".
pub fn long_date(lang: Language, t: &femtochess_platform::DateTime) -> String {
    message!(
        lang,
        "date-long",
        weekday = &weekday(lang, t, false),
        day = day(t),
        month = &month(lang, t.month)
    )
}

/// "Wednesday 16 December 2026".
pub fn full_date(lang: Language, t: &femtochess_platform::DateTime) -> String {
    message!(
        lang,
        "date-full",
        weekday = &weekday(lang, t, false),
        day = day(t),
        month = &month(lang, t.month),
        year = t.year
    )
}

/// The day as a count: a language may write the first apart ("1er", "1º").
fn day(t: &femtochess_platform::DateTime) -> Arg<'static> {
    Arg::Count(t.day.into())
}

/// An offset east of UTC, in seconds: "UTC+1", "UTC+5:30", "UTC−3", "UTC+0".
pub fn utc_offset(seconds: i32) -> String {
    let sign = if seconds < 0 { "−" } else { "+" };
    let minutes = seconds.unsigned_abs() / 60;
    match minutes % 60 {
        0 => format!("UTC{sign}{}", minutes / 60),
        m => format!("UTC{sign}{}:{m:02}", minutes / 60),
    }
}

/// The format's row: "24-hour · as the language".
pub fn time_format(lang: Language, format: femtochess_core::preferences::TimeFormat) -> String {
    use femtochess_core::preferences::TimeFormat;
    match format {
        // Every language so far writes 24 hours (#98).
        TimeFormat::Auto => message!(lang, "time-format-auto"),
        TimeFormat::H24 => message!(lang, "time-format-24"),
        TimeFormat::H12 => message!(lang, "time-format-12"),
    }
}

/// The clock at rest's row: "After 2 min · not in a game", "Never".
pub fn clock_at_rest_after(lang: Language, minutes: Option<u8>) -> String {
    match minutes {
        Some(m) => message!(lang, "clock-at-rest-after", minutes = m),
        None => never(lang),
    }
}

/// A region's tab.
pub fn region(lang: Language, region: femtochess_core::zones::Region) -> String {
    use femtochess_core::zones::Region;
    match region {
        Region::Europe => message!(lang, "region-europe"),
        Region::Americas => message!(lang, "region-americas"),
        Region::Asia => message!(lang, "region-asia"),
        Region::Other => message!(lang, "region-other"),
    }
}

/// A time zone's city, as the language names it: "Paris".
pub fn city(lang: Language, zone: &femtochess_core::zones::Zone) -> String {
    lang.text(&city_id(zone))
}

/// The message of a zone's city: "Europe/Paris" is `city-europe-paris`.
pub(super) fn city_id(zone: &femtochess_core::zones::Zone) -> String {
    format!("city-{}", zone.name)
        .chars()
        .map(|c| match c {
            '/' | '_' => '-',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// The clock at rest's line: "Board ready · Maia 1500 · 15+10".
pub fn board_ready(
    lang: Language,
    opponent: &str,
    cadence: &femtochess_core::clock::Cadence,
) -> String {
    let cadence = super::cadence(lang, cadence);
    message!(lang, "board-ready", opponent = opponent, cadence = &cadence)
}
