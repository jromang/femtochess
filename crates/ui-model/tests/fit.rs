//! Every message in the six languages, measured in its place on the device's screen: the places
//! are listed in `crates/i18n/locales/slots.txt`, and the widths are those of the screens' fonts.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use femtochess_i18n::{Arg, Language};
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};

/// The texts cut off, or over a line too many, on the screens of today: the messages of a line of
/// the list of places, in these languages. One that fits again has to leave this list.
const TOO_LONG: &[(&str, &str)] = &[
    // Home's tile: "0.3.0 disponi…".
    ("updates-available", "fr"),
    ("openings", "fr"),
    ("puzzle-rated", "de"),
    ("your-rating", "fr"),
    ("no-voices", "it"),
    ("updates-removed", "de"),
    ("maker-programs maker-programs-on-card", "fr de nl es it"),
];

/// A usual value of each variable, on the long side.
fn value(name: &str, count: u64) -> Arg<'static> {
    match name {
        "count" => Arg::Count(count),
        "day" => Arg::Count(26),
        "moves" | "nodes" => Arg::Count(40),
        "elo" => Arg::Text("1750"),
        "depth" => Arg::Number(22),
        "games" | "known" | "n" | "number" => Arg::Number(12),
        "level" => Arg::Number(8),
        "minutes" | "seconds" | "then" | "increment" => Arg::Number(30),
        "white" | "black" | "extra" => Arg::Count(180),
        "hours" => Arg::Number(2),
        "status" => Arg::Number(503),
        "year" => Arg::Number(2026),
        "percent" => Arg::Decimal(45.0, 0),
        "size" => Arg::Decimal(13.9, 1),
        name => Arg::Text(match name {
            "address" => "192.168.1.20:8645/K7QX2M",
            "cadence" | "value" => "15+10",
            "clock" => "9:59",
            "state" => "Charging",
            "current" => "-180 mA",
            "voltage" => "4 200 mV",
            "choice" | "computer" | "name" => "Study PC",
            "code" => "123 456",
            "detail" | "error" => "timeout",
            "done" | "needed" | "total" => "22.5 MB",
            "free" => "0.90 MB",
            "eval" => "+0.32",
            "file" => "en-al.opus",
            "first" | "second" => "Foxtrot",
            "no" => "nein",
            "one" => "alfiere a4",
            "two" => "suggerimento",
            "three" => "annulla la mossa",
            "phrase" => "cavallo Foxtrot 4",
            "theirs" | "yours" => "d8, e8",
            "yes" => "oui",
            "mode" => "Kibitz",
            "files" => "settings.toml.bad",
            "message" => "no table",
            "month" => "Dec",
            "move" => "♞xf6",
            "network" => "FemtoChess-A1B2",
            "opponent" | "who" => "Maia 1500",
            "pace" => "30 s",
            "password" => "48213977",
            "path" => "logs/crash.txt",
            "piece" => "Knight",
            "pool" => "rapid",
            "port" => "/dev/ttyUSB0",
            "rating" => "1500",
            "release" | "version" => "0.3.0",
            "side" => "white",
            "square" => "f6",
            "ssid" => "Livebox-A1B2",
            "url" => "http://192.168.1.20:8647/",
            "user" => "jromang",
            "weekday" => "Wed",
            "why" => "takeback",
            other => panic!("a usual value for ${other}"),
        }),
    }
}

/// The message as it is written, with its usual values: one text, or the singular's and the
/// plural's.
fn texts(language: Language, id: &str, variables: &BTreeSet<&str>) -> Vec<String> {
    let counts: &[u64] = if variables.contains("count") {
        &[0, 1, 12]
    } else {
        &[1]
    };
    let written = counts.iter().map(|&count| {
        let values: Vec<_> = variables.iter().map(|v| (*v, value(v, count))).collect();
        language.format(id, &values)
    });
    written.collect()
}

struct Fonts(BTreeMap<&'static str, Vec<u8>>);

impl Fonts {
    fn read() -> Fonts {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/ui/fonts");
        let files = [
            ("regular", "NotoSans-Regular.ttf"),
            ("semibold", "NotoSans-SemiBold.ttf"),
            ("bold", "NotoSans-Bold.ttf"),
        ];
        Fonts(
            files
                .map(|(weight, file)| (weight, std::fs::read(folder.join(file)).expect(file)))
                .into(),
        )
    }

    /// The width of a line: the screens' renderer sets the glyphs side by side.
    fn width(&self, place: &Place, line: &str) -> f32 {
        let font = FontRef::new(&self.0[place.weight.as_str()]).expect("a font");
        let (glyphs, size) = (font.charmap(), Size::new(place.size));
        let metrics = font.glyph_metrics(size, LocationRef::default());
        line.chars()
            // The figures of the pieces are in another font, as wide as their size.
            .map(|c| match glyphs.map(c) {
                Some(glyph) => metrics.advance_width(glyph).unwrap_or(place.size),
                None => place.size,
            })
            .sum()
    }

    /// The lines the text takes, wrapped between its words; none if a word is too wide.
    fn lines(&self, place: &Place, text: &str) -> Option<usize> {
        let mut count = 0;
        for paragraph in text.lines() {
            count += 1;
            let mut line = String::new();
            for word in paragraph.split(' ') {
                if self.width(place, word) > place.width {
                    return None;
                }
                let longer = format!("{line} {word}");
                line = if line.is_empty() {
                    word.into()
                } else if self.width(place, &longer) > place.width {
                    count += 1;
                    word.into()
                } else {
                    longer
                };
            }
        }
        Some(count)
    }

    /// The least width of a button whose text goes over two lines at most.
    fn button(&self, place: &Place, text: &str) -> f32 {
        let words: Vec<&str> = text.split(' ').collect();
        let narrowest = (1..=words.len())
            .map(|at| {
                let (first, second) = (words[..at].join(" "), words[at..].join(" "));
                self.width(place, &first).max(self.width(place, &second))
            })
            .fold(f32::INFINITY, f32::min);
        (narrowest + 24.0).max(90.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Alone,
    Joined,
    Row,
    Bar,
    /// Not on the screen.
    Elsewhere,
}

/// A place of the list, and the lines of messages in it.
#[derive(Debug)]
struct Place {
    kind: Kind,
    width: f32,
    size: f32,
    weight: String,
    lines: usize,
    /// Each line of the list; each message by itself when it is alone in its place.
    messages: Vec<Vec<&'static str>>,
}

impl Place {
    /// "alone 448 × 24 regular × 2 · Under a board", "row 448 × 24 semibold · A choice".
    fn read(head: &str) -> Option<Place> {
        let mut place = Place {
            kind: Kind::Elsewhere,
            width: 0.0,
            size: 0.0,
            weight: String::new(),
            lines: 1,
            messages: Vec::new(),
        };
        if head == "elsewhere" {
            return Some(place);
        }
        let mut words = head.split(" · ").next()?.split_whitespace();
        place.kind = match words.next()? {
            "alone" => Kind::Alone,
            "joined" => Kind::Joined,
            "row" => Kind::Row,
            "bar" => Kind::Bar,
            _ => return None,
        };
        let mut words = words.filter(|word| *word != "×");
        place.width = words.next()?.parse().ok()?;
        place.size = words.next()?.parse().ok()?;
        place.weight = words.next()?.into();
        if let Some(lines) = words.next() {
            place.lines = lines.parse().ok()?;
        }
        Some(place)
    }

    /// Whether `texts`, a line of the list, have room.
    fn holds(&self, fonts: &Fonts, texts: &[String]) -> bool {
        let widths = || texts.iter().map(|text| fonts.width(self, text));
        let gaps = |gap: f32| gap * (texts.len() - 1) as f32;
        let width = match self.kind {
            Kind::Elsewhere => return true,
            Kind::Alone if self.lines > 1 => {
                return texts.iter().all(|text| {
                    let lines = fonts.lines(self, text);
                    lines.is_some_and(|lines| lines <= self.lines)
                });
            }
            Kind::Alone => widths().fold(0.0, f32::max),
            Kind::Joined => fonts.width(self, &texts.join(" · ")),
            Kind::Row => widths().sum::<f32>() + gaps(8.0),
            Kind::Bar => {
                let buttons = texts.iter().map(|text| fonts.button(self, text));
                buttons.sum::<f32>() + gaps(1.0)
            }
        };
        width <= self.width
    }
}

fn places() -> Vec<Place> {
    let list = include_str!("../../i18n/locales/slots.txt");
    let mut places: Vec<Place> = Vec::new();
    for line in list.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            places.push(Place::read(line).unwrap_or_else(|| panic!("a place: {line}")));
            continue;
        }
        let place = places.last_mut().expect("a place before its messages");
        let messages = line.split_whitespace();
        if matches!(place.kind, Kind::Alone | Kind::Elsewhere) {
            place.messages.extend(messages.map(|message| vec![message]));
        } else {
            place.messages.push(messages.collect());
        }
    }
    places
}

/// Whether the family `pattern` ("city-*", "theme-*-about") has the message.
fn in_family(pattern: &str, id: &str) -> bool {
    let family = pattern.split_once('*');
    family.is_some_and(|(before, after)| id.starts_with(before) && id.ends_with(after))
}

/// The families of the list with their messages in their place: a message named by itself, or of
/// a longer family, is not of the shorter one.
fn with_families_named(mut places: Vec<Place>, ids: &[&'static str]) -> Vec<Place> {
    let names: Vec<&str> = places
        .iter()
        .flat_map(|place| place.messages.iter().flatten().copied())
        .collect();
    let family_of = |id: &str| {
        let families = names.iter().filter(|name| in_family(name, id));
        families.max_by_key(|name| name.len()).copied()
    };
    for place in &mut places {
        for line in std::mem::take(&mut place.messages) {
            if !line.iter().any(|name| name.contains('*')) {
                place.messages.push(line);
                continue;
            }
            let of_it = ids
                .iter()
                .filter(|id| !names.contains(*id) && family_of(id) == Some(line[0]));
            place.messages.extend(of_it.map(|id| vec![*id]));
        }
    }
    places
}

#[test]
fn every_message_has_room_in_the_six_languages() {
    let fonts = Fonts::read();
    let variables: BTreeMap<_, _> = Language::En.variables().into_iter().collect();
    let ids: Vec<&str> = variables.keys().copied().collect();
    let places = with_families_named(places(), &ids);

    let placed: BTreeSet<&str> = places
        .iter()
        .flat_map(|place| place.messages.iter().flatten().copied())
        .collect();
    let missing: Vec<_> = ids.iter().filter(|id| !placed.contains(*id)).collect();
    assert!(missing.is_empty(), "not in slots.txt: {missing:?}");
    let gone: Vec<_> = placed.iter().filter(|id| !ids.contains(id)).collect();
    assert!(gone.is_empty(), "in slots.txt, and no message: {gone:?}");

    let mut too_long: BTreeSet<(String, &str)> = BTreeSet::new();
    for language in Language::ALL {
        for place in &places {
            for line in &place.messages {
                let texts: Vec<Vec<String>> = line
                    .iter()
                    .map(|id| texts(language, id, &variables[id]))
                    .collect();
                // A line at its widest: its messages' longest texts.
                let longest = |texts: &Vec<String>| {
                    let width = |text: &&String| fonts.width(place, text);
                    let longest = texts.iter().max_by(|a, b| width(a).total_cmp(&width(b)));
                    longest.cloned().unwrap_or_default()
                };
                let line_at_its_widest: Vec<String> = if place.kind == Kind::Alone {
                    texts.concat()
                } else {
                    texts.iter().map(longest).collect()
                };
                if !place.holds(&fonts, &line_at_its_widest) {
                    too_long.insert((line.join(" "), language.code()));
                }
            }
        }
    }
    let known: BTreeSet<(String, &str)> = TOO_LONG
        .iter()
        .flat_map(|(line, codes)| codes.split(' ').map(|code| ((*line).to_string(), code)))
        .collect();
    let news: Vec<_> = too_long.difference(&known).collect();
    assert!(news.is_empty(), "too long for their places: {news:#?}");
    let fit: Vec<_> = known.difference(&too_long).collect();
    assert!(fit.is_empty(), "they fit: take them off TOO_LONG: {fit:#?}");
}
