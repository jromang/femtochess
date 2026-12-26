//! What the card and the device give the screens to choose from: the opponents, the machines, the
//! voices, the books, the openings' names.

use femtochess_core::books::Books;
use femtochess_core::openings::{Opening, Openings};
use femtochess_core::preferences::{Opponent, Preferences, VINTAGE};
use femtochess_core::session::Session;
use femtochess_platform::Part;

use crate::{CardVoice, SharedPuzzles, SharedTree, Ui, VintageModule, settings, text};

/// What there is to choose from.
#[derive(Clone, Debug)]
pub(crate) struct Card {
    /// The opponents that the board itself can offer now.
    pub(crate) available: Vec<Opponent>,
    /// Maia's weights are there: the human-like opponent is Maia (the provisional engine
    /// otherwise).
    pub(crate) maia: bool,
    /// The historical programs offered (names of [`VINTAGE`]).
    pub(crate) vintages: Vec<String>,
    pub(crate) vintage_modules: Vec<VintageModule>,
    /// The voices on the card, by their packs' names.
    pub(crate) voices: Vec<CardVoice>,
    /// The engines' opening books.
    pub(crate) books: Books,
    /// The openings' names.
    pub(crate) openings: Openings,
    /// The opening tree, and what it holds.
    pub(crate) tree: Option<(SharedTree, femtochess_otree::Header)>,
    pub(crate) puzzles: Option<SharedPuzzles>,
}

impl Card {
    /// Before the card is read.
    pub(crate) fn new(available: Vec<Opponent>) -> Card {
        Card {
            available,
            maia: true,
            vintages: VINTAGE[..2].iter().map(ToString::to_string).collect(),
            vintage_modules: Vec::new(),
            voices: Vec::new(),
            books: Books::default(),
            openings: Openings::default(),
            tree: None,
            puzzles: None,
        }
    }
}

impl Ui {
    pub fn books(&self) -> &Books {
        &self.card.books
    }

    pub fn voice_index(&self) -> usize {
        settings::voices_in(&self.card.voices, self.language().code())
            .position(|v| Some(&v.pack) == self.prefs.voice.as_ref())
            .map_or(0, |i| i + 1)
    }

    pub fn voice_choices(&self) -> Vec<&str> {
        settings::voices_in(&self.card.voices, self.language().code())
            .map(|v| v.name.as_str())
            .collect()
    }

    pub fn installed_programs(&self) -> &[String] {
        &self.card.vintages
    }

    /// The opening names.
    pub fn openings(&self) -> &Openings {
        &self.card.openings
    }

    /// The name of the game's opening, if it has one.
    pub fn opening(&self, session: &Session) -> Option<&Opening> {
        self.card.openings.of_game(session.game().positions())
    }

    /// Whether `opponent` can be chosen: those the board has, and Gaia's place when a computer
    /// of the network serves an engine (with the network).
    pub(crate) fn offers(&self, opponent: Opponent) -> bool {
        self.card.available.contains(&opponent)
            || (opponent == Opponent::Strong
                && self.prefs.computer.is_some()
                && self.missing(Part::Wifi).is_none())
    }

    /// The opponent that plays: the preferences', or the human-like one in place of the strong
    /// one the device cannot offer now (the preferences keep it).
    pub(crate) fn plays(&self) -> Opponent {
        if self.offers(self.prefs.opponent) {
            self.prefs.opponent
        } else {
            Opponent::HumanLike
        }
    }

    pub fn offered(&self) -> Vec<Opponent> {
        [Opponent::HumanLike, Opponent::Strong, Opponent::Vintage]
            .into_iter()
            .filter(|&o| self.offers(o))
            .collect()
    }

    /// "Maia 1500", "Gaia", "MicroChess 1976".
    pub(crate) fn opponent_name(&self, prefs: &Preferences) -> String {
        match prefs.opponent {
            Opponent::HumanLike => text::maia(prefs.elo),
            Opponent::Strong => text::GAIA.to_string(),
            Opponent::Vintage => text::vintage_name(&prefs.vintage).to_string(),
        }
    }
}
