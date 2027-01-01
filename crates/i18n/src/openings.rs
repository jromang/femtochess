//! Opening families are identified by their English name on the card. A single ECO code can
//! cover unrelated openings, and one family can span many codes.

use crate::Language;

struct Catalogue {
    code: &'static str,
    /// Every language follows the same order, sorted by the card's English family name.
    names: &'static [&'static str],
}

const CATALOGUES: &[Catalogue] = include!(concat!(env!("OUT_DIR"), "/openings.rs"));

impl Language {
    pub(super) fn opening_names(self) -> &'static [&'static str] {
        CATALOGUES
            .iter()
            .find(|c| c.code == self.code())
            .map_or(&[], |c| c.names)
    }

    /// A known family, in the card's English where the catalogue lacks a translation.
    /// Unrecognised names are left to the caller so a custom card keeps its own wording.
    pub fn opening_family(self, english: &str) -> Option<&'static str> {
        match Self::En.opening_names().binary_search(&english) {
            Ok(index) => self.opening_names().get(index).copied(),
            Err(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_language_has_a_catalogue_with_the_same_families() {
        for lang in Language::ALL {
            let names = lang.opening_names();
            assert!(!names.is_empty());
            assert_eq!(names.len(), Language::En.opening_names().len());
            for (english, local) in Language::En.opening_names().iter().zip(names) {
                assert_eq!(lang.opening_family(english), Some(*local));
            }
        }
    }
}
