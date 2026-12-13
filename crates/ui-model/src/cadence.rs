//! The clock screen: a time control's mode, then its values, as PicoChess offers them.

use femtochess_core::clock::Cadence;
use femtochess_core::preferences::CADENCES;

use crate::{Choice, text};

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
}

/// A value as its tile shows it.
fn tile(cadence: Cadence, chosen: Cadence) -> ClockTile {
    let (label, sub) = match cadence {
        Cadence::Game(tc) => (tc.label(), text::speed(tc).to_string()),
        Cadence::Tournament {
            moves,
            base,
            then,
            increment,
        } => {
            let mut sub = format!("+{}'", then.as_secs() / 60);
            if !increment.is_zero() {
                sub.push_str(&format!(" · +{}s", increment.as_secs()));
            }
            (format!("{moves}/{}'", base.as_secs() / 60), sub)
        }
        Cadence::MoveTime(time) => (format!("{} s", time.as_secs()), text::A_MOVE.to_string()),
        Cadence::Depth(depth) => (depth.to_string(), text::DEPTH.to_lowercase()),
        Cadence::Nodes(nodes) => (nodes.to_string(), text::NODES.to_lowercase()),
    };
    ClockTile {
        label,
        sub,
        selected: cadence == chosen,
    }
}

/// The New game screen's clock: its mode's name and its value, short.
pub(crate) fn summary(cadence: Cadence) -> (String, String) {
    match cadence {
        Cadence::Game(tc) => (text::CLOCK.to_string(), tc.label()),
        Cadence::Tournament {
            moves,
            base,
            then,
            increment,
        } => {
            let mut name = text::CLOCK_MODES[1].to_string();
            if !increment.is_zero() {
                name.push_str(&format!(" +{} s", increment.as_secs()));
            }
            let value = format!("{moves}/{}+{}", base.as_secs() / 60, then.as_secs() / 60);
            (name, value)
        }
        Cadence::MoveTime(time) => (text::PER_MOVE.to_string(), format!("{} s", time.as_secs())),
        Cadence::Depth(depth) => (text::DEPTH.to_string(), depth.to_string()),
        Cadence::Nodes(nodes) => (text::NODES.to_string(), nodes.to_string()),
    }
}

pub(crate) fn clock_view(mode: usize, chosen: Cadence) -> ClockView {
    let mode = mode.min(CADENCES.len() - 1);
    ClockView {
        title: text::CLOCK.to_string(),
        modes: text::CLOCK_MODES
            .iter()
            .enumerate()
            .map(|(i, label)| Choice {
                label: label.to_string(),
                selected: i == mode,
                enabled: true,
            })
            .collect(),
        tiles: CADENCES[mode].iter().map(|&c| tile(c, chosen)).collect(),
        columns: if mode == 1 { 3 } else { 4 },
    }
}
