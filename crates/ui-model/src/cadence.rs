//! The clock screen: a time control's mode, then its values, as PicoChess offers them.

use femtochess_core::clock::Cadence;
use femtochess_core::preferences::CADENCES;
use std::fmt::Write as _;

use crate::{Choice, Language, text};

/// A value of the clock screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockTile {
    pub label: String,
    pub sub: String,
    pub selected: bool,
}

/// The clock screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockView {
    pub title: String,
    /// Game, tournament, per move, depth, nodes.
    pub modes: Vec<Choice>,
    pub tiles: Vec<ClockTile>,
    /// Tiles in a row.
    pub columns: usize,
    /// The player's own of this mode, or the way to set one.
    pub custom: Choice,
}

/// A value as its tile shows it.
fn tile(lang: Language, cadence: Cadence, chosen: Cadence) -> ClockTile {
    let (label, sub) = match cadence {
        Cadence::Game(tc) => (tc.label(), text::speed(lang, tc)),
        Cadence::Odds(_) => (cadence.text(), text::odds_label(lang)),
        Cadence::Tournament {
            moves,
            base,
            then,
            increment,
        } => {
            let mut sub = format!("+{}'", then.as_secs() / 60);
            if !increment.is_zero() {
                let _ = write!(sub, " · +{}s", increment.as_secs());
            }
            (format!("{moves}/{}'", base.as_secs() / 60), sub)
        }
        Cadence::MoveTime(time) => (format!("{} s", time.as_secs()), text::a_move(lang)),
        Cadence::MoveAverage(time) => (format!("~{} s", time.as_secs()), text::a_move(lang)),
        Cadence::Depth(depth) => (depth.to_string(), text::depth_unit(lang)),
        Cadence::Nodes(nodes) => (nodes.to_string(), text::nodes_unit(lang)),
    };
    ClockTile {
        label,
        sub,
        selected: cadence == chosen,
    }
}

/// The New game screen's clock: its mode's name and its value, short.
pub(crate) fn summary(lang: Language, cadence: Cadence) -> (String, String) {
    match cadence {
        Cadence::Game(tc) => (text::clock(lang), tc.label()),
        Cadence::Odds(_) => (text::odds_label(lang), cadence.text()),
        Cadence::Tournament {
            moves,
            base,
            then,
            increment,
        } => {
            let [_, mut name, ..] = text::clock_modes(lang);
            if !increment.is_zero() {
                let _ = write!(name, " +{} s", increment.as_secs());
            }
            let value = format!("{moves}/{}+{}", base.as_secs() / 60, then.as_secs() / 60);
            (name, value)
        }
        Cadence::MoveTime(time) => (text::per_move(lang), format!("{} s", time.as_secs())),
        Cadence::MoveAverage(time) => (text::per_move(lang), format!("~{} s", time.as_secs())),
        Cadence::Depth(depth) => (text::depth(lang), depth.to_string()),
        Cadence::Nodes(nodes) => (text::nodes(lang), nodes.to_string()),
    }
}

pub(crate) fn clock_view(
    lang: Language,
    mode: usize,
    chosen: Cadence,
    custom: &[Option<Cadence>; 5],
) -> ClockView {
    let mode = mode.min(CADENCES.len() - 1);
    // One written by hand in the preferences shows there too.
    let own = Some(chosen).filter(|c| c.mode() == mode && !CADENCES[mode].contains(c));
    ClockView {
        title: text::clock(lang),
        modes: text::clock_modes(lang)
            .into_iter()
            .enumerate()
            .map(|(i, label)| Choice {
                label,
                selected: i == mode,
                enabled: true,
            })
            .collect(),
        tiles: CADENCES[mode]
            .iter()
            .map(|&c| tile(lang, c, chosen))
            .collect(),
        columns: if mode == 1 { 3 } else { 4 },
        custom: Choice {
            label: own
                .or(custom[mode])
                .map_or_else(|| text::custom(lang), |c| summary(lang, c).1),
            selected: own.is_some(),
            enabled: true,
        },
    }
}
