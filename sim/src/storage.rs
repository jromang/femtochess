//! The SD card on the PC: a folder (`femtochess_app::FolderFiles` reads and writes it).

use std::path::PathBuf;

/// The default card: `$XDG_DATA_HOME/femtochess/sd`, else `~/.local/share/femtochess/sd`.
pub fn default_root() -> PathBuf {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_default();
    data.join("femtochess/sd")
}
