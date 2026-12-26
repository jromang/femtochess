//! What a FemtoChess release holds, signed, and what the card holds.
//!
//! **The manifest** (`latest.json`) is the JSON of the web installer's `sd-pack.json`, extended
//! (schema 2):
//!
//! ```json
//! { "schema": 2, "release": "0.2.0", "keys": 1,
//!   "firmware": { "board": "corep4x", "version": "0.2.0", "url": "https://…/femtochess.bin",
//!                 "size": 13885488, "sha256": "…" },
//!   "items": [ { "id": "maia3-5m-int8", "title": "Maia-3 5M", "detail": "…", "default": true,
//!                "files": [ { "path": "engines/maia3/maia3-5m-int8.safetensors",
//!                             "url": "https://…", "size": 5363496, "sha256": "…" } ] } ] }
//! ```
//!
//! - `firmware` is optional: a release of card content alone is valid. A release should still
//!   name the latest firmware, so that a board on an older one finds it.
//! - A file comes from one `url`, or from `parts` joined as `join` says (`"tsv"`).
//! - Versions are semantic versions ([`Version`]); SHA-256 in lowercase hexadecimal.
//! - Schema 1 is the installer's `sd-pack.json` as it was first: `"version": 1`, no `release`,
//!   no `firmware`. It is still read.
//! - `keys` is the set of release keys that signs the release ([`KEY_SET`]), 1 without it.
//! - Unknown fields are ignored; a schema above [`SCHEMA`] is refused ([`Error::Schema`]).
//! - Paths are relative, `/`-separated, unique without case (FAT), and never in the folders of
//!   [`KEPT_OFF`].
//!
//! **The signature** (`latest.json.sig`) is detached: the 64 raw bytes of the Ed25519 signature
//! of the manifest's exact bytes. [`Manifest::verified`] checks it with the keys a build trusts
//! ([`Trusted`]): the release key always, the test key only when the caller asks for it and the
//! build has it (the `test-key` feature).
//! Signing is the release tool's (`crates/release-tool`), never the boards'. Its SHA-512, and the
//! files' SHA-256, are a board's own when it has them ([`hash`]).
//!
//! **The card's record** ([`CARD_RECORD`], `femtochess/pack.json`) is plain and unsigned: the
//! manifest the card was filled from, with `"installed": [item ids]`. [`mod@changes`] compares it
//! with a new manifest: the files to download and to remove, the items to offer, the firmware.

// Outside data: a number keeps its value. The files that read it check their indexes too.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )
)]

mod card;
mod changes;
pub mod hash;
mod keys;
mod manifest;
mod version;

pub use card::{CARD_RECORD, CardRecord};
pub use changes::{Changes, Running, changes};
#[cfg(any(test, feature = "test-key"))]
pub use keys::TEST_KEY;
pub use keys::{KEY_SET, RELEASE_KEY, Signer, Trusted, hex, parse_key, verify, verify_using};
pub use manifest::{File, Firmware, Item, Join, KEPT_OFF, LONGEST, Manifest, SCHEMA, Source};
pub use version::Version;

/// Why a manifest, a record or a signature is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not JSON, or not a manifest's shape: what the reader said.
    Json(String),
    /// Longer than [`LONGEST`]: its bytes.
    TooLong(usize),
    /// A schema this build does not read: a later FemtoChess's.
    Schema(u32),
    /// Read, but wrong: what is wrong.
    Invalid(String),
    /// Not a semantic version.
    Version(String),
    /// Not a trusted key's signature of these bytes.
    Signature,
    /// The same, of a manifest that says it is signed with a later set of release keys than this
    /// build's ([`KEY_SET`]).
    Keys(u32),
    /// An item the manifest does not have.
    UnknownItem(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Json(why) => write!(f, "not a manifest: {why}"),
            Error::TooLong(size) => write!(f, "a manifest of {size} bytes, over {LONGEST}"),
            Error::Schema(schema) => write!(f, "manifest schema {schema}, for a later FemtoChess"),
            Error::Invalid(why) => write!(f, "invalid manifest: {why}"),
            Error::Version(text) => write!(f, "not a version: {text:?}"),
            Error::Signature => write!(f, "not signed by a trusted key"),
            Error::Keys(set) => write!(f, "signed with the keys {set}, for a later FemtoChess"),
            Error::UnknownItem(id) => write!(f, "no item {id:?} in the manifest"),
        }
    }
}

impl std::error::Error for Error {}
