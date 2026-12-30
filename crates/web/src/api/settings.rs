//! The device's settings, its profiles, its vintage collection and its updates.

use femtochess_core::books::{BookPlay, Selection, Share};
use serde::{Deserialize, Serialize};

/// One full move includes White and Black. A null limit leaves the book unrestricted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(default, rename_all = "camelCase")]
pub struct BookOptions {
    #[cfg_attr(test, ts(type = "'weighted' | 'highest'"))]
    pub book_selection: Selection,
    #[cfg_attr(test, ts(type = "number"))]
    pub book_minimum: Share,
    pub book_moves: Option<std::num::NonZeroU8>,
}

impl From<BookPlay> for BookOptions {
    fn from(play: BookPlay) -> Self {
        Self {
            book_selection: play.selection,
            book_minimum: play.minimum,
            book_moves: play.moves,
        }
    }
}

impl From<BookOptions> for BookPlay {
    fn from(play: BookOptions) -> Self {
        Self {
            selection: play.book_selection,
            minimum: play.book_minimum,
            moves: play.book_moves,
        }
    }
}

/// The kinds of opponent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Engine {
    HumanLike,
    Strong,
    Vintage,
}

/// The side that a new game gives the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ColorChoice {
    White,
    Black,
    Random,
}

/// What the tutor says of the player's moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Tutor {
    Off,
    Mistakes,
    Players,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Sound {
    Off,
    Essential,
    All,
}

/// Whose moves the voice says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Talk {
    Opponent,
    Both,
}

/// How to play: a game to start, or a profile. The browsers keep theirs in this form, and in their
/// backups: a change of it must still read what they kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub engine: Engine,
    pub color: ColorChoice,
    pub elo: u32,
    /// The vintage program, its level counted from 1, and its cartridge: a set, `auto` or `none`.
    pub vintage: String,
    pub level: u8,
    pub module: String,
    pub clock: String,
    /// Empty: no voice.
    pub voice_pack: String,
    /// Empty: no book.
    pub book_file: String,
    // Saving a profile already uses the four levels of the command decoder.
    #[serde(flatten)]
    pub book_play: BookOptions,
    pub tutor: Tutor,
}

/// A profile of the device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DeviceProfile {
    pub name: String,
    #[serde(flatten)]
    pub profile: Profile,
    /// What it needs that is not there.
    pub missing: Option<String>,
}

/// The device's profiles.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Profiles {
    /// Of the list, for the commands that change it: none when the device keeps no profile.
    pub revision: Option<u64>,
    /// How many the device keeps.
    pub limit: usize,
    pub items: Vec<DeviceProfile>,
}

/// One of a list, and its name in the device's language.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Choice {
    pub id: String,
    pub name: String,
}

/// The device: what it has, and how it is set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub battery: Option<String>,
    pub version: String,
    /// Where the page is served.
    pub network: Option<String>,

    // What it has.
    /// Whether the board's LEDs may be tried now.
    pub lights: bool,
    pub wifi: bool,
    pub lichess: bool,
    /// Whether it may use a computer's engine.
    pub computers: bool,
    pub networks: Option<Vec<String>>,
    pub account: Option<String>,
    pub bridges: Vec<Choice>,
    pub computer: Option<String>,
    pub audio: bool,
    pub card: bool,
    /// Bytes free on the card.
    pub free: Option<u64>,

    // How it is set.
    pub language: String,
    pub zone: String,
    pub zones: Vec<String>,
    /// Minutes before the clock shows on a board at rest, and before the screen goes off.
    pub clock_at_rest: Option<u8>,
    pub screen_off: Option<u8>,
    pub sound: Sound,
    pub talk: Talk,
    pub voice: Option<String>,
    pub voices: Vec<Choice>,
    /// Whether the human-like opponent takes a player's time to think.
    pub human_time: bool,
    /// How a vintage machine's time goes.
    pub speed: &'static str,

    // The game that a new one starts from.
    pub engine: Engine,
    pub engines: Vec<Engine>,
    pub elo: u32,
    pub color: ColorChoice,
    pub tutor: Tutor,
    pub vintage: String,
    pub level: u8,
    pub module: String,
    /// The vintage programs that the player prefers.
    pub favourites: Vec<String>,
    pub clock: String,
    pub clocks: Vec<Choice>,
    pub book: Option<String>,
    pub book_plays: std::collections::BTreeMap<String, BookOptions>,
    pub books: Vec<Choice>,
    pub profiles: Profiles,
    pub players: Vec<PlayerChoice>,
    pub player: Option<String>,
    pub player_limit: usize,
    pub player_status: PlayerStatus,

    /// How the updates stand, in a line.
    pub updates: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PlayerStatus {
    Ready,
    Locked,
    Loading,
    Failed,
    Damaged,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PlayerChoice {
    pub id: String,
    pub name: String,
    pub elo: Option<u32>,
    pub games: u32,
}

/// The result of the card scan or the last successful import.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Availability {
    BuiltIn,
    Complete,
    Incomplete,
    Missing,
}

/// A vintage program.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Program {
    pub id: &'static str,
    /// The set of the ROM archive that it needs.
    pub archive: &'static str,
    pub name: &'static str,
    pub maker: &'static str,
    pub author: &'static str,
    pub year: u16,
    pub elo: Option<u16>,
    pub processor: Option<&'static str>,
    /// The one-based default when the player switches to this machine.
    pub first_level: u8,
    pub availability: Availability,
    /// The cartridges on the card that it takes.
    pub modules: Vec<&'static str>,
}

/// The updates, as the device's screen shows them.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Updates {
    /// Of what is shown, for the commands that act on it.
    pub revision: u32,
    pub version: String,
    /// Whether the device can look for updates.
    pub enabled: bool,
    pub headline: String,
    pub text: String,
    pub problem: bool,
    /// Of the download, from 0 to 1.
    pub progress: Option<f32>,
    pub checking: bool,
    /// Whether an update waits for the restart that the player confirms on the device.
    pub ready: bool,
    pub page: usize,
    pub pages: usize,
    pub rows: Vec<Offer>,
    pub installed: Vec<Installed>,
    /// Whether the offers may be ticked now.
    pub choose: bool,
    /// Whether the device may open its own page now.
    pub open: bool,
    /// What the buttons say, for those that may be used now.
    pub check: Option<String>,
    pub download: Option<String>,
    pub cancel: Option<String>,
}

/// A line of the updates' list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Offer {
    pub label: String,
    pub value: String,
    /// Its number, when it may be ticked.
    pub offer: Option<usize>,
    pub selected: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub id: String,
    pub title: String,
    pub size: u64,
    pub status: Verification,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Verification {
    Unchecked,
    Matches,
    Repair,
    Unreadable,
}
