//! The live game, which the board sends to every browser that follows it.

use serde::{Deserialize, Serialize};

/// One lesson position. The score sheet and the solution stay in the teacher's browser.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Lesson {
    pub fen: String,
    pub marks: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Calibration {
    Certabo,
}

/// A side, as its place in the lists: White is 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(type = "0 | 1"))]
#[serde(into = "u8")]
pub enum Side {
    White,
    Black,
}

impl From<Side> for u8 {
    fn from(side: Side) -> u8 {
        match side {
            Side::White => 0,
            Side::Black => 1,
        }
    }
}

/// Where the game stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// The pieces are to be set up.
    Waiting,
    /// The player's turn.
    Turn,
    Thinking,
    /// The engine's move is to be played on the board.
    Move,
    End,
}

/// The game, as the live socket sends it and `GET state` answers it. A program may follow it with
/// a spectator's link: the fields that a spectator reads keep their names and meanings. The
/// others are left out for a spectator.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub theme: &'static str,
    pub id: u64,
    pub ply: usize,
    pub fen: String,
    /// Milliseconds left, White's then Black's.
    pub clock: [u64; 2],
    /// Whose clock runs.
    pub running: Option<Side>,
    pub timed: bool,
    pub phase: Phase,
    pub paused: bool,
    pub opening: Option<String>,
    /// The last move, in SAN.
    pub last: Option<String>,
    pub opponent: String,
    /// The player's side.
    pub human: Side,
    pub online: bool,
    pub guest: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub lesson: Option<Lesson>,
    /// Omitted for spectators and for activities that do not accept local moves.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub keyboard: Option<bool>,
    /// Whose input the invitation accepts. Omitted from games without an invited player.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub invited: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub broadcast: Option<Broadcast>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub panel: Option<bool>,
    /// Local library and revision, visible to the paired browser only.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub player: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub player_name: Option<String>,
    /// As in a PGN: `*` while the game lasts.
    pub result: &'static str,
    /// The squares of the last move: from, which a dropped piece does not have, and to.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub highlight: Option<(Option<String>, String)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub switch_sides: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub move_now: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub connected: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub calibration: Option<Calibration>,
    /// The placement that the board reads, when it recognises the pieces.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub actual: Option<String>,
    /// 64 digits from a8 to h1, when the board only tells which squares are taken.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub occupied: Option<String>,
    /// The placement that the board should show.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub expected: Option<String>,
    /// The engine's move that the player has yet to play on the board, in SAN.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub pending: Option<String>,
    /// The engine's lines. None during an online game.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub lines: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub review_ready: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub practice_ready: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Broadcast {
    Available,
    Confirm,
    Starting,
    Live(String),
    Failed,
}
