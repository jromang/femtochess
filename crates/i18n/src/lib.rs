//! The texts the player reads, on the screens and on the phone's pages, in each language: one
//! Fluent file per language (`locales/<code>.ftl`, embedded), English the reference.
//!
//! - **A language** is a [`Language`]: its code (`"en"`), its own name, its file and how it writes
//!   numbers. Adding one is its file and its line in `LOCALES`, with its variant.
//! - **A message** is found by its id, kebab-case: [`Language::text`], or [`Language::format`] with
//!   its variables ([`Arg`]); named in the code, by [`message!`], whose identifier and variables
//!   the compiler checks. One missing from a language is taken from English, the reference
//!   (the tests fail on any missing message instead).
//! - **Numbers** given as variables are written in Rust, as the language writes them: the
//!   thousands of a count split by a no-break space (U+00A0, the screens' fonts have no narrower
//!   one), from as many digits as CLDR's minimum grouping says (Spanish and Italian write "2789"
//!   but "12 345"), and a decimal comma in every language but English. They stay numbers for
//!   Fluent, so that a message chooses its plural forms on them (`{ $count -> [one] … *[other] …
//!   }`, CLDR's rules for the language). Fluent's own `NUMBER()` is not locale-aware here: never
//!   used.
//! - **No bidi isolation**: Fluent would put U+2068/U+2069 around every variable, which the fonts
//!   do not have; the six languages are all written left to right.
//! - **Bundles** are parsed on demand and shared by the screen and Web workers. On the board,
//!   keep the two most recently used languages. Each parse tree takes about half a MiB of
//!   memory that the engines also need.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::types::{FluentNumber, FluentNumberOptions};
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use fluent_syntax::ast;

mod checked;
mod openings;
mod variables;

pub use checked::check_message;

/// A language of the device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Language {
    /// English, the reference: every message is in its file.
    #[default]
    En,
    Fr,
    De,
    Nl,
    Es,
    It,
}

/// What the device knows of a language, in [`Language`]'s order.
struct Locale {
    language: Language,
    /// Its code in the preferences, and its tag for Fluent's plural rules (ISO 639-1).
    code: &'static str,
    /// Its own name, as the language's row lists it: "English", "Français".
    name: &'static str,
    /// Its Fluent file.
    #[cfg(not(packed_assets))]
    source: &'static str,
    /// Its decimal separator: a point in English, a comma in French, German, Dutch, Spanish
    /// and Italian.
    decimal: char,
    /// CLDR's minimum grouping digits: a count's thousands are split from 1 000 when 1, from
    /// 10 000 when 2 (Spanish and Italian write "2789" but "12 345").
    grouping: usize,
}

#[cfg(not(packed_assets))]
macro_rules! messages {
    ($file:literal) => {{
        #[cfg(not(feature = "desktop"))]
        const TEXT: &str = concat!(
            include_str!(concat!("../locales/", $file)),
            "\n",
            include_str!(concat!("../locales/battery/", $file)),
            "\n",
            include_str!(concat!("../locales/books/", $file)),
            "\n",
            include_str!(concat!("../locales/clock/", $file))
        );
        #[cfg(feature = "desktop")]
        const TEXT: &str = concat!(
            include_str!(concat!("../locales/", $file)),
            "\n",
            include_str!(concat!("../locales/battery/", $file)),
            "\n",
            include_str!(concat!("../locales/books/", $file)),
            "\n",
            include_str!(concat!("../locales/clock/", $file)),
            "\n",
            include_str!(concat!("../locales/desktop/", $file))
        );
        TEXT
    }};
}

const LOCALES: [Locale; 6] = [
    Locale {
        language: Language::En,
        code: "en",
        name: "English",
        #[cfg(not(packed_assets))]
        source: messages!("en.ftl"),
        decimal: '.',
        grouping: 1,
    },
    Locale {
        language: Language::Fr,
        code: "fr",
        name: "Français",
        #[cfg(not(packed_assets))]
        source: messages!("fr.ftl"),
        decimal: ',',
        grouping: 1,
    },
    Locale {
        language: Language::De,
        code: "de",
        name: "Deutsch",
        #[cfg(not(packed_assets))]
        source: messages!("de.ftl"),
        decimal: ',',
        grouping: 1,
    },
    Locale {
        language: Language::Nl,
        code: "nl",
        name: "Nederlands",
        #[cfg(not(packed_assets))]
        source: messages!("nl.ftl"),
        decimal: ',',
        grouping: 1,
    },
    Locale {
        language: Language::Es,
        code: "es",
        name: "Español",
        #[cfg(not(packed_assets))]
        source: messages!("es.ftl"),
        decimal: ',',
        grouping: 2,
    },
    Locale {
        language: Language::It,
        code: "it",
        name: "Italiano",
        #[cfg(not(packed_assets))]
        source: messages!("it.ftl"),
        decimal: ',',
        grouping: 2,
    },
];

/// The thousands separator of every language: a no-break space (#178).
const THOUSANDS: char = '\u{a0}';

type Bundle = FluentBundle<FluentResource>;

// Keep source() stable across evictions. Fluent owns its input, so each resident
// bundle has its own copy, released with the parse tree and the message index.
static FILES: OnceLock<[String; LOCALES.len()]> = OnceLock::new();
const RESIDENT: usize = 2;

struct Entry {
    language: Language,
    parsed: OnceLock<Bundle>,
}

impl Entry {
    fn bundle(&self) -> &Bundle {
        self.parsed.get_or_init(|| build(self.language.locale()))
    }
}

fn bundles() -> MutexGuard<'static, Vec<Arc<Entry>>> {
    static BUNDLES: Mutex<Vec<Arc<Entry>>> = Mutex::new(Vec::new());
    // Only the order of the entries is protected. Parsing and formatting
    // happen outside the lock and every entry initialises independently.
    BUNDLES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Publish all validated sources together, in Language::ALL order, before
/// the first screen or network service starts.
pub fn install_sources(files: [String; LOCALES.len()]) {
    assert!(
        bundles().is_empty() && FILES.set(files).is_ok(),
        "the asset task publishes the languages once, before the first translation"
    );
}

impl Language {
    /// Every language, in the order of their list.
    pub const ALL: [Language; LOCALES.len()] = [
        Language::En,
        Language::Fr,
        Language::De,
        Language::Nl,
        Language::Es,
        Language::It,
    ];

    fn locale(self) -> &'static Locale {
        &LOCALES[self as usize]
    }

    /// Its code in the preferences: "en", "fr".
    pub fn code(self) -> &'static str {
        self.locale().code
    }

    /// The language of a code of the preferences, if the device has it.
    pub fn from_code(code: &str) -> Option<Language> {
        LOCALES.iter().find(|l| l.code == code).map(|l| l.language)
    }

    /// The language a browser asks for in its `Accept-Language` header ("fr-FR,fr;q=0.9,
    /// en;q=0.8"): of the languages it lists, the first one of the device's by its preference
    /// (its `q`, then its place), whatever its region; `None` when it lists none of them.
    pub fn from_accept_language(header: &str) -> Option<Language> {
        let mut ranges: Vec<(f32, usize, &str)> = header
            .split(',')
            .enumerate()
            .filter_map(|(place, range)| {
                let mut parts = range.split(';');
                let tag = parts.next()?.trim();
                let q = parts
                    .find_map(|p| p.trim().strip_prefix("q="))
                    .map_or(Some(1.0), |q| q.trim().parse::<f32>().ok())?;
                (q > 0.0 && !tag.is_empty()).then_some((q, place, tag))
            })
            .collect();
        ranges.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        ranges.iter().find_map(|&(_, _, tag)| {
            let primary = tag.split(['-', '_']).next()?;
            LOCALES
                .iter()
                .find(|l| l.code.eq_ignore_ascii_case(primary))
                .map(|l| l.language)
        })
    }

    /// Its own name: "English", "Français".
    pub fn name(self) -> &'static str {
        self.locale().name
    }

    /// Its Fluent file, as embedded.
    pub fn source(self) -> &'static str {
        #[cfg(not(packed_assets))]
        if FILES.get().is_none() {
            return self.locale().source;
        }
        let files = FILES
            .get()
            .expect("the asset task installs the languages before their first use");
        &files[self as usize]
    }

    fn entry(self) -> Arc<Entry> {
        let mut cache = bundles();
        let entry = match cache.iter().position(|e| e.language == self) {
            Some(index) => cache.remove(index),
            None => Arc::new(Entry {
                language: self,
                parsed: OnceLock::new(),
            }),
        };
        // The desktop embeds its sources and can keep all the languages.
        let oldest = if FILES.get().is_some() && cache.len() >= RESIDENT {
            cache.pop()
        } else {
            None
        };
        cache.insert(0, Arc::clone(&entry));
        drop(cache);
        // Freeing the old tree can be slow. A concurrent reader keeps its
        // own reference until its message is complete.
        drop(oldest);
        entry
    }

    /// Whether a parsed bundle for this language is available in the cache.
    pub fn parsed(self) -> bool {
        bundles()
            .iter()
            .any(|e| e.language == self && e.parsed.get().is_some())
    }

    /// Whether its own file has the message `id` (without English's in its place).
    pub fn has(self, id: &str) -> bool {
        self.entry()
            .bundle()
            .get_message(id)
            .is_some_and(|m| m.value().is_some())
    }

    /// Its file's messages, as parsed (without its comments).
    fn messages(self) -> impl Iterator<Item = ast::Message<&'static str>> {
        let resource = fluent_syntax::parser::parse_runtime(self.source())
            .unwrap_or_else(|(resource, _)| resource);
        resource.body.into_iter().filter_map(|entry| match entry {
            ast::Entry::Message(m) => Some(m),
            _ => None,
        })
    }

    /// The ids of the messages of its own file, in their order.
    pub fn ids(self) -> Vec<&'static str> {
        self.messages().map(|m| m.id.name).collect()
    }

    /// Its file's messages, each with its variables.
    pub fn variables(self) -> Vec<(&'static str, BTreeSet<&'static str>)> {
        self.messages()
            .filter_map(|m| Some((m.id.name, variables::of(m.value.as_ref()?))))
            .collect()
    }

    /// Every piece of text its file's messages write, in every variant: what the screens' fonts
    /// must draw, besides the variables.
    pub fn literals(self) -> Vec<&'static str> {
        fn walk(pattern: &ast::Pattern<&'static str>, out: &mut Vec<&'static str>) {
            for element in &pattern.elements {
                match element {
                    ast::PatternElement::TextElement { value } => out.push(value),
                    ast::PatternElement::Placeable { expression } => {
                        expression_texts(expression, out);
                    }
                }
            }
        }
        fn expression_texts(
            expression: &ast::Expression<&'static str>,
            out: &mut Vec<&'static str>,
        ) {
            match expression {
                ast::Expression::Select { variants, .. } => {
                    for variant in variants {
                        walk(&variant.value, out);
                    }
                }
                ast::Expression::Inline(ast::InlineExpression::StringLiteral { value }) => {
                    out.push(value);
                }
                ast::Expression::Inline(ast::InlineExpression::Placeable { expression }) => {
                    expression_texts(expression, out);
                }
                ast::Expression::Inline(_) => {}
            }
        }
        let mut out = self.opening_names().to_vec();
        for message in self.messages() {
            if let Some(value) = &message.value {
                walk(value, &mut out);
            }
        }
        out
    }

    /// A message without variables.
    pub fn text(self, id: &str) -> String {
        self.format(id, &[])
    }

    /// A message with its variables, by their names: `("ssid", Arg::Text("Home"))`.
    pub fn format(self, id: &str, args: &[(&str, Arg<'_>)]) -> String {
        let args = (!args.is_empty()).then(|| {
            let mut fluent = FluentArgs::with_capacity(args.len());
            for (name, value) in args {
                fluent.set(*name, value.to_fluent());
            }
            fluent
        });
        self.formatted(id, args.as_ref())
            .or_else(|| {
                (self != Language::En)
                    .then(|| Language::En.formatted(id, args.as_ref()))
                    .flatten()
            })
            .unwrap_or_else(|| {
                debug_assert!(false, "no message {id}");
                id.to_string()
            })
    }

    /// The message in this language's own file.
    fn formatted(self, id: &str, args: Option<&FluentArgs<'_>>) -> Option<String> {
        let entry = self.entry();
        let bundle = entry.bundle();
        let pattern = bundle.get_message(id)?.value()?;
        let mut errors = Vec::new();
        let text = bundle.format_pattern(pattern, args, &mut errors);
        debug_assert!(errors.is_empty(), "{}: {id}: {errors:?}", self.code());
        Some(text.into_owned())
    }

    /// A count as the language writes it, its thousands split: "12 345".
    pub fn thousands(self, n: u64) -> String {
        let locale = self.locale();
        write_number(n as f64, 0, locale.grouping, locale.decimal)
    }

    /// A number with `places` decimals, as the language writes it: "0.25", "0,25".
    pub fn decimal(self, value: f64, places: usize) -> String {
        write_number(value, places, 0, self.locale().decimal)
    }
}

/// A message's variable. Every number chooses a message's plural forms (`[one]`, `[other]`…);
/// only a [`Arg::Count`] also chooses an exact variant (`[0]`): Fluent compares a number with
/// such a key together with its formatting options, which only a count leaves as Fluent's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arg<'a> {
    Text(&'a str),
    /// A number written as it is, its digits not grouped: a rating, a year, a level, a move's
    /// number ("1500").
    Number(i64),
    /// A count of things, its thousands split: "12 345 games".
    Count(u64),
    /// A number with this many decimals.
    Decimal(f64, usize),
}

impl<'a> From<&'a str> for Arg<'a> {
    fn from(text: &'a str) -> Arg<'a> {
        Arg::Text(text)
    }
}

impl<'a> From<&'a String> for Arg<'a> {
    fn from(text: &'a String) -> Arg<'a> {
        Arg::Text(text)
    }
}

macro_rules! numbers {
    ($($t:ty),*) => {
        $(impl From<$t> for Arg<'_> {
            fn from(n: $t) -> Self {
                Arg::Number(i64::from(n))
            }
        })*
    };
}

numbers!(u8, u16, u32, i8, i16, i32, i64);

impl From<usize> for Arg<'_> {
    fn from(n: usize) -> Self {
        Arg::Number(i64::try_from(n).unwrap_or(i64::MAX))
    }
}

impl<'a> Arg<'a> {
    fn to_fluent(self) -> FluentValue<'a> {
        let number = |value: f64, grouped: bool, places: Option<usize>| {
            FluentValue::Number(FluentNumber::new(
                value,
                FluentNumberOptions {
                    use_grouping: grouped,
                    minimum_fraction_digits: places,
                    maximum_fraction_digits: places,
                    ..FluentNumberOptions::default()
                },
            ))
        };
        match self {
            Arg::Text(text) => FluentValue::from(text),
            Arg::Number(n) => number(n as f64, false, None),
            // Fluent's own options (grouping is its default), for `[0]` to match.
            Arg::Count(n) => FluentValue::from(n as f64),
            Arg::Decimal(value, places) => number(value, false, Some(places)),
        }
    }
}

/// The language's bundle: its file, its plural rules, its numbers.
fn build(locale: &Locale) -> Bundle {
    let tag = locale.code.parse().unwrap_or_default();
    let mut bundle = Bundle::new_concurrent(vec![tag]);
    bundle.set_use_isolating(false);
    bundle.set_formatter(Some(match (locale.decimal, locale.grouping) {
        ('.', _) => number::<_, '.', 1>,
        (_, 2) => number::<_, ',', 2>,
        _ => number::<_, ',', 1>,
    }));
    let resource = FluentResource::try_new(locale.language.source().to_owned()).unwrap_or_else(
        |(resource, errors)| {
            debug_assert!(false, "invalid Fluent file: {errors:?}");
            resource
        },
    );
    if let Err(errors) = bundle.add_resource(resource) {
        debug_assert!(false, "{}.ftl: {errors:?}", locale.code);
    }
    bundle
}

/// Fluent's numbers, written as the language writes them (the bundle's formatter): `DECIMAL`
/// its decimal separator, `GROUPING` its minimum grouping digits.
fn number<M, const DECIMAL: char, const GROUPING: usize>(
    value: &FluentValue<'_>,
    _: &M,
) -> Option<String> {
    match value {
        FluentValue::Number(n) => Some(write_number(
            n.value,
            n.options.minimum_fraction_digits.unwrap_or(0),
            if n.options.use_grouping { GROUPING } else { 0 },
            DECIMAL,
        )),
        _ => None,
    }
}

/// `value` with `places` decimals after `decimal`, its thousands split when it has at least
/// `grouping` digits before its last three (never when 0).
fn write_number(value: f64, places: usize, grouping: usize, decimal: char) -> String {
    let digits = format!("{:.*}", places, value.abs());
    let (whole, fraction) = digits.split_once('.').unwrap_or((&digits, ""));
    let grouped = grouping > 0 && whole.len() >= 3 + grouping;
    let mut out = String::new();
    if value < 0.0 && digits.chars().any(|c| c.is_ascii_digit() && c != '0') {
        out.push('-');
    }
    for (i, c) in whole.chars().enumerate() {
        if grouped && i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(THOUSANDS);
        }
        out.push(c);
    }
    if !fraction.is_empty() {
        out.push(decimal);
        out.push_str(fraction);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_parses_and_has_every_message_of_english() {
        let english = Language::En.ids();
        for language in Language::ALL {
            let code = language.code();
            if let Err((_, errors)) = fluent_syntax::parser::parse(language.source()) {
                panic!("{code}.ftl: {errors:?}");
            }
            let mut bundle = FluentBundle::new_concurrent(Vec::new());
            let resource = FluentResource::try_new(language.source().to_string())
                .unwrap_or_else(|(_, errors)| panic!("{code}.ftl: {errors:?}"));
            if let Err(errors) = bundle.add_resource(resource) {
                panic!("{code}.ftl: {errors:?}");
            }
            let ids = language.ids();
            let missing: Vec<_> = english.iter().filter(|id| !ids.contains(id)).collect();
            assert!(missing.is_empty(), "{code}.ftl lacks {missing:?}");
            let unknown: Vec<_> = ids.iter().filter(|id| !english.contains(id)).collect();
            assert!(
                unknown.is_empty(),
                "{code}.ftl has {unknown:?}, not in en.ftl"
            );
            assert_eq!(Language::from_code(code), Some(language));
        }
        assert_eq!(Language::from_code("xx"), None);
    }

    /// The variables of a message are the same in the six languages.
    #[test]
    fn every_file_takes_the_variables_of_english() {
        let english = Language::En.variables();
        for language in Language::ALL {
            let theirs: std::collections::BTreeMap<_, _> =
                language.variables().into_iter().collect();
            for (id, variables) in &english {
                assert_eq!(theirs.get(id), Some(variables), "{}: {id}", language.code());
            }
        }
    }

    #[test]
    fn messages_take_their_variables_without_isolation_marks() {
        let en = Language::En;
        let text = en.format("connecting-to", &[("ssid", "Home".into())]);
        assert!(text.contains("Home"));
        assert!(!text.contains(['\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}']));
        assert_eq!(text, message!(en, "connecting-to", ssid = "Home"));
        // A line break of the file is one of the text.
        assert_eq!(en.text("set-up-hint").lines().count(), 2);
    }

    #[test]
    fn numbers_are_written_as_the_language_writes_them() {
        let en = Language::En;
        assert_eq!(en.thousands(12_345), "12\u{a0}345");
        assert_eq!(en.thousands(999), "999");
        assert_eq!(en.decimal(-0.25, 2), "-0.25");
        assert_eq!(en.decimal(-0.001, 2), "0.00");
        assert_eq!(write_number(1234.5, 1, 1, ','), "1\u{a0}234,5");
        // Spanish and Italian split from 10 000.
        for (language, small) in [
            (Language::En, "2\u{a0}789"),
            (Language::Fr, "2\u{a0}789"),
            (Language::De, "2\u{a0}789"),
            (Language::Nl, "2\u{a0}789"),
            (Language::Es, "2789"),
            (Language::It, "2789"),
        ] {
            let code = language.code();
            assert_eq!(language.thousands(2789), small, "{code}");
            assert_eq!(language.thousands(12_345), "12\u{a0}345", "{code}");
            let quarter = if language == Language::En {
                "0.25"
            } else {
                "0,25"
            };
            assert_eq!(language.decimal(0.25, 2), quarter, "{code}");
            // A count in a message is written so; a rating or a year is never split.
            let games = message!(language, "games", count = Arg::Count(2789));
            assert!(games.contains(small), "{code}: {games}");
            let rated = message!(language, "you-rated", elo = 1720);
            assert!(rated.contains("1720"), "{code}: {rated}");
        }
        let percent = message!(en, "percent", percent = Arg::Decimal(37.6, 0));
        assert!(percent.contains("38"));
    }

    /// Each language chooses its plural forms by CLDR's rules: how it writes them is kept in a
    /// snapshot. Fluent's plural rules are CLDR 37's, older than the `many` of French, Spanish
    /// and Italian millions ("1 000 000 de parties"): those files' `[many]` variants wait for a
    /// newer `intl_pluralrules`.
    #[test]
    fn every_language_chooses_its_plurals() {
        let mut written = String::new();
        for language in Language::ALL {
            for count in [0, 1, 2, 3, 41, 12_345, 1_000_000] {
                let count = Arg::Count(count);
                for text in [
                    message!(language, "maker-programs", count = count),
                    message!(language, "maker-programs-on-card", count = count),
                    message!(language, "note-taken-back", count = count),
                    message!(language, "games", count = count),
                ] {
                    written.push_str(language.code());
                    written.push_str(": ");
                    written.push_str(&text);
                    written.push('\n');
                }
            }
        }
        insta::assert_snapshot!(written);
    }

    /// A phone's languages, by its browser's preference: the first one the device has.
    #[test]
    fn finds_the_language_a_browser_asks_for() {
        let asked = Language::from_accept_language;
        assert_eq!(
            asked("fr-FR,fr;q=0.9,en-US;q=0.8,en;q=0.7"),
            Some(Language::Fr)
        );
        assert_eq!(asked("de-CH"), Some(Language::De));
        assert_eq!(asked("es_419"), Some(Language::Es));
        // A language the device lacks gives way to the next one listed.
        assert_eq!(
            asked("pt-BR,pt;q=0.9,it;q=0.5,en;q=0.4"),
            Some(Language::It)
        );
        // By preference, not by place; a refused one never.
        assert_eq!(asked("en;q=0.5, nl"), Some(Language::Nl));
        assert_eq!(asked("NL;q=0, de;q=0.1"), Some(Language::De));
        assert_eq!(asked("pt-BR, ja"), None);
        assert_eq!(asked("*"), None);
        assert_eq!(asked(""), None);
    }

    #[test]
    fn a_select_writes_the_variant_of_its_key() {
        let en = Language::En;
        let detail = |side| message!(en, "interrupted-detail", move = 12, side = side);
        assert_ne!(detail("white"), detail("black"));
        let programs = |n| message!(en, "maker-programs-on-card", count = Arg::Count(n));
        // The exact variant [0], then [one] and [other].
        assert!(!programs(0).contains('0') && programs(2).contains('2'));
        let programs = |n| message!(en, "maker-programs", count = Arg::Count(n));
        assert_ne!(programs(1), programs(2).replace('2', "1"));
    }

    #[test]
    fn the_literals_are_the_messages_texts() {
        let en = Language::En;
        let literals = en.literals();
        assert!(literals.contains(&en.text("new-game").as_str()));
        // In a select's variants too.
        let program = message!(en, "maker-programs", count = Arg::Count(1));
        assert!(literals.contains(&program.as_str()));
        assert!(literals.iter().all(|t| !t.contains("new-game")));
    }
}
