//! The texts of the updates.

use super::{Arg, Language, message};

// Settings › Updates (#58).
texts! {
    /// The settings' row, and its page's title.
    updates = "updates";
    /// The row: the card's new files downloaded, to use from the next start.
    updates_ready_files = "updates-ready-files";
    updates_text_not_checked = "updates-text-not-checked";
    updates_text_checking = "updates-text-checking";
    updates_text_ready = "updates-text-ready";
    updates_ready_files_headline = "updates-ready-files-headline";
    updates_text_ready_files = "updates-text-ready-files";
    updates_text_installing = "updates-text-installing";
    /// The board's own screen while it writes the new firmware: not to be switched off.
    updates_text_writing = "updates-text-writing";
    updates_check_now = "updates-check-now";
    updates_restart_to_install = "updates-restart-to-install";
    updates_restart_to_use = "updates-restart-to-use";
    /// The line of the card's files a release withdraws.
    updates_withdrawn = "updates-withdrawn";
    /// In place of the buttons, during a game.
    updates_after_the_game = "updates-after-the-game";
}

/// The row: the firmware's version, never checked: "0.1.0 · not checked".
pub fn updates_not_checked(lang: Language, version: &str) -> String {
    message!(lang, "updates-not-checked", version = version)
}

pub fn updates_checking(lang: Language, version: &str) -> String {
    message!(lang, "updates-checking", version = version)
}

pub fn updates_up_to_date(lang: Language, version: &str) -> String {
    message!(lang, "updates-up-to-date", version = version)
}

/// A newer release: "0.2.0 available" (the row, Home's Settings tile).
pub fn updates_available(lang: Language, release: &str) -> String {
    message!(lang, "updates-available", release = release)
}

/// "Downloading 45 %": `percent` as [`percent`](super::game::percent) writes it.
pub fn updates_downloading(lang: Language, percent: &str) -> String {
    message!(lang, "updates-downloading", percent = percent)
}

/// The row: the release's firmware downloaded, to install.
pub fn updates_ready(lang: Language, release: &str) -> String {
    message!(lang, "updates-ready", release = release)
}

pub fn updates_failed(lang: Language, version: &str) -> String {
    message!(lang, "updates-failed", version = version)
}

/// Home's news of a release found.
pub fn updates_notice(lang: Language, release: &str) -> String {
    message!(lang, "updates-notice", release = release)
}

/// Home's news after an update: "Updated to FemtoChess 0.2.0".
pub fn updates_updated(lang: Language, version: &str) -> String {
    message!(lang, "updates-updated", version = version)
}

/// The notice on Home: `copies` are the names of the damaged files kept.
pub fn files_damaged(lang: Language, copies: &str) -> String {
    message!(lang, "files-damaged", files = copies)
}

/// The page's headline: the firmware that runs.
pub fn updates_firmware(lang: Language, version: &str) -> String {
    message!(lang, "updates-firmware", version = version)
}

/// The page's headline: a release that changes something.
pub fn updates_release(lang: Language, release: &str) -> String {
    message!(lang, "updates-release", release = release)
}

pub fn updates_text_up_to_date(lang: Language, release: &str) -> String {
    message!(lang, "updates-text-up-to-date", release = release)
}

/// Under a release's headline: the firmware that runs, and that nothing changes before the
/// restart.
pub fn updates_text_available(lang: Language, version: &str) -> String {
    message!(lang, "updates-text-available", version = version)
}

/// A release that only offers items.
pub fn updates_text_offered(lang: Language, release: &str) -> String {
    message!(lang, "updates-text-offered", release = release)
}

pub fn updates_downloading_release(lang: Language, release: &str) -> String {
    message!(lang, "updates-downloading-release", release = release)
}

/// "3.1 MB of 14.2 MB".
pub fn updates_progress(lang: Language, done: &str, total: &str) -> String {
    message!(lang, "updates-progress", done = done, total = total)
}

pub fn updates_ready_headline(lang: Language, release: &str) -> String {
    message!(lang, "updates-ready-headline", release = release)
}

pub fn updates_installing(lang: Language, release: &str) -> String {
    message!(lang, "updates-installing", release = release)
}

/// A release's firmware, on its line: "Firmware 0.2.0".
pub fn updates_firmware_row(lang: Language, version: &str) -> String {
    message!(lang, "updates-firmware-row", version = version)
}

/// An item's files to download, when they are several: "3 files".
pub fn updates_files(lang: Language, count: usize) -> String {
    message!(lang, "updates-files", count = count)
}

/// The card's files a release withdraws: "2 files go from the card".
pub fn updates_removed(lang: Language, count: usize) -> String {
    message!(lang, "updates-removed", count = count)
}

/// The button: "Download 14.2 MB".
pub fn updates_download(lang: Language, size: &str) -> String {
    message!(lang, "updates-download", size = size)
}

/// A size in megabytes, with `places` decimals: "13.9 MB".
pub fn megabytes(lang: Language, megabytes: f64, places: usize) -> String {
    message!(lang, "megabytes", size = Arg::Decimal(megabytes, places))
}

/// The releases' server answered with an error.
pub fn update_failed_server(lang: Language, status: u16) -> String {
    message!(lang, "update-failed-server", status = i64::from(status))
}

/// Too little room on the card: the sizes needed and free, as [`megabytes`] writes them.
pub fn update_failed_space(lang: Language, needed: &str, free: &str) -> String {
    message!(lang, "update-failed-space", needed = needed, free = free)
}

/// A file not the one the release names: its name.
pub fn update_failed_file(lang: Language, file: &str) -> String {
    message!(lang, "update-failed-file", file = file)
}
