//! What a browser may ask.

use std::fmt::Display;
use std::str::FromStr;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

use super::{Profile, Sound, Talk, Tutor};

/// Only the pair measured together, independent of the installed ROMs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum VintageMachine {
    Microchess,
    Turochamp,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct VintageTurn {
    pub machine: VintageMachine,
    pub fen: String,
    pub moves: String,
    /// How much of the line was supplied before the machines took over.
    pub opening_plies: u16,
}

/// What the board is asked whatever the game, and changes nothing.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Question {
    Panel,
    RomImport,
    Diagnostics {
        before: Option<u32>,
    },
    /// The player's ratings.
    Progress,
    IsLegal {
        fen: String,
    },
    Levels {
        program: String,
    },
    /// The vintage programs, from this one.
    Programs {
        offset: usize,
    },
    /// The updates, in this language, and the list's page.
    Updates {
        page: usize,
        language: String,
    },
}

/// The game that a command is for. The board refuses it once the game has gone on.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Anchor {
    pub id: u64,
    pub ply: usize,
    pub fen: String,
}

/// The player agreed to pause or replace the game, which they saw running or paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Confirmation {
    pub paused: bool,
}

/// The rating at which the moves of a position are compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Comparison {
    pub elo: u32,
    /// Whether the games counted are only those of players near this rating.
    pub band: bool,
}

/// What the player does from the page.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Command {
    OpenPanel,
    Panel {
        ticket: u32,
        input: super::PanelInput,
    },
    ImportRoms {
        url: String,
    },
    CancelRomImport,
    Invite {
        white: bool,
    },
    EndInvitation,
    ShareDiagram(super::Lesson),
    StopDiagram,
    SelectPlayer {
        current: String,
        key: String,
    },
    AddPlayer {
        current: String,
        name: String,
    },
    RenamePlayer {
        current: String,
        name: String,
    },
    // ---- The game ----
    AuthoriseBroadcast,
    PrepareBroadcast {
        title: String,
        round: String,
        delay_seconds: u16,
    },
    StopBroadcast,
    UseKeyboard,
    UseBoard,
    TakeSpeech,
    ReturnSpeech,
    EnterMove {
        notation: String,
    },
    Undo,
    SwitchSides,
    MoveNow,
    Pause,
    Resume,
    /// Pauses the game, for exercises on the board.
    Practice {
        confirmed: Confirmation,
    },
    Start {
        profile: Box<Profile>,
    },
    /// A game from a position, after these moves in UCI, separated by spaces.
    Play {
        fen: String,
        moves: String,
        confirmed: Confirmation,
    },
    /// The engine's analysis of a position, shown on the device.
    Analyse {
        fen: String,
        moves: String,
        confirmed: Confirmation,
    },

    // ---- Profiles, as `revision` lists them ----
    SaveProfile {
        revision: u64,
        name: String,
        /// The profile it takes the place of.
        replaces: Option<String>,
        profile: Box<Profile>,
    },
    DeleteProfile {
        revision: u64,
        name: String,
    },

    // ---- Settings ----
    SetLanguage {
        language: String,
    },
    SetTimeZone {
        zone: String,
    },
    SetTutor {
        tutor: Tutor,
    },
    SetSound {
        sound: Sound,
    },
    /// By its identifier, or none.
    SetVoice {
        voice: Option<String>,
    },
    SetTalk {
        talk: Talk,
    },
    /// By its identifier.
    SetBook {
        book: String,
    },
    SetBookPlay {
        book: String,
        play: super::BookOptions,
    },
    TryVoice,
    ToggleHumanTime,
    NextVintageSpeed,
    NextScreenOff,
    NextClockAtRest,
    ToggleFavourite {
        program: String,
    },

    // ---- The device ----
    /// Lights the board's LEDs for a moment.
    FlashLights,
    OpenWifi,
    OpenLichess,
    OpenComputers,
    ForgetNetwork {
        ssid: String,
    },
    SignOut {
        account: String,
    },
    UseComputer {
        id: Option<String>,
    },
    ForgetComputer {
        id: String,
    },

    // ---- Updates, as `revision` shows them ----
    OpenUpdates {
        revision: u32,
    },
    CheckUpdates {
        revision: u32,
    },
    VerifyItem {
        revision: u32,
        id: String,
    },
    DownloadUpdate {
        revision: u32,
    },
    CancelUpdate {
        revision: u32,
    },
    ChooseOffer {
        revision: u32,
        offer: usize,
        selected: bool,
    },

    // ---- Trials: one position at a time, each under a number ----
    VintageTurn(VintageTurn),
    VintageStatus {
        ticket: u32,
    },
    /// Looks at a position while the game is paused, in place of the trial before.
    Explore {
        trial: Option<u32>,
        fen: String,
        /// Moves from the root diagram, in UCI.
        #[serde(default)]
        moves: String,
        /// Additional paired computers explicitly chosen for this trial.
        #[serde(default)]
        computers: Vec<String>,
        compare: Option<Comparison>,
        confirmed: Confirmation,
    },
    ExploreStatus {
        trial: u32,
    },
    /// Judges a position of a game that is over, in place of the trial before.
    Review {
        trial: Option<u32>,
        fen: String,
    },
    ReviewStatus {
        trial: u32,
    },
    EndTrial {
        trial: u32,
    },
}

/// A visitor can only submit a move for the exact position shown in the browser.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpponentMove {
    pub game: Anchor,
    pub notation: String,
}

/// A command, and the game it is for.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct CommandRequest {
    pub game: Anchor,
    pub command: Command,
}

/// Trains a repertoire of the card on the board.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Training {
    pub game: Anchor,
    pub name: String,
    /// The file's SHA-256, in hexadecimal: the version that the player sees.
    pub digest: String,
    pub side: TrainedSide,
    pub confirmed: Confirmation,
}

/// The side whose moves are trained.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum TrainedSide {
    White,
    Black,
}

// ---- What an address says after its `?` ----

/// The player's files: a collection, never a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Folder {
    Games,
    Repertoires,
}

/// Where a list of files starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Page {
    #[serde(deserialize_with = "in_digits")]
    #[cfg_attr(test, ts(type = "number"))]
    pub offset: usize,
}

/// A file to read.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Read {
    pub folder: Folder,
    pub name: String,
}

/// What a file sent becomes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "as", rename_all = "camelCase")]
pub enum Upload {
    /// A new file, whose name the board completes.
    Import { name: String },
    /// A new file of this very name, so that what a browser notes about it stays its own.
    Copy { name: String },
    /// This repertoire, in place of the version with this SHA-256.
    Replacement { name: String, original: String },
}

/// What a backup takes beside the player's files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Personal {
    pub kind: PersonalKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PersonalKind {
    /// The settings and the results, as records of the card's `config` folder.
    Config,
    Roms,
}

/// A record of the player's, by its file's name.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Record {
    pub name: String,
}

/// A machine's ROMs, by the name of their set.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Rom {
    pub set: String,
}

/// The file that an upload made.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Uploaded {
    pub name: String,
    pub games: usize,
}

/// A number of an address, where everything is text.
fn in_digits<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: FromStr<Err: Display>,
{
    let digits = String::deserialize(deserializer)?;
    digits.parse().map_err(D::Error::custom)
}
