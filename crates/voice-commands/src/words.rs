//! The words of each language, as the training names them (`train.py`, `Words`).

use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

use femtochess_i18n::Language;
use serde::Deserialize;

/// The lines read aloud in every language (`tools/voice-commands/guides.py` writes them): the
/// names of the pieces and the orders are taken from there, so that what is recorded, trained and
/// understood is the same.
pub const LINES: &str = include_str!("../../../tools/installer/voice/lines.json");

/// What of a language's lines names the moves and the orders.
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct Lines {
    pub(crate) digits: Vec<String>,
    pub(crate) words: Vec<String>,
    pub(crate) commands: Vec<String>,
}

/// Every word that a language's network has to know, once each.
pub fn words(language: Language) -> BTreeSet<String> {
    let lines = Lines::of(language);
    let phrases = lines.words.iter().chain(&lines.commands);
    phrases.flat_map(|phrase| lines.split(phrase)).collect()
}

impl Lines {
    /// A language's, read once.
    pub(crate) fn of(language: Language) -> &'static Lines {
        static READ: OnceLock<HashMap<String, Lines>> = OnceLock::new();
        static NONE: Lines = Lines {
            digits: Vec::new(),
            words: Vec::new(),
            commands: Vec::new(),
        };
        // The file is the program's own: the tests read it whole.
        let all = READ.get_or_init(|| serde_json::from_str(LINES).unwrap_or_default());
        all.get(language.code()).unwrap_or(&NONE)
    }

    /// The words of `text`, in small letters: a square is two of them ("f", "3"), and a number is
    /// its digit however it is written ("trois" is "3").
    pub(crate) fn split(&self, text: &str) -> Vec<String> {
        let text = text.to_lowercase();
        let mut words = Vec::new();
        for word in text.split(|c: char| !(c.is_alphanumeric() || is_joint(c))) {
            let word = word.trim_matches(is_joint);
            let mut square = word.chars();
            if let (Some(file @ 'a'..='h'), Some(rank @ '1'..='8'), None) =
                (square.next(), square.next(), square.next())
            {
                words.extend([file.to_string(), rank.to_string()]);
            } else if let Some(digit) = self.digits.iter().position(|digit| digit == word) {
                words.push((digit + 1).to_string());
            } else if !word.is_empty() {
                words.push(word.to_string());
            }
        }
        words
    }
}

/// What holds the parts of a word together: "j'abandonne", "donne-moi".
fn is_joint(c: char) -> bool {
    matches!(c, '\'' | '’' | '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_its_words() {
        for language in Language::ALL {
            let lines = Lines::of(language);
            let sizes = (lines.digits.len(), lines.words.len(), lines.commands.len());
            assert_eq!(sizes, (8, 33, 20), "{language:?}");
        }
    }

    #[test]
    fn a_phrase_in_words() {
        let split = |language, text| Lines::of(language).split(text).join("|");
        assert_eq!(split(Language::Fr, "cavalier g f3"), "cavalier|g|f|3");
        assert_eq!(split(Language::Fr, "J'abandonne !"), "j'abandonne");
        assert_eq!(
            split(Language::Fr, "donne-moi un indice"),
            "donne-moi|1|indice"
        );
        assert_eq!(split(Language::En, "Echo three, check"), "echo|3|check");
        assert_eq!(
            split(Language::De, "Läufer schlägt b2"),
            "läufer|schlägt|b|2"
        );
        assert_eq!(
            split(Language::Es, "¿dónde está la dama?"),
            "dónde|está|la|dama"
        );
    }
}
