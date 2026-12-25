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
//! - **Bundles** are built once per language, when it is first used, and shared by every thread
//!   (the screen's, and the threads that serve the phone's pages): only the languages in use are
//!   ever parsed.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::types::{FluentNumber, FluentNumberOptions};
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use fluent_syntax::ast;

mod checked;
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
    source: &'static str,
    /// Its decimal separator: a point in English, a comma in French, German, Dutch, Spanish
    /// and Italian.
    decimal: char,
    /// CLDR's minimum grouping digits: a count's thousands are split from 1 000 when 1, from
    /// 10 000 when 2 (Spanish and Italian write "2789" but "12 345").
    grouping: usize,
}

const LOCALES: [Locale; 6] = [
    Locale {
        language: Language::En,
        code: "en",
        name: "English",
        source: include_str!("../locales/en.ftl"),
        decimal: '.',
        grouping: 1,
    },
    Locale {
        language: Language::Fr,
        code: "fr",
        name: "Français",
        source: include_str!("../locales/fr.ftl"),
        decimal: ',',
        grouping: 1,
    },
    Locale {
        language: Language::De,
        code: "de",
        name: "Deutsch",
        source: include_str!("../locales/de.ftl"),
        decimal: ',',
        grouping: 1,
    },
    Locale {
        language: Language::Nl,
        code: "nl",
        name: "Nederlands",
        source: include_str!("../locales/nl.ftl"),
        decimal: ',',
        grouping: 1,
    },
    Locale {
        language: Language::Es,
        code: "es",
        name: "Español",
        source: include_str!("../locales/es.ftl"),
        decimal: ',',
        grouping: 2,
    },
    Locale {
        language: Language::It,
        code: "it",
        name: "Italiano",
        source: include_str!("../locales/it.ftl"),
        decimal: ',',
        grouping: 2,
    },
];

/// The thousands separator of every language: a no-break space (#178).
const THOUSANDS: char = '\u{a0}';

type Bundle = FluentBundle<FluentResource>;

/// Each language's bundle, built on its first use.
static BUNDLES: [OnceLock<Bundle>; LOCALES.len()] = [const { OnceLock::new() }; LOCALES.len()];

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
        self.locale().source
    }

    fn bundle(self) -> &'static Bundle {
        BUNDLES[self as usize].get_or_init(|| build(self.locale()))
    }

    /// Whether its bundle was built in this process: the tests see that only the language in
    /// use ever is.
    pub fn parsed(self) -> bool {
        BUNDLES[self as usize].get().is_some()
    }

    /// Whether its own file has the message `id` (without English's in its place).
    pub fn has(self, id: &str) -> bool {
        self.bundle()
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
        let mut out = Vec::new();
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
        let bundle = self.bundle();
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
    let resource =
        FluentResource::try_new(locale.source.to_string()).unwrap_or_else(|(resource, errors)| {
            debug_assert!(false, "{}.ftl: {errors:?}", locale.code);
            resource
        });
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
            let mut bundle = Bundle::new_concurrent(Vec::new());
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

    #[test]
    fn messages_take_their_variables_without_isolation_marks() {
        let en = Language::En;
        assert_eq!(en.text("new-game"), "New game");
        assert_eq!(
            en.format("connecting-to", &[("ssid", "Home".into())]),
            "Connecting to “Home”…"
        );
        assert_eq!(
            en.text("set-up-hint"),
            "Start position: you play White.\nTurned round: you play Black."
        );
        assert_eq!(
            en.format("book-chosen-not-for-maia", &[("name", "Varied".into())]),
            "Book: Varied (not used by Maia)"
        );
    }

    #[test]
    fn counts_choose_their_plural_form_and_numbers_are_written_as_the_language_writes_them() {
        let en = Language::En;
        let programs = |n: u64| en.format("maker-programs", &[("count", Arg::Count(n))]);
        assert_eq!(programs(1), "1 program");
        assert_eq!(programs(41), "41 programs");
        let on_card = |n: u64| en.format("maker-programs-on-card", &[("count", Arg::Count(n))]);
        assert_eq!(on_card(0), "none on the card");
        assert_eq!(on_card(1), "1 on the card");
        assert_eq!(
            en.format("games", &[("count", Arg::Count(1_234_567))]),
            "1\u{a0}234\u{a0}567 games"
        );
        // A rating or a year is not grouped.
        assert_eq!(en.format("you-rated", &[("elo", 1720.into())]), "you 1720");
        assert_eq!(
            en.format("percent", &[("percent", Arg::Decimal(37.6, 0))]),
            "38%"
        );
        assert_eq!(en.thousands(12_345), "12\u{a0}345");
        assert_eq!(en.thousands(999), "999");
        assert_eq!(en.decimal(-0.25, 2), "-0.25");
        assert_eq!(en.decimal(-0.001, 2), "0.00");
        assert_eq!(write_number(1234.5, 1, 1, ','), "1\u{a0}234,5");
    }

    /// Each language chooses its plural forms by CLDR's rules, and writes its numbers its way:
    /// the decimal comma, the thousands split from as many digits as CLDR says. Fluent's plural
    /// rules are CLDR 37's, older than the `many` of French, Spanish and Italian millions ("1 000
    /// 000 de parties"): those files' `[many]` variants wait for a newer `intl_pluralrules`.
    #[test]
    #[expect(clippy::too_many_lines, reason = "a table of expectations")]
    fn every_language_chooses_its_plurals_and_writes_its_numbers() {
        let nbsp = '\u{a0}';
        let cases: [(Language, [&str; 4], &str, [&str; 3]); 6] = [
            (
                Language::En,
                [
                    "1 program",
                    "2 programs",
                    "One move taken back",
                    "3 moves taken back",
                ],
                "0.25",
                ["2 789 games", "12 345 games", "1 000 000 games"],
            ),
            (
                Language::Fr,
                [
                    "1 programme",
                    "2 programmes",
                    "Un coup repris",
                    "3 coups repris",
                ],
                "0,25",
                ["2 789 parties", "12 345 parties", "1 000 000 parties"],
            ),
            (
                Language::De,
                [
                    "1 Programm",
                    "2 Programme",
                    "Ein Zug zurückgenommen",
                    "3 Züge zurückgenommen",
                ],
                "0,25",
                ["2 789 Partien", "12 345 Partien", "1 000 000 Partien"],
            ),
            (
                Language::Nl,
                [
                    "1 programma",
                    "2 programma's",
                    "Eén zet teruggenomen",
                    "3 zetten teruggenomen",
                ],
                "0,25",
                ["2 789 partijen", "12 345 partijen", "1 000 000 partijen"],
            ),
            (
                Language::Es,
                [
                    "1 programa",
                    "2 programas",
                    "Una jugada deshecha",
                    "3 jugadas deshechas",
                ],
                "0,25",
                ["2789 partidas", "12 345 partidas", "1 000 000 partidas"],
            ),
            (
                Language::It,
                [
                    "1 programma",
                    "2 programmi",
                    "Una mossa annullata",
                    "3 mosse annullate",
                ],
                "0,25",
                ["2789 partite", "12 345 partite", "1 000 000 partite"],
            ),
        ];
        for (language, plurals, quarter, games) in cases {
            let code = language.code();
            let programs = |n| language.format("maker-programs", &[("count", Arg::Count(n))]);
            let back = |n| language.format("note-taken-back", &[("count", Arg::Count(n))]);
            assert_eq!(
                [programs(1), programs(2), back(1), back(3)],
                plurals,
                "{code}"
            );
            assert_eq!(language.decimal(0.25, 2), quarter, "{code}");
            // Every space shown as " ": the thousands' are no-break spaces, checked below.
            let written: Vec<String> = [2789, 12_345, 1_000_000]
                .iter()
                .map(|&n| {
                    language
                        .format("games", &[("count", Arg::Count(n))])
                        .replace(nbsp, " ")
                })
                .collect();
            assert_eq!(written, games, "{code}");
            assert_eq!(language.thousands(12_345), "12\u{a0}345", "{code}");
            assert_eq!(
                language.thousands(2789),
                if language.locale().grouping == 1 {
                    "2\u{a0}789"
                } else {
                    "2789"
                },
                "{code}"
            );
            // A rating or a year is never split.
            assert!(
                language
                    .format("you-rated", &[("elo", 1720.into())])
                    .contains("1720"),
                "{code}"
            );
        }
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
        let detail = |side| {
            en.format(
                "interrupted-detail",
                &[("move", 12.into()), ("side", Arg::Text(side))],
            )
        };
        assert_eq!(detail("white"), "Move 12 · you play White");
        assert_eq!(detail("black"), "Move 12 · you play Black");
        assert_eq!(
            en.format("spoken-promotes", &[("piece", "rook".into())]),
            ", promotes to rook"
        );
    }

    #[test]
    fn the_literals_are_the_messages_texts() {
        let literals = Language::En.literals();
        assert!(literals.contains(&"New game"));
        // In a select's variants too.
        assert!(literals.contains(&"1 program"));
        assert!(literals.iter().all(|t| !t.contains("new-game")));
    }
}
