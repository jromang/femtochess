//! The player's files on the card: each a record in TOML, which can be read and edited by hand.
//!
//! **A version.** The format of releases 0.2.0 to 0.2.9 is version 1, and says nothing of it: a
//! file without a `version` is of version 1, and is still written without, so that those releases
//! read it, compare it (FemtoChess Web's transfers) and take it back. Later formats write theirs. A
//! file of a version this firmware does not know is not guessed at.
//!
//! **A damaged file** gives everything that can still be read, and the [`Problem`]s found: a line
//! that is not TOML or a value its key does not take costs that value alone. Whoever reads the file
//! keeps it aside when something was lost ([`Problem::loses`]).

use std::fmt;

use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer, Serialize};
use shakmaty::Color;
use toml::{Table, Value};

/// The key of a record's version.
const VERSION: &str = "version";
/// The lines that are not TOML after which a file is not TOML at all: each costs a reading of the
/// whole file.
const MOST_LINES: usize = 40;
/// The characters of a value that its problem tells.
const LONGEST: usize = 80;

/// What is wrong in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Not text all through: a card's sector lost, another kind of file.
    NotText,
    /// The line is not TOML, and is left out (counted from 1).
    Line { line: usize, why: String },
    /// Nothing is read.
    Unread { why: String },
    /// The key does not take that value, which is left out.
    Value { key: String, value: String },
    /// An entry of a list is left out.
    Entry { key: String, why: String },
    /// The file is of a version yet to come: nothing is read.
    Newer { version: i64 },
    /// The device lacks what the value names: kept as it is.
    Unknown { key: &'static str, value: String },
}

impl Problem {
    pub fn value(key: impl Into<String>, value: impl fmt::Display) -> Problem {
        Problem::Value {
            key: key.into(),
            value: value.to_string().chars().take(LONGEST).collect(),
        }
    }

    /// Whether something in the file was not read, and goes when it is written again.
    pub fn loses(&self) -> bool {
        !matches!(self, Problem::Unknown { .. })
    }
}

/// For the log.
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::NotText => write!(f, "not text all through"),
            Problem::Line { line, why } => write!(f, "line {line} left out: {why}"),
            Problem::Unread { why } => write!(f, "not read: {why}"),
            Problem::Value { key, value } => write!(f, "{key} = {value} is not valid, left out"),
            Problem::Entry { key, why } => write!(f, "{key} left out: {why}"),
            Problem::Newer { version } => write!(f, "of version {version}, not known here"),
            Problem::Unknown { key, value } => {
                write!(f, "{key} = {value} is not known on this device, kept")
            }
        }
    }
}

/// A file's bytes as text; one that is not text all through gives what can be read.
pub fn text(bytes: &[u8]) -> (String, Option<Problem>) {
    match str::from_utf8(bytes) {
        Ok(text) => (text.to_string(), None),
        Err(_) => (
            String::from_utf8_lossy(bytes).into_owned(),
            Some(Problem::NotText),
        ),
    }
}

/// What a file of the player's holds, as it is written: plain values, each with its default.
pub(crate) trait Record: Serialize + DeserializeOwned + Default {
    /// The format's version.
    const VERSION: i64 = 1;

    /// Reads the file's text: what is missing, or not valid, has its default.
    fn from_text(text: &str) -> (Self, Vec<Problem>) {
        let mut problems = Vec::new();
        let mut table = readable(text, &mut problems);
        if let Some(version) = table.remove(VERSION) {
            match version.as_integer() {
                Some(version) if version > Self::VERSION => {
                    problems.push(Problem::Newer { version });
                    return (Self::default(), problems);
                }
                Some(1..) => {}
                _ => problems.push(Problem::value(VERSION, version)),
            }
        }
        if let Ok(record) = Self::deserialize(table.clone()) {
            return (record, problems);
        }
        let reads = |value: Value| Self::deserialize(value).is_ok();
        let good = good_values(table, "", &reads, &mut problems);
        let record = Self::deserialize(good).unwrap_or_else(|e| {
            problems.push(Problem::value("its values together", e.message()));
            Self::default()
        });
        (record, problems)
    }

    /// The record's values, by key.
    fn to_table(&self) -> Table {
        table_of(self)
    }

    /// The file's text.
    fn to_text(&self) -> String {
        let mut table = self.to_table();
        if Self::VERSION > 1 {
            table.insert(VERSION.into(), Self::VERSION.into());
        }
        table.to_string()
    }
}

/// The values of a record, by key.
pub(crate) fn table_of(record: &impl Serialize) -> Table {
    Table::try_from(record).expect("a record's plain values should all have a form in TOML")
}

/// The file's values. A line that is not TOML is left out, so that it does not cost the player all
/// the others.
fn readable(text: &str, problems: &mut Vec<Problem>) -> Table {
    let mut lines: Vec<&str> = text.lines().collect();
    for _ in 0..MOST_LINES {
        let text = lines.join("\n");
        let error = match text.parse::<Table>() {
            Ok(table) => return table,
            Err(error) => error,
        };
        let at = error.span().map_or(0, |span| span.start);
        let line = text.get(..at).map_or(0, |read| read.matches('\n').count());
        // Emptied, not removed: the next problem's line number stays right.
        match lines.get_mut(line) {
            Some(bad) if !bad.is_empty() => *bad = "",
            _ => break,
        }
        problems.push(Problem::Line {
            line: line + 1,
            why: error.message().to_string(),
        });
    }
    problems.push(Problem::Unread {
        why: "not TOML".into(),
    });
    Table::new()
}

/// The values of the table named `at` that their keys take: `reads` tells whether a record reads
/// with a value alone in that table's place.
fn good_values(
    table: Table,
    at: &str,
    reads: &dyn Fn(Value) -> bool,
    problems: &mut Vec<Problem>,
) -> Table {
    let mut good = Table::new();
    for (key, value) in table {
        let name = if at.is_empty() {
            key.clone()
        } else {
            format!("{at}.{key}")
        };
        let alone = |value| reads(Table::from_iter([(key.clone(), value)]).into());
        if let Some(value) = good_value(value, &name, &alone, problems) {
            good.insert(key, value);
        }
    }
    good
}

/// The value of the key `name`, without what the key does not take in it.
fn good_value(
    value: Value,
    name: &str,
    reads: &dyn Fn(Value) -> bool,
    problems: &mut Vec<Problem>,
) -> Option<Value> {
    if reads(value.clone()) {
        return Some(value);
    }
    match value {
        Value::Table(table) if reads(Table::new().into()) => {
            Some(good_values(table, name, reads, problems).into())
        }
        Value::Array(items) if reads(Value::Array(Vec::new())) => {
            let alone = |item| reads(Value::Array(vec![item]));
            let good = items
                .into_iter()
                .filter_map(|item| good_value(item, name, &alone, problems));
            Some(Value::Array(good.collect()))
        }
        value => {
            problems.push(Problem::value(name, value));
            None
        }
    }
}

/// A value that passes `good`, for a key that does not take them all.
pub(crate) fn checked<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    from: D,
    good: impl FnOnce(&T) -> bool,
) -> Result<T, D::Error> {
    let value = T::deserialize(from)?;
    if good(&value) {
        Ok(value)
    } else {
        Err(D::Error::custom("not a value of this key"))
    }
}

/// A choice that the files write by its name.
pub(crate) trait Named: Copy + 'static {
    const ALL: &'static [Self];

    fn name(self) -> &'static str;

    fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|v| v.name() == name)
    }
}

impl Named for Color {
    const ALL: &'static [Color] = &Color::ALL;

    fn name(self) -> &'static str {
        self.fold_wb("white", "black")
    }
}

/// `#[serde(with = "by_name")]`: a [`Named`] choice.
pub(crate) mod by_name {
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    use super::Named;

    pub(crate) fn serialize<T: Named, S: Serializer>(value: &T, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(value.name())
    }

    pub(crate) fn deserialize<'de, T: Named, D: Deserializer<'de>>(from: D) -> Result<T, D::Error> {
        let name = String::deserialize(from)?;
        T::named(&name).ok_or_else(|| D::Error::custom("not one of its names"))
    }
}

#[cfg(test)]
mod tests;
