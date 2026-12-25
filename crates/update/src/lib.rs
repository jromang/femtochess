//! Updates of the firmware and of the card's content (#58), off the screen's thread.
//!
//! A release is a signed manifest (`femtochess_sdpack`): `latest.json` and its signature
//! `latest.json.sig`, in the releases' folder ([`Source`]). [`service::Service`] checks it against
//! the card's record (`femtochess/pack.json`), then, once the player says yes, downloads what it
//! changes:
//!
//! - each file into `PATH.part` ([`PART`]), streamed, its size and SHA-256 checked as it comes;
//!   joined files (`parts`, `join`) as the web installer joins them;
//! - the firmware's image into [`FIRMWARE`].part, with the manifest and its signature beside it,
//!   exactly as they were signed ([`MANIFEST`], [`SIGNATURE`]), for the board to check them again
//!   as it installs the image;
//! - once every file is there and right, each renamed over the old one; then the files the
//!   release no longer has removed; the card's new record written last.
//!
//! A failure or a cancel before the renames leaves the card as it was (the `.part` files
//! removed). The card's files change for good once they are renamed: the application uses them
//! from its next start, and installs the firmware as the board restarts (`platform::Update`).
//!
//! The service checks and downloads only when asked: when to ask (once a day with Wi-Fi up,
//! never during a game, the player's yes to every download and install) is the application's.

pub mod image;
pub mod service;

mod fetch;
mod seed;

pub use femtochess_sdpack::{Trusted, Version};
pub use service::{Available, Failure, NewFile, NewFirmware, Offer, Request, Service, State};

/// Where the firmware's image is downloaded on the card, for the board to install it.
pub const FIRMWARE: &str = "update/femtochess.bin";
/// The release's manifest beside the image, exactly as it was signed.
pub const MANIFEST: &str = "update/latest.json";
/// The manifest's signature beside it: 64 raw bytes.
pub const SIGNATURE: &str = "update/latest.json.sig";
/// What follows a file's path while it is downloaded.
pub const PART: &str = ".part";

/// Signed metadata deployed alongside the web installer.
pub const BASE: &str = "https://jromang.github.io/femtochess/updates";
/// Immutable, versioned firmware assets referenced by the signed manifest.
pub const DOWNLOADS: &str = "https://github.com/jromang/femtochess/releases/download";

/// The board FemtoChess's firmware is for, as manifests name it.
pub const BOARD: &str = "corep4x";

/// Where the releases come from, and whose signatures are trusted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// The folder of `latest.json` and `latest.json.sig` ([`BASE`]; a test server's).
    pub base: String,
    /// The release key; with the test key too for the tests, the simulator's option and the
    /// firmware's emulator builds.
    pub trusted: Trusted,
    /// The board that runs: only its firmware is installed ([`BOARD`]).
    pub board: String,
}

impl Default for Source {
    fn default() -> Source {
        Source {
            base: BASE.to_string(),
            trusted: Trusted::Release,
            board: BOARD.to_string(),
        }
    }
}

impl Source {
    /// The URL of the folder's file `name`.
    pub fn url(&self, name: &str) -> String {
        format!("{}/{name}", self.base.trim_end_matches('/'))
    }
}

#[cfg(test)]
mod tests;
