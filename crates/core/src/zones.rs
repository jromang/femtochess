//! Time zones: the local time from UTC, the same on every board and in the simulator, never from
//! the host's own zone. The board's clock and the PC's keep UTC; the device shows the time and dates
//! its games in the zone the player chose (`[device] time_zone`, an IANA name).
//!
//! The zones offered are a table ([`ZONES`]) of common cities, each with its rule as a POSIX TZ
//! string (`CET-1CEST,M3.5.0,M10.5.0/3`, what ESP-IDF's `TZ` takes), the rule the IANA database
//! gives for today's years. [`Rule`] reads those strings: the standard time's offset, and the
//! summer time's offset with its start and end (a day of a month's week, a day of the year), at a
//! local time that may be negative or beyond 24 h. A summer time that spans the new year (the
//! southern hemisphere, Ireland's winter "summer time") is found as well.

use femtochess_platform::DateTime;

/// The zone of the preferences by default.
pub const DEFAULT: &str = "Europe/Paris";

/// Where a zone is, as the picker's tabs group them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Region {
    Europe,
    Americas,
    Asia,
    /// Africa, Oceania, the Pacific and UTC.
    Other,
}

impl Region {
    /// The picker's tabs, in their order.
    pub const ALL: [Region; 4] = [
        Region::Europe,
        Region::Americas,
        Region::Asia,
        Region::Other,
    ];
}

/// A time zone the device offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    /// Its IANA name, as the preferences keep it: "Europe/Paris".
    pub name: &'static str,
    pub region: Region,
    /// The city the picker shows: "Paris".
    pub city: &'static str,
    /// Its rule, as a POSIX TZ string.
    pub posix: &'static str,
}

const fn zone(name: &'static str, region: Region, city: &'static str, posix: &'static str) -> Zone {
    Zone {
        name,
        region,
        city,
        posix,
    }
}

// The rules shared by many cities.
const CET: &str = "CET-1CEST,M3.5.0,M10.5.0/3";
const EET: &str = "EET-2EEST,M3.5.0/3,M10.5.0/4";
const WET: &str = "WET0WEST,M3.5.0/1,M10.5.0";
const US_EASTERN: &str = "EST5EDT,M3.2.0,M11.1.0";
const US_CENTRAL: &str = "CST6CDT,M3.2.0,M11.1.0";
const US_MOUNTAIN: &str = "MST7MDT,M3.2.0,M11.1.0";
const US_PACIFIC: &str = "PST8PDT,M3.2.0,M11.1.0";
const AU_EASTERN: &str = "AEST-10AEDT,M10.1.0,M4.1.0/3";

use Region::{Americas, Asia, Europe, Other};

/// The zones offered, by region: the IANA database's rules (release 2025b) for today's years.
pub static ZONES: [Zone; 141] = [
    // Europe, and the Atlantic's European islands.
    zone("Europe/Amsterdam", Europe, "Amsterdam", CET),
    zone("Europe/Andorra", Europe, "Andorra", CET),
    zone("Europe/Athens", Europe, "Athens", EET),
    zone(
        "Atlantic/Azores",
        Europe,
        "Azores",
        "<-01>1<+00>,M3.5.0/0,M10.5.0/1",
    ),
    zone("Europe/Belgrade", Europe, "Belgrade", CET),
    zone("Europe/Berlin", Europe, "Berlin", CET),
    zone("Europe/Bratislava", Europe, "Bratislava", CET),
    zone("Europe/Brussels", Europe, "Brussels", CET),
    zone("Europe/Bucharest", Europe, "Bucharest", EET),
    zone("Europe/Budapest", Europe, "Budapest", CET),
    zone("Atlantic/Canary", Europe, "Canary Islands", WET),
    zone(
        "Europe/Chisinau",
        Europe,
        "Chişinău",
        "EET-2EEST,M3.5.0,M10.5.0/3",
    ),
    zone("Europe/Copenhagen", Europe, "Copenhagen", CET),
    zone(
        "Europe/Dublin",
        Europe,
        "Dublin",
        "IST-1GMT0,M10.5.0,M3.5.0/1",
    ),
    zone("Europe/Gibraltar", Europe, "Gibraltar", CET),
    zone("Europe/Helsinki", Europe, "Helsinki", EET),
    zone("Europe/Istanbul", Europe, "Istanbul", "<+03>-3"),
    zone("Europe/Kaliningrad", Europe, "Kaliningrad", "EET-2"),
    zone("Europe/Kyiv", Europe, "Kyiv", EET),
    zone("Europe/Lisbon", Europe, "Lisbon", WET),
    zone("Europe/Ljubljana", Europe, "Ljubljana", CET),
    zone(
        "Europe/London",
        Europe,
        "London",
        "GMT0BST,M3.5.0/1,M10.5.0",
    ),
    zone("Europe/Luxembourg", Europe, "Luxembourg", CET),
    zone("Europe/Madrid", Europe, "Madrid", CET),
    zone("Europe/Malta", Europe, "Malta", CET),
    zone("Europe/Minsk", Europe, "Minsk", "<+03>-3"),
    zone("Europe/Monaco", Europe, "Monaco", CET),
    zone("Europe/Moscow", Europe, "Moscow", "MSK-3"),
    zone("Asia/Nicosia", Europe, "Nicosia", EET),
    zone("Europe/Oslo", Europe, "Oslo", CET),
    zone("Europe/Paris", Europe, "Paris", CET),
    zone("Europe/Podgorica", Europe, "Podgorica", CET),
    zone("Europe/Prague", Europe, "Prague", CET),
    zone("Atlantic/Reykjavik", Europe, "Reykjavik", "GMT0"),
    zone("Europe/Riga", Europe, "Riga", EET),
    zone("Europe/Rome", Europe, "Rome", CET),
    zone("Europe/Samara", Europe, "Samara", "<+04>-4"),
    zone("Europe/Sarajevo", Europe, "Sarajevo", CET),
    zone("Europe/Skopje", Europe, "Skopje", CET),
    zone("Europe/Sofia", Europe, "Sofia", EET),
    zone("Europe/Stockholm", Europe, "Stockholm", CET),
    zone("Europe/Tallinn", Europe, "Tallinn", EET),
    zone("Europe/Tirane", Europe, "Tirana", CET),
    zone("Europe/Vienna", Europe, "Vienna", CET),
    zone("Europe/Vilnius", Europe, "Vilnius", EET),
    zone("Europe/Warsaw", Europe, "Warsaw", CET),
    zone("Europe/Zagreb", Europe, "Zagreb", CET),
    zone("Europe/Zurich", Europe, "Zurich", CET),
    // The Americas.
    zone(
        "America/Anchorage",
        Americas,
        "Anchorage",
        "AKST9AKDT,M3.2.0,M11.1.0",
    ),
    zone("America/Asuncion", Americas, "Asunción", "<-03>3"),
    zone("America/Bogota", Americas, "Bogotá", "<-05>5"),
    zone(
        "America/Argentina/Buenos_Aires",
        Americas,
        "Buenos Aires",
        "<-03>3",
    ),
    zone("America/Cancun", Americas, "Cancún", "EST5"),
    zone("America/Caracas", Americas, "Caracas", "<-04>4"),
    zone("America/Chicago", Americas, "Chicago", US_CENTRAL),
    zone("America/Costa_Rica", Americas, "Costa Rica", "CST6"),
    zone("America/Denver", Americas, "Denver", US_MOUNTAIN),
    zone("America/Edmonton", Americas, "Edmonton", US_MOUNTAIN),
    zone("America/Guatemala", Americas, "Guatemala", "CST6"),
    zone("America/Guayaquil", Americas, "Guayaquil", "<-05>5"),
    zone(
        "America/Halifax",
        Americas,
        "Halifax",
        "AST4ADT,M3.2.0,M11.1.0",
    ),
    zone(
        "America/Havana",
        Americas,
        "Havana",
        "CST5CDT,M3.2.0/0,M11.1.0/1",
    ),
    zone("America/Jamaica", Americas, "Jamaica", "EST5"),
    zone("America/La_Paz", Americas, "La Paz", "<-04>4"),
    zone("America/Lima", Americas, "Lima", "<-05>5"),
    zone("America/Los_Angeles", Americas, "Los Angeles", US_PACIFIC),
    zone("America/Mexico_City", Americas, "Mexico City", "CST6"),
    zone("America/Montevideo", Americas, "Montevideo", "<-03>3"),
    zone("America/New_York", Americas, "New York", US_EASTERN),
    zone("America/Panama", Americas, "Panama", "EST5"),
    zone("America/Phoenix", Americas, "Phoenix", "MST7"),
    zone("America/Puerto_Rico", Americas, "Puerto Rico", "AST4"),
    zone("America/Regina", Americas, "Regina", "CST6"),
    zone(
        "America/Santiago",
        Americas,
        "Santiago",
        "<-04>4<-03>,M9.1.6/24,M4.1.6/24",
    ),
    zone("America/Santo_Domingo", Americas, "Santo Domingo", "AST4"),
    zone("America/Sao_Paulo", Americas, "São Paulo", "<-03>3"),
    zone(
        "America/St_Johns",
        Americas,
        "St. John's",
        "NST3:30NDT,M3.2.0,M11.1.0",
    ),
    zone("America/Tijuana", Americas, "Tijuana", US_PACIFIC),
    zone("America/Toronto", Americas, "Toronto", US_EASTERN),
    zone("America/Vancouver", Americas, "Vancouver", US_PACIFIC),
    zone("America/Winnipeg", Americas, "Winnipeg", US_CENTRAL),
    // Asia.
    zone("Asia/Almaty", Asia, "Almaty", "<+05>-5"),
    zone("Asia/Amman", Asia, "Amman", "<+03>-3"),
    zone("Asia/Baghdad", Asia, "Baghdad", "<+03>-3"),
    zone("Asia/Baku", Asia, "Baku", "<+04>-4"),
    zone("Asia/Bangkok", Asia, "Bangkok", "<+07>-7"),
    zone(
        "Asia/Beirut",
        Asia,
        "Beirut",
        "EET-2EEST,M3.5.0/0,M10.5.0/0",
    ),
    zone("Asia/Colombo", Asia, "Colombo", "<+0530>-5:30"),
    zone("Asia/Dhaka", Asia, "Dhaka", "<+06>-6"),
    zone("Asia/Dubai", Asia, "Dubai", "<+04>-4"),
    zone("Asia/Ho_Chi_Minh", Asia, "Ho Chi Minh City", "<+07>-7"),
    zone("Asia/Hong_Kong", Asia, "Hong Kong", "HKT-8"),
    zone("Asia/Jakarta", Asia, "Jakarta", "WIB-7"),
    zone(
        "Asia/Jerusalem",
        Asia,
        "Jerusalem",
        "IST-2IDT,M3.4.4/26,M10.5.0",
    ),
    zone("Asia/Kabul", Asia, "Kabul", "<+0430>-4:30"),
    zone("Asia/Karachi", Asia, "Karachi", "PKT-5"),
    zone("Asia/Kathmandu", Asia, "Kathmandu", "<+0545>-5:45"),
    zone("Asia/Kolkata", Asia, "Kolkata", "IST-5:30"),
    zone("Asia/Kuala_Lumpur", Asia, "Kuala Lumpur", "<+08>-8"),
    zone("Asia/Manila", Asia, "Manila", "PST-8"),
    zone("Asia/Novosibirsk", Asia, "Novosibirsk", "<+07>-7"),
    zone("Asia/Qatar", Asia, "Qatar", "<+03>-3"),
    zone("Asia/Riyadh", Asia, "Riyadh", "<+03>-3"),
    zone("Asia/Seoul", Asia, "Seoul", "KST-9"),
    zone("Asia/Shanghai", Asia, "Shanghai", "CST-8"),
    zone("Asia/Singapore", Asia, "Singapore", "<+08>-8"),
    zone("Asia/Taipei", Asia, "Taipei", "CST-8"),
    zone("Asia/Tashkent", Asia, "Tashkent", "<+05>-5"),
    zone("Asia/Tbilisi", Asia, "Tbilisi", "<+04>-4"),
    zone("Asia/Tehran", Asia, "Tehran", "<+0330>-3:30"),
    zone("Asia/Tokyo", Asia, "Tokyo", "JST-9"),
    zone("Asia/Ulaanbaatar", Asia, "Ulaanbaatar", "<+08>-8"),
    zone("Asia/Vladivostok", Asia, "Vladivostok", "<+10>-10"),
    zone("Asia/Yangon", Asia, "Yangon", "<+0630>-6:30"),
    zone("Asia/Yekaterinburg", Asia, "Yekaterinburg", "<+05>-5"),
    zone("Asia/Yerevan", Asia, "Yerevan", "<+04>-4"),
    // Africa, Oceania, the Pacific and the Indian Ocean, and UTC.
    zone("Africa/Abidjan", Other, "Abidjan", "GMT0"),
    zone("Africa/Accra", Other, "Accra", "GMT0"),
    zone(
        "Australia/Adelaide",
        Other,
        "Adelaide",
        "ACST-9:30ACDT,M10.1.0,M4.1.0/3",
    ),
    zone("Africa/Algiers", Other, "Algiers", "CET-1"),
    zone(
        "Pacific/Auckland",
        Other,
        "Auckland",
        "NZST-12NZDT,M9.5.0,M4.1.0/3",
    ),
    zone("Australia/Brisbane", Other, "Brisbane", "AEST-10"),
    zone(
        "Africa/Cairo",
        Other,
        "Cairo",
        "EET-2EEST,M4.5.5/0,M10.5.4/24",
    ),
    zone("Africa/Casablanca", Other, "Casablanca", "<+01>-1"),
    zone("Africa/Dakar", Other, "Dakar", "GMT0"),
    zone("Australia/Darwin", Other, "Darwin", "ACST-9:30"),
    zone("Pacific/Fiji", Other, "Fiji", "<+12>-12"),
    zone("Australia/Hobart", Other, "Hobart", AU_EASTERN),
    zone("Pacific/Honolulu", Other, "Honolulu", "HST10"),
    zone("Africa/Johannesburg", Other, "Johannesburg", "SAST-2"),
    zone("Africa/Lagos", Other, "Lagos", "WAT-1"),
    zone("Indian/Mauritius", Other, "Mauritius", "<+04>-4"),
    zone("Australia/Melbourne", Other, "Melbourne", AU_EASTERN),
    zone("Africa/Nairobi", Other, "Nairobi", "EAT-3"),
    zone("Pacific/Noumea", Other, "Nouméa", "<+11>-11"),
    zone("Australia/Perth", Other, "Perth", "AWST-8"),
    zone("Indian/Reunion", Other, "Réunion", "<+04>-4"),
    zone("Australia/Sydney", Other, "Sydney", AU_EASTERN),
    zone("Pacific/Tahiti", Other, "Tahiti", "<-10>10"),
    zone("Africa/Tunis", Other, "Tunis", "CET-1"),
    zone("Etc/UTC", Other, "UTC", "UTC0"),
];

/// The zone the table names `name`.
pub fn find(name: &str) -> Option<&'static Zone> {
    ZONES.iter().find(|z| z.name == name)
}

/// The zone of the preferences: the table's zone of that name, else [`DEFAULT`].
pub fn named(name: &str) -> &'static Zone {
    find(name).or_else(|| find(DEFAULT)).unwrap_or(&ZONES[0])
}

impl Zone {
    /// Its rule (UTC for a string that does not read, which the table's tests rule out).
    pub fn rule(&self) -> Rule {
        Rule::parse(self.posix).unwrap_or(Rule::UTC)
    }

    /// Its offset east of UTC at `utc` (seconds since 1970), in seconds.
    pub fn offset_at(&self, utc: u64) -> i32 {
        self.rule().offset_at(utc as i64)
    }

    /// The local date and time at `utc`.
    pub fn local(&self, utc: u64) -> DateTime {
        self.rule().local(utc)
    }

    /// The UTC time of a local date and time (see [`Rule::to_utc`]).
    pub fn to_utc(&self, local: &DateTime) -> Option<u64> {
        self.rule().to_utc(local)
    }
}

/// A day in a year, as a POSIX TZ rule names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Day {
    /// `Jn`: day 1 to 365, February 29 never counted (J60 is March 1).
    Julian(u16),
    /// `n`: day 0 to 365, February 29 counted.
    Ordinal(u16),
    /// `Mm.w.d`: the `week`th `weekday` (0 Sunday) of `month`; week 5 is the last.
    Month { month: u8, week: u8, weekday: u8 },
}

/// When the summer time starts or ends: a day, and the local time on it, in seconds after its
/// midnight (negative, or beyond 24 h, for the day before or after).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub day: Day,
    pub time: i32,
}

/// A zone's summer time: its offset east of UTC (seconds), its start (in the standard time) and
/// its end (in the summer time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summer {
    pub offset: i32,
    pub start: Change,
    pub end: Change,
}

/// A POSIX TZ rule: `std offset [dst [offset] [,start[/time],end[/time]]]`, whose offsets count
/// west of UTC (`CET-1` is one hour east). Here they count east.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    /// The standard time's offset east of UTC, in seconds.
    pub standard: i32,
    pub summer: Option<Summer>,
}

const DAY: i64 = 86_400;
/// A change's time when the rule gives none: 02:00.
const DEFAULT_CHANGE: i32 = 2 * 3600;

impl Rule {
    pub const UTC: Rule = Rule {
        standard: 0,
        summer: None,
    };

    /// Reads a POSIX TZ string; `None` if it is not one. A summer time without its dates takes
    /// the United States' (as glibc does), one without its offset is an hour ahead.
    pub fn parse(text: &str) -> Option<Rule> {
        let mut p = Parser {
            s: text.as_bytes(),
            i: 0,
        };
        p.name()?;
        let standard = -p.offset(24)?;
        if p.done() {
            return Some(Rule {
                standard,
                summer: None,
            });
        }
        p.name()?;
        let offset = match p.peek() {
            Some(b'+' | b'-' | b'0'..=b'9') => -p.offset(24)?,
            _ => standard + 3600,
        };
        let (start, end) = if p.done() {
            let us = |month, week| Change {
                day: Day::Month {
                    month,
                    week,
                    weekday: 0,
                },
                time: DEFAULT_CHANGE,
            };
            (us(3, 2), us(11, 1))
        } else {
            p.expect(b',')?;
            let start = p.change()?;
            p.expect(b',')?;
            let end = p.change()?;
            (start, end)
        };
        p.done().then_some(Rule {
            standard,
            summer: Some(Summer { offset, start, end }),
        })
    }

    /// The offset east of UTC at `utc` (seconds since 1970), in seconds.
    pub fn offset_at(&self, utc: i64) -> i32 {
        let Some(summer) = self.summer else {
            return self.standard;
        };
        // The year of the standard time there: the changes of that year.
        let (year, _, _) = civil(utc + i64::from(self.standard));
        let start = summer.start.at(year) - i64::from(self.standard);
        let end = summer.end.at(year) - i64::from(summer.offset);
        let in_summer = if start < end {
            utc >= start && utc < end
        } else {
            // It spans the new year: from its start to the year's end, and from the year's start
            // to its end.
            utc >= start || utc < end
        };
        if in_summer {
            summer.offset
        } else {
            self.standard
        }
    }

    /// The local date and time at `utc` (seconds since 1970).
    pub fn local(&self, utc: u64) -> DateTime {
        let utc = i64::try_from(utc).unwrap_or(i64::MAX / 2);
        let local = utc + i64::from(self.offset_at(utc));
        DateTime::from_unix(u64::try_from(local).unwrap_or(0))
    }

    /// The UTC time (seconds since 1970) of a local date and time; `None` if that date does not
    /// exist or comes before 1970. A time the clocks skip when the summer time starts counts as
    /// standard time; one they show twice when it ends, as its first.
    pub fn to_utc(&self, local: &DateTime) -> Option<u64> {
        let seconds = i64::try_from(local.to_unix()?).ok()?;
        let summer = self.summer.map(|s| s.offset);
        let candidates = summer.into_iter().chain([self.standard]);
        let found = candidates
            .map(|offset| seconds - i64::from(offset))
            .find(|&utc| seconds - utc == i64::from(self.offset_at(utc)))
            .unwrap_or(seconds - i64::from(self.standard));
        u64::try_from(found).ok()
    }
}

impl Change {
    /// Its time in `year`, as seconds since 1970 counted in the local clock of the time it ends.
    fn at(&self, year: i32) -> i64 {
        let jan1 = days_from_civil(year, 1, 1);
        let leap = is_leap(year);
        let day = match self.day {
            Day::Julian(n) => i64::from(n) - 1 + i64::from(leap && n >= 60),
            Day::Ordinal(n) => i64::from(n),
            Day::Month {
                month,
                week,
                weekday,
            } => {
                let first = days_from_civil(year, month, 1);
                // 1970-01-01 was a Thursday (4).
                let first_weekday = (first + 4).rem_euclid(7);
                let mut day = 1
                    + (i64::from(weekday) - first_weekday).rem_euclid(7)
                    + 7 * (i64::from(week) - 1);
                let length = i64::from(month_days(year, month));
                while day > length {
                    day -= 7;
                }
                first - jan1 + day - 1
            }
        };
        (jan1 + day) * DAY + i64::from(self.time)
    }
}

/// Reads a POSIX TZ string.
struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn done(&self) -> bool {
        self.i == self.s.len()
    }

    fn expect(&mut self, byte: u8) -> Option<()> {
        (self.peek() == Some(byte)).then(|| self.i += 1)
    }

    /// A zone's abbreviation: three letters or more, or `<…>` (letters, digits, signs).
    fn name(&mut self) -> Option<()> {
        let start = self.i;
        if self.peek() == Some(b'<') {
            self.i += 1;
            while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == b'+' || c == b'-')
            {
                self.i += 1;
            }
            let length = self.i - start - 1;
            self.expect(b'>')?;
            return (length >= 3).then_some(());
        }
        while matches!(self.peek(), Some(c) if c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        (self.i - start >= 3).then_some(())
    }

    fn number(&mut self, max: i32) -> Option<i32> {
        let start = self.i;
        let mut n: i32 = 0;
        while let Some(c @ b'0'..=b'9') = self.peek() {
            n = n.checked_mul(10)?.checked_add(i32::from(c - b'0'))?;
            self.i += 1;
        }
        (self.i > start && n <= max).then_some(n)
    }

    /// `[+-]hh[:mm[:ss]]`, in seconds, its hours at most `hours`.
    fn offset(&mut self, hours: i32) -> Option<i32> {
        let sign = match self.peek() {
            Some(b'-') => {
                self.i += 1;
                -1
            }
            Some(b'+') => {
                self.i += 1;
                1
            }
            _ => 1,
        };
        let mut seconds = self.number(hours)? * 3600;
        if self.peek() == Some(b':') {
            self.i += 1;
            seconds += self.number(59)? * 60;
            if self.peek() == Some(b':') {
                self.i += 1;
                seconds += self.number(59)?;
            }
        }
        Some(sign * seconds)
    }

    /// `Jn`, `n` or `Mm.w.d`, then `/time` (02:00 when it is not given).
    fn change(&mut self) -> Option<Change> {
        let day = match self.peek()? {
            b'J' => {
                self.i += 1;
                Day::Julian(u16::try_from(self.number(365)?).ok().filter(|&n| n >= 1)?)
            }
            b'M' => {
                self.i += 1;
                let month = u8::try_from(self.number(12)?).ok().filter(|&m| m >= 1)?;
                self.expect(b'.')?;
                let week = u8::try_from(self.number(5)?).ok().filter(|&w| w >= 1)?;
                self.expect(b'.')?;
                let weekday = u8::try_from(self.number(6)?).ok()?;
                Day::Month {
                    month,
                    week,
                    weekday,
                }
            }
            _ => Day::Ordinal(u16::try_from(self.number(365)?).ok()?),
        };
        let time = if self.peek() == Some(b'/') {
            self.i += 1;
            // POSIX's extension: from -167 h to 167 h.
            self.offset(167)?
        } else {
            DEFAULT_CHANGE
        };
        Some(Change { day, time })
    }
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn month_days(year: i32, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The days from 1970-01-01 to a civil date (Howard Hinnant's algorithm, as
/// [`DateTime::to_unix`], for any year).
fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let (month, day) = (i64::from(month), i64::from(day));
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of `seconds` since 1970 (any sign): year, month, day.
fn civil(seconds: i64) -> (i32, u8, u8) {
    let z = seconds.div_euclid(DAY) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seconds since 1970 of a UTC date and time.
    fn utc(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> u64 {
        DateTime {
            year,
            month,
            day,
            hour,
            minute,
            second: 0,
        }
        .to_unix()
        .expect("a date")
    }

    /// The local time at a UTC time, as "2026-03-29 03:00".
    fn local(zone: &str, at: u64) -> String {
        let t = named(zone).local(at);
        format!(
            "{}-{:02}-{:02} {:02}:{:02}",
            t.year, t.month, t.day, t.hour, t.minute
        )
    }

    #[test]
    fn every_zone_of_the_table_reads_and_is_found() {
        for zone in &ZONES {
            assert!(
                Rule::parse(zone.posix).is_some(),
                "{}: {}",
                zone.name,
                zone.posix
            );
            assert_eq!(find(zone.name), Some(zone));
        }
        let mut names: Vec<&str> = ZONES.iter().map(|z| z.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ZONES.len(), "a name twice");
        for region in Region::ALL {
            let count = ZONES.iter().filter(|z| z.region == region).count();
            assert!(count >= 20, "{region:?}: {count}");
        }
        assert_eq!(named(DEFAULT).city, "Paris");
        assert_eq!(named("Mars/Olympus_Mons").name, DEFAULT);
    }

    #[test]
    fn reads_posix_rules() {
        assert_eq!(
            Rule::parse("CET-1CEST,M3.5.0,M10.5.0/3"),
            Some(Rule {
                standard: 3600,
                summer: Some(Summer {
                    offset: 7200,
                    start: Change {
                        day: Day::Month {
                            month: 3,
                            week: 5,
                            weekday: 0
                        },
                        time: 7200
                    },
                    end: Change {
                        day: Day::Month {
                            month: 10,
                            week: 5,
                            weekday: 0
                        },
                        time: 3 * 3600
                    },
                }),
            })
        );
        assert_eq!(Rule::parse("UTC0"), Some(Rule::UTC));
        assert_eq!(
            Rule::parse("<+0545>-5:45").map(|r| r.standard),
            Some(20_700)
        );
        assert_eq!(
            Rule::parse("NST3:30NDT,M3.2.0,M11.1.0").map(|r| r.standard),
            Some(-12_600)
        );
        let julian = Rule::parse("XXX3YYY,J60/-1,300/25:30:15").and_then(|r| r.summer);
        assert_eq!(
            julian.map(|s| (s.offset, s.start, s.end)),
            Some((
                -7200,
                Change {
                    day: Day::Julian(60),
                    time: -3600
                },
                Change {
                    day: Day::Ordinal(300),
                    time: 25 * 3600 + 30 * 60 + 15
                },
            ))
        );
        // Without its dates: the United States'.
        assert_eq!(
            Rule::parse("EST5EDT")
                .and_then(|r| r.summer)
                .map(|s| s.start.day),
            Some(Day::Month {
                month: 3,
                week: 2,
                weekday: 0
            })
        );
        for wrong in [
            "",
            "CET",
            "CE-1",
            "CET-1CEST,M3.5.0",
            "CET-1CEST,M13.5.0,M10.5.0",
            "CET-25",
            "<+0>-1",
            "CET-1CEST,M3.5.0,M10.5.0/3x",
            "CET-1CEST,M3.6.0,M10.5.0",
        ] {
            assert_eq!(Rule::parse(wrong), None, "{wrong}");
        }
    }

    /// Europe's summer time: from the last Sunday of March at 01:00 UTC to the last Sunday of
    /// October at 01:00 UTC, in Paris, London and Athens alike.
    #[test]
    fn europe_changes_on_the_last_sundays_of_march_and_october() {
        // 2026: March 29 and October 25.
        let spring = utc(2026, 3, 29, 1, 0);
        let autumn = utc(2026, 10, 25, 1, 0);
        assert_eq!(local("Europe/Paris", spring - 60), "2026-03-29 01:59");
        assert_eq!(local("Europe/Paris", spring), "2026-03-29 03:00");
        assert_eq!(local("Europe/Paris", autumn - 60), "2026-10-25 02:59");
        assert_eq!(local("Europe/Paris", autumn), "2026-10-25 02:00");
        assert_eq!(local("Europe/London", spring - 60), "2026-03-29 00:59");
        assert_eq!(local("Europe/London", spring), "2026-03-29 02:00");
        assert_eq!(local("Europe/Lisbon", autumn), "2026-10-25 01:00");
        assert_eq!(local("Europe/Athens", spring), "2026-03-29 04:00");
        assert_eq!(local("Europe/Athens", autumn), "2026-10-25 03:00");
        // A winter's evening: a game in France between midnight and 1 h is dated that day.
        assert_eq!(
            local("Europe/Paris", utc(2026, 12, 15, 23, 30)),
            "2026-12-16 00:30"
        );
        assert_eq!(
            named("Europe/Paris").offset_at(utc(2026, 7, 1, 12, 0)),
            7200
        );
        // Ireland's rule turned round: its standard time is the summer's.
        assert_eq!(
            local("Europe/Dublin", utc(2026, 1, 15, 12, 0)),
            "2026-01-15 12:00"
        );
        assert_eq!(
            local("Europe/Dublin", utc(2026, 7, 15, 12, 0)),
            "2026-07-15 13:00"
        );
        assert_eq!(local("Europe/Dublin", spring), "2026-03-29 02:00");
    }

    /// The United States' summer time: from the second Sunday of March at 02:00 to the first
    /// Sunday of November at 02:00, local.
    #[test]
    fn the_united_states_change_in_march_and_november() {
        // 2026: March 8 and November 1. 02:00 EST is 07:00 UTC; 02:00 EDT is 06:00 UTC.
        let spring = utc(2026, 3, 8, 7, 0);
        let autumn = utc(2026, 11, 1, 6, 0);
        assert_eq!(local("America/New_York", spring - 60), "2026-03-08 01:59");
        assert_eq!(local("America/New_York", spring), "2026-03-08 03:00");
        assert_eq!(local("America/New_York", autumn - 60), "2026-11-01 01:59");
        assert_eq!(local("America/New_York", autumn), "2026-11-01 01:00");
        assert_eq!(
            local("America/Los_Angeles", utc(2026, 7, 4, 19, 0)),
            "2026-07-04 12:00"
        );
        // Arizona keeps its standard time.
        assert_eq!(
            local("America/Phoenix", utc(2026, 7, 4, 19, 0)),
            "2026-07-04 12:00"
        );
        // Newfoundland: half an hour, west of UTC.
        assert_eq!(
            local("America/St_Johns", utc(2026, 1, 10, 12, 0)),
            "2026-01-10 08:30"
        );
        assert_eq!(
            local("America/St_Johns", utc(2026, 7, 10, 12, 0)),
            "2026-07-10 09:30"
        );
        // Cuba changes at midnight, and back at 01:00.
        assert_eq!(
            local("America/Havana", utc(2026, 3, 8, 5, 0)),
            "2026-03-08 01:00"
        );
    }

    /// The southern hemisphere's summer time spans the new year.
    #[test]
    fn the_southern_summer_spans_the_new_year() {
        // Sydney: from the first Sunday of October at 02:00 to the first Sunday of April at 03:00.
        assert_eq!(
            local("Australia/Sydney", utc(2026, 1, 1, 0, 0)),
            "2026-01-01 11:00"
        );
        assert_eq!(
            local("Australia/Sydney", utc(2026, 7, 1, 0, 0)),
            "2026-07-01 10:00"
        );
        // 2026-04-05 03:00 AEDT is 04-04 16:00 UTC; 2026-10-04 02:00 AEST is 10-03 16:00 UTC.
        let end = utc(2026, 4, 4, 16, 0);
        assert_eq!(local("Australia/Sydney", end - 60), "2026-04-05 02:59");
        assert_eq!(local("Australia/Sydney", end), "2026-04-05 02:00");
        let start = utc(2026, 10, 3, 16, 0);
        assert_eq!(local("Australia/Sydney", start - 60), "2026-10-04 01:59");
        assert_eq!(local("Australia/Sydney", start), "2026-10-04 03:00");
        // New Year's Eve in UTC is already summer in Sydney's next year.
        assert_eq!(
            local("Australia/Sydney", utc(2026, 12, 31, 20, 0)),
            "2027-01-01 07:00"
        );
        // Adelaide: half an hour, and summer time.
        assert_eq!(
            local("Australia/Adelaide", utc(2026, 1, 1, 0, 0)),
            "2026-01-01 10:30"
        );
        assert_eq!(
            local("Australia/Adelaide", utc(2026, 7, 1, 0, 0)),
            "2026-07-01 09:30"
        );
        // Chile: the first Saturday of September and of April, at 24:00.
        assert_eq!(
            local("America/Santiago", utc(2026, 1, 15, 12, 0)),
            "2026-01-15 09:00"
        );
        assert_eq!(
            local("America/Santiago", utc(2026, 7, 15, 12, 0)),
            "2026-07-15 08:00"
        );
        // 2026-09-06 00:00 (-04) is 04:00 UTC: the clocks go to 01:00.
        assert_eq!(
            local("America/Santiago", utc(2026, 9, 6, 4, 0)),
            "2026-09-06 01:00"
        );
        assert_eq!(
            local("America/Santiago", utc(2026, 9, 6, 3, 59)),
            "2026-09-05 23:59"
        );
        // Auckland, a whole year round.
        assert_eq!(
            local("Pacific/Auckland", utc(2026, 1, 1, 0, 0)),
            "2026-01-01 13:00"
        );
        assert_eq!(
            local("Pacific/Auckland", utc(2026, 7, 1, 0, 0)),
            "2026-07-01 12:00"
        );
    }

    /// India, Nepal and Iran: offsets of half and three quarters of an hour; Israel's change on a
    /// Friday written as a Thursday at 26:00; Egypt's on the last Friday of April.
    #[test]
    fn odd_offsets_and_changes() {
        let noon = utc(2026, 12, 16, 12, 0);
        assert_eq!(local("Asia/Kolkata", noon), "2026-12-16 17:30");
        assert_eq!(local("Asia/Kathmandu", noon), "2026-12-16 17:45");
        assert_eq!(local("Asia/Tehran", noon), "2026-12-16 15:30");
        assert_eq!(local("America/St_Johns", noon), "2026-12-16 08:30");
        // Israel: Friday 2026-03-27 at 02:00 (00:00 UTC).
        assert_eq!(
            local("Asia/Jerusalem", utc(2026, 3, 26, 23, 59)),
            "2026-03-27 01:59"
        );
        assert_eq!(
            local("Asia/Jerusalem", utc(2026, 3, 27, 0, 0)),
            "2026-03-27 03:00"
        );
        // Egypt: Friday 2026-04-24 at 00:00 (22:00 UTC the day before).
        assert_eq!(
            local("Africa/Cairo", utc(2026, 4, 23, 22, 0)),
            "2026-04-24 01:00"
        );
        assert_eq!(
            local("Africa/Cairo", utc(2026, 4, 23, 21, 59)),
            "2026-04-23 23:59"
        );
    }

    #[test]
    fn a_local_time_back_to_utc() {
        let paris = named("Europe/Paris");
        let at = |year, month, day, hour, minute| DateTime {
            year,
            month,
            day,
            hour,
            minute,
            second: 0,
        };
        assert_eq!(
            paris.to_utc(&at(2026, 12, 16, 14, 32)),
            Some(utc(2026, 12, 16, 13, 32))
        );
        assert_eq!(
            paris.to_utc(&at(2026, 7, 1, 14, 0)),
            Some(utc(2026, 7, 1, 12, 0))
        );
        // Skipped by the clocks: as standard time. Shown twice: its first.
        assert_eq!(
            paris.to_utc(&at(2026, 3, 29, 2, 30)),
            Some(utc(2026, 3, 29, 1, 30))
        );
        assert_eq!(
            paris.to_utc(&at(2026, 10, 25, 2, 30)),
            Some(utc(2026, 10, 25, 0, 30))
        );
        assert_eq!(
            named("Australia/Sydney").to_utc(&at(2027, 1, 1, 7, 0)),
            Some(utc(2026, 12, 31, 20, 0))
        );
        assert_eq!(paris.to_utc(&at(2026, 2, 30, 12, 0)), None);
        for zone in &ZONES {
            let t = utc(2026, 12, 16, 13, 32);
            assert_eq!(zone.to_utc(&zone.local(t)), Some(t), "{}", zone.name);
        }
    }
}
