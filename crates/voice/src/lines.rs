//! What is read: the page's lines, in its order (`session.js`, `script`).

use femtochess_i18n::Language;
use serde_json::Value;

/// The guides' lines in every language (`tools/voice-commands/guides.py` writes them).
const LINES: &str = include_str!("../../../tools/installer/voice/lines.json");
/// The lists of moves, one of which is read.
pub const LISTS: [&str; 4] = ["A", "B", "C", "D"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Line,
    /// A text of some thirty seconds.
    Talk,
    /// The room, nobody speaking.
    Silence,
}

impl Kind {
    /// As the page's files name it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Line => "line",
            Kind::Talk => "talk",
            Kind::Silence => "silence",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Its part, from 0, and the part's name: "Part 3: moves".
    pub part: usize,
    pub title: String,
    pub text: String,
    /// How it is said, its digits in words; empty when it is as written.
    pub said: String,
    pub kind: Kind,
}

/// A language's lines, and the whole of the reader's agreement.
#[derive(Clone, Debug)]
pub struct Script {
    pub lines: Vec<Line>,
    pub agreement: Vec<String>,
}

impl Script {
    pub fn new(language: Language, list: &str) -> Script {
        // The file is the program's own: the tests read it whole.
        let all: Value = serde_json::from_str(LINES).unwrap_or_default();
        let of = &all[language.code()];
        let texts = |value: &Value| -> Vec<String> {
            let list = value.as_array().into_iter().flatten();
            list.filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        };
        let digits = texts(&of["digits"]);
        let sections = [
            (texts(&of["words"]), Kind::Line),
            (texts(&of["commands"]), Kind::Line),
            (texts(&of["lists"][list]), Kind::Line),
            (texts(&of["femto"]), Kind::Line),
            (
                vec![of["talk"].as_str().unwrap_or_default().to_string()],
                Kind::Talk,
            ),
            (vec![String::new()], Kind::Silence),
        ];
        let titles = texts(&of["parts"]);
        let mut lines = Vec::new();
        for (part, ((texts, kind), title)) in sections.into_iter().zip(titles).enumerate() {
            lines.extend(texts.into_iter().map(|text| Line {
                part,
                title: title.clone(),
                said: match kind {
                    Kind::Line => said(&text, &digits),
                    _ => String::new(),
                },
                text,
                kind,
            }));
        }
        Script {
            lines,
            agreement: texts(&of["agreement"]),
        }
    }
}

/// "knight f3" is said "knight f three".
fn said(text: &str, digits: &[String]) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let word = c
            .to_digit(10)
            .and_then(|d| digits.get((d as usize).wrapping_sub(1)));
        match word {
            Some(word) => {
                if out.chars().next_back().is_some_and(|c| c != ' ') {
                    out.push(' ');
                }
                out.push_str(word);
            }
            None => out.push(c),
        }
    }
    if out == text { String::new() } else { out }
}

/// A text for a file's name: "échec" is "echec".
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            'à' | 'á' | 'â' | 'ä' => "a",
            'ç' => "c",
            'è' | 'é' | 'ê' | 'ë' => "e",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'ñ' => "n",
            'ò' | 'ó' | 'ô' | 'ö' => "o",
            'ù' | 'ú' | 'û' | 'ü' => "u",
            'ß' => "ss",
            c if c.is_ascii_alphanumeric() => {
                out.push(c);
                continue;
            }
            _ if out.is_empty() || out.ends_with('-') => "",
            _ => "-",
        };
        out.push_str(plain);
    }
    out.truncate(40);
    out.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_its_lines() {
        for language in Language::ALL {
            for list in LISTS {
                let script = Script::new(language, list);
                assert_eq!(script.lines.len(), 89, "{} {list}", language.code());
                assert_eq!(script.agreement.len(), 3);
                assert!(
                    script
                        .lines
                        .iter()
                        .all(|l| l.kind == Kind::Silence || !l.text.is_empty())
                );
                assert_eq!(script.lines[88].part, 5);
            }
        }
    }

    #[test]
    fn said_and_named() {
        let digits: Vec<String> = ["un", "deux", "trois", "quatre", "cinq"]
            .map(Into::into)
            .into();
        assert_eq!(said("dame Charlie 5", &digits), "dame Charlie cinq");
        assert_eq!(said("cavalier g f3", &digits), "cavalier g f trois");
        assert_eq!(said("3", &digits), "trois");
        assert_eq!(said("petit roque", &digits), "");
        assert_eq!(slug("Läufer schlägt Echo 4"), "laufer-schlagt-echo-4");
        assert_eq!(slug("¿dónde está la dama?"), "donde-esta-la-dama");
    }
}
