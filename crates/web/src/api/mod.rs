//! What the page and the board say to each other, in JSON.
//!
//! These types are the only description of it. The application and the server share them, and a
//! test writes the page's own from them (`assets/api-types.d.ts`), against which its scripts are
//! checked. They know nothing of chess: a position is a FEN and a move is in UCI, for the
//! application to read.

mod diagnostics;
mod error;
mod game;
mod readers;
mod request;
mod settings;
mod study;
#[cfg(test)]
mod tests;

pub use diagnostics::{Diagnostic, LogEntry, LogPage, Severity, Subsystem};
pub use error::{ErrorBody, WebError};
pub use game::{Broadcast, Calibration, Lesson, Phase, Side, State};
pub use readers::{Access, Permission, ReaderChange};
pub use request::{
    Anchor, Command, CommandRequest, Comparison, Confirmation, Folder, OpponentMove, Page,
    Personal, PersonalKind, Question, Read, Record, Rom, TrainedSide, Training, Upload, Uploaded,
    VintageMachine, VintageTurn,
};
pub use settings::{
    Availability, BookOptions, Choice, ColorChoice, DeviceProfile, Engine, Installed, Offer,
    PlayerChoice, PlayerStatus, Profile, Profiles, Program, Settings, Sound, Talk, Tutor, Updates,
    Verification,
};
pub use study::{
    Candidate, EloRange, EngineLine, EngineResult, EngineSearch, Exploration, Progress,
    PuzzleProgress, Sample, TreeMove, Verdict,
};

use serde::de::value::{Error as ValueError, MapDeserializer};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// How deep a request's objects go: the request, its command, the command's fields and what one of
/// them holds.
const DEPTH: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PanelInput {
    Down(u8),
    Up,
    Level(u8),
    Reset,
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PanelDisplay {
    Starting,
    Failed,
    Digits([u8; 4]),
    Lines([String; 2]),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PanelState {
    pub ticket: u32,
    pub display: PanelDisplay,
    pub keys: Vec<String>,
    pub levels: Option<u8>,
    pub held: Option<usize>,
    pub speed: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VintageReply {
    /// A legal UCI move or a resignation. Search failures have their own error.
    pub best: Option<String>,
    pub elapsed_ms: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum RomImport {
    #[default]
    Idle,
    Downloading(u32),
    Scanning {
        entries: u32,
        chips: u32,
    },
    Installing {
        done: u32,
        total: u32,
    },
    Finished {
        installed: Vec<String>,
        existing: Vec<String>,
    },
    Cancelled,
    Failed(WebError),
}

/// The answer to a [`Question`] or a [`Command`], under the name of what was asked, so that the
/// page's types find it. A command that is not here answers nothing.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Panel(Option<PanelState>),
    RomImport(RomImport),
    VintageTurn(u32),
    VintageStatus(Option<VintageReply>),
    Diagnostics(LogPage),
    /// Whether the position is legal.
    IsLegal(bool),
    /// The names of a vintage program's levels, the first to the last.
    Levels(Vec<String>),
    /// At most [`Answer::PROGRAMS`]; fewer at the end of the collection.
    Programs(Vec<Program>),
    Progress(Progress),
    Updates(Box<Updates>),
    /// The trial's number, for what follows.
    Explore(u32),
    ExploreStatus(Box<Exploration>),
    /// The trial's number, for what follows.
    Review(u32),
    /// Nothing while the analyst thinks.
    ReviewStatus(Option<Verdict>),
}

impl Answer {
    /// How many vintage programs an answer holds.
    pub const PROGRAMS: usize = 32;
}

/// What the application answers to the server, which writes it as it is.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Reply {
    /// Only for the worker. The original player's tree is the card itself.
    #[serde(skip)]
    Directory(Option<String>),
    /// Only for the worker. The browser never supplies a path on the card.
    #[serde(skip)]
    Voice {
        pack: String,
        sound: String,
        index: String,
    },
    /// It is done, and there is nothing to say.
    Done,
    State(Box<State>),
    Settings(Box<Settings>),
    Pgn(String),
    Answer(Answer),
}

impl From<Answer> for Reply {
    fn from(answer: Answer) -> Reply {
        Reply::Answer(answer)
    }
}

/// The key that a browser gives with each request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Key {
    pub token: String,
}

/// Reads a request's body.
pub fn read<T: DeserializeOwned>(json: &[u8]) -> Result<T, WebError> {
    // Bounded before serde recurses, on the board's small stack.
    if !is_shallow(json) {
        return Err(WebError::NotUnderstood);
    }
    serde_json::from_slice(json).map_err(|error| {
        log::warn!("web: a request not understood: {error}");
        WebError::NotUnderstood
    })
}

/// Reads what an address says after its `?`.
pub fn read_query<T: DeserializeOwned>(query: &str) -> Result<T, WebError> {
    let pairs = form_urlencoded::parse(query.as_bytes());
    T::deserialize(MapDeserializer::<_, ValueError>::new(pairs)).map_err(|error| {
        log::warn!("web: an address not understood: {error}");
        WebError::NotUnderstood
    })
}

/// Whether nothing in `json` is deeper than [`DEPTH`]. Braces and brackets within a
/// string are text: a file may be called `Najdorf [B90].pgn`.
fn is_shallow(json: &[u8]) -> bool {
    let (mut depth, mut in_string, mut escaped) = (0_usize, false, false);
    for &byte in json {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if in_string => escaped = true,
            b'"' => in_string = !in_string,
            b'{' | b'[' if !in_string => {
                depth += 1;
                if depth > DEPTH {
                    return false;
                }
            }
            b'}' | b']' if !in_string => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    true
}
