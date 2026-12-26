//! What the tools for the card's files share.

use std::path::PathBuf;

/// The simulator's card, where the files go unless told otherwise.
pub fn default_card() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_default()
        .join("femtochess/sd")
}
