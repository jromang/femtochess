//! What the card and the device give the screens to choose from: the opponents, the machines, the
//! voices, the books, the openings' names.

use femtochess_core::books::Books;
use femtochess_core::openings::{Opening, Openings};
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::Session;
use femtochess_platform::Part;

use crate::{CardVoice, Ui, VintageModule, settings, text};

impl Ui {
    /// The opening books on the card, as `books.ini` lists them.
    pub fn set_books(&mut self, books: Books) {
        self.books = books;
    }

    pub fn books(&self) -> &Books {
        &self.books
    }

    /// The voices on the card, by their packs' names: the settings offer the language's.
    pub fn set_voices(&mut self, voices: Vec<CardVoice>) {
        self.voices = voices;
    }

    pub fn voice_index(&self) -> usize {
        settings::voices_in(&self.voices, self.language().code())
            .position(|v| Some(&v.pack) == self.prefs.voice.as_ref())
            .map_or(0, |i| i + 1)
    }

    pub fn voice_choices(&self) -> Vec<&str> {
        settings::voices_in(&self.voices, self.language().code())
            .map(|v| v.name.as_str())
            .collect()
    }

    /// The historical programs this board can play: Turochamp and MicroChess, and the machines
    /// whose ROMs are on the card. The picker lists only these, but on a maker's list, where the
    /// others follow, greyed; chosen, New game says how to add their ROM.
    pub fn set_vintages(&mut self, vintages: Vec<String>) {
        self.vintages = vintages;
    }

    pub fn installed_programs(&self) -> &[String] {
        &self.vintages
    }

    /// The installed, verified cartridges for the installed machines.
    pub fn set_vintage_modules(&mut self, modules: Vec<VintageModule>) {
        self.vintage_modules = modules;
    }

    /// The opening names to show (empty: none).
    pub fn set_openings(&mut self, openings: Openings) {
        self.openings = openings;
    }

    /// The opening names.
    pub fn openings(&self) -> &Openings {
        &self.openings
    }

    /// The name of the game's opening, if it has one.
    pub fn opening(&self, session: &Session) -> Option<&Opening> {
        self.openings.of_game(session.game().positions())
    }

    /// Whether `opponent` can be chosen: those the board has, and Gaia's place when a computer
    /// of the network serves an engine (with the network).
    pub(crate) fn offers(&self, opponent: Opponent) -> bool {
        self.available.contains(&opponent)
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
