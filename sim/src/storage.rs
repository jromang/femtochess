//! The virtual SD card and settings belong to the user, even when launched from Finder.

use std::path::PathBuf;

pub(crate) fn data_dir() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join("AppData/Local")));
    #[cfg(target_os = "macos")]
    let base = std::env::home_dir().map(|h| h.join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".local/share")));
    base.expect("the user should have a home folder")
        .join("femtochess")
}

pub(crate) fn default_root() -> PathBuf {
    data_dir().join("sd")
}
