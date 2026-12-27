//! What the board says of a position, and of the player's progress.

use super::Choice;
use serde::Serialize;

/// The player's ratings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Progress {
    pub elo: Option<u32>,
    /// How many games count in it.
    pub games: u32,
    pub provisional: bool,
    /// The rating after each of the last games, the latest last.
    pub history: Vec<i64>,
    /// None without the puzzles on the card.
    pub puzzles: Option<PuzzleProgress>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PuzzleProgress {
    pub elo: u32,
    pub solved: u32,
    pub failed: u32,
    pub streak: u32,
    pub history: Vec<u16>,
}

/// What the board knows of an explored position. Each source comes when it is ready.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Exploration {
    pub busy: bool,
    pub opening: Option<String>,
    pub game_over: bool,
    /// The rating of the comparison, if one was asked for.
    pub elo: Option<u32>,
    pub maia: Vec<Candidate>,
    pub maia_busy: bool,
    /// The games counted in `moves`: none without an opening tree.
    pub sample: Option<Sample>,
    pub sample_busy: bool,
    pub moves: Vec<TreeMove>,
    /// Who found the lines.
    pub source: &'static str,
    pub depth: u32,
    pub elapsed_ms: Option<u32>,
    pub computers: Vec<Choice>,
    pub max_extra: usize,
    pub other_engines: Vec<EngineResult>,
    pub lines: Vec<EngineLine>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct EngineResult {
    pub computer: Choice,
    pub search: EngineSearch,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EngineSearch {
    Queued,
    Searching,
    Unavailable,
    Complete {
        depth: u32,
        elapsed_ms: u32,
        lines: Vec<EngineLine>,
    },
}

/// A move that Maia expects.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Candidate {
    pub uci: String,
    pub probability: f32,
}

/// The games of the opening tree that were counted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Sample {
    pub source: String,
    /// The players' ratings: none when all count.
    pub range: Option<EloRange>,
    pub games: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct EloRange {
    pub from: u16,
    /// None: and above.
    pub to: Option<u16>,
}

/// A move of the opening tree, with its results from the point of view of the side to move.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct TreeMove {
    pub uci: String,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    /// The mean rating of those who played it.
    pub rating: Option<u16>,
}

/// A line of the engine, or of the tablebases.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct EngineLine {
    /// White's share of the evaluation bar, when the engine reports a score.
    pub share: Option<f32>,
    /// In UCI.
    pub moves: Vec<String>,
    /// White's score, as the device writes it.
    pub score: String,
    /// The distance to a capture or a pawn's move, from the tablebases.
    pub dtz: Option<u32>,
}

/// What the analyst says of a replayed position.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Verdict {
    /// White's score, as the device writes it; the result once the game is over.
    pub score: String,
    /// White's chances, from 0 to 1: none without an evaluation.
    pub share: Option<f32>,
    /// The best move, in UCI.
    pub best: Option<String>,
}
