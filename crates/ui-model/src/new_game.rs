//! The New game screen: the opponent and their strength, the player's side, the clock.

use femtochess_core::preferences::{
    ColorChoice, ELO_MAX, ELO_MIN, Opponent, Preferences, vintage_levels,
};

use crate::vintage::VintageModule;
use crate::{Choice, Language, VintageRow, cadence, text, vintage};

/// The New game screen.
#[derive(Clone, Debug, PartialEq)]
pub struct NewGameView {
    pub title: String,
    pub opponents: Vec<Choice>,
    pub elo: String,
    pub elo_unit: String,
    /// Position of the Elo on the slider, 0 to 1.
    pub elo_fraction: f32,
    /// Gaia, in place of the Elo: its name and what it is; empty for the others.
    pub program: String,
    pub program_detail: String,
    /// The vintage opponent's program, in place of the Elo and of the clock (its level is its
    /// clock): a card that opens the picker.
    pub machine: Option<Box<VintageRow>>,
    /// Its level ("Level 3") and pace ("30 s a move"), changed with − and +; empty for a program
    /// without levels.
    pub program_level: String,
    pub program_pace: String,
    pub program_module: String,
    /// In place of the level: what a program without levels is, or how to add a missing ROM.
    pub program_note: String,
    /// The program's ROM is not on the card: greyed, and no game.
    pub program_missing: bool,
    pub colors: Vec<Choice>,
    pub clock_label: String,
    pub time_control: String,
    pub start: String,
    pub can_start: bool,
    /// The way to the Lichess screen.
    pub online: String,
    /// Against Maia, the player's rating when it is not Maia's level: "you 1720".
    pub player: String,
}

pub(crate) fn new_game_view(
    lang: Language,
    draft: &Preferences,
    available: &[Opponent],
    vintages: &[String],
    modules: &[VintageModule],
) -> NewGameView {
    let vintage = draft.opponent == Opponent::Vintage;
    let missing = vintage && !vintages.contains(&draft.vintage);
    let level = vintage
        .then(|| vintage::level(lang, draft))
        .flatten()
        .filter(|_| !missing);
    let opponents = [
        (Opponent::HumanLike, text::human_like(lang)),
        (Opponent::Strong, text::strong(lang)),
        (Opponent::Vintage, text::vintage(lang)),
    ];
    let colors = [
        (ColorChoice::White, text::white(lang)),
        (ColorChoice::Random, text::random(lang)),
        (ColorChoice::Black, text::black(lang)),
    ];
    NewGameView {
        title: text::new_game_title(lang),
        opponents: opponents
            .into_iter()
            .map(|(o, label)| Choice {
                label,
                selected: draft.opponent == o,
                enabled: available.contains(&o),
            })
            .collect(),
        elo: draft.elo.to_string(),
        elo_unit: text::elo(lang),
        elo_fraction: (draft.elo - ELO_MIN) as f32 / (ELO_MAX - ELO_MIN) as f32,
        program: if draft.opponent == Opponent::Strong {
            text::GAIA.to_string()
        } else {
            String::new()
        },
        program_detail: if draft.opponent == Opponent::Strong {
            text::gaia_about(lang)
        } else {
            String::new()
        },
        machine: vintage.then(|| Box::new(vintage::card(draft, vintages))),
        program_level: level.clone().map(|l| l.0).unwrap_or_default(),
        program_pace: level.map(|l| l.1).unwrap_or_default(),
        program_module: if vintage && !missing && modules.iter().any(|m| m.host == draft.vintage) {
            if let Some(m) = modules
                .iter()
                .find(|m| m.host == draft.vintage && m.selected(&draft.vintage_module))
            {
                text::vintage_module(lang, m.name)
            } else {
                text::vintage_no_module(lang)
            }
        } else {
            String::new()
        },
        program_note: if missing {
            text::rom_missing(lang)
        } else if vintage && vintage_levels(&draft.vintage).is_empty() {
            text::vintage_about(lang, &draft.vintage)
        } else {
            String::new()
        },
        colors: colors
            .into_iter()
            .map(|(c, label)| Choice {
                label,
                selected: draft.color == c,
                enabled: true,
            })
            .collect(),
        clock_label: cadence::summary(lang, draft.cadence).0,
        time_control: cadence::summary(lang, draft.cadence).1,
        start: text::start(lang),
        can_start: !missing,
        program_missing: missing,
        online: text::LICHESS.to_string(),
        player: String::new(),
    }
}

#[cfg(test)]
mod tests;
