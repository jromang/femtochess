//! The player's files on the card: read at the start, a damaged one kept aside and told, and
//! written whole as they change.

use femtochess_core::interrupted::{self, Interrupted};
use femtochess_core::personal::{self, Problem};
use femtochess_platform::{Files, Store};
use femtochess_storage::{FolderFiles, Storage, aside};
use log::{info, warn};

use super::App;

/// Where a game in progress that cannot be read back goes, [`aside`].
const GAME: &str = "config/game.toml";

/// The player's files, as the application starts.
pub(crate) struct Reading {
    files: FolderFiles,
    /// The scripted runs leave the card as they found it.
    scripted: bool,
    /// The files kept aside, by their names there: the player is told.
    pub(crate) kept_aside: Vec<String>,
}

impl Reading {
    pub(crate) fn new(files: FolderFiles, scripted: bool) -> Reading {
        Reading {
            files,
            scripted,
            kept_aside: Vec::new(),
        }
    }

    /// The file `path` as `parse` reads its text; `None` when there is none. One that lost
    /// something, or cannot be read, is kept aside.
    pub(crate) fn read<T>(
        &mut self,
        path: &str,
        parse: impl FnOnce(&str) -> (T, Vec<Problem>),
    ) -> Option<T> {
        let read = if self.scripted {
            self.files.read(path).map(Some)
        } else {
            self.files.read_kept(path)
        };
        let bytes = match read {
            Ok(bytes) => bytes?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => {
                warn!("{path}: {e}");
                if !self.scripted {
                    let moved = self.files.move_aside(path);
                    self.was_kept(path, moved.map(|()| true));
                }
                return None;
            }
        };
        let (text, not_text) = personal::text(&bytes);
        let (value, mut problems) = parse(&text);
        problems.extend(not_text);
        for problem in &problems {
            warn!("{path}: {problem}");
        }
        if !self.scripted && problems.iter().any(Problem::loses) {
            let copied = self.files.copy_aside(path, &bytes);
            self.was_kept(path, copied);
        }
        Some(value)
    }

    /// The game in progress that the store kept. One that cannot be read back goes to the card,
    /// when there is one.
    pub(crate) fn interrupted(&mut self, store: &mut dyn Store, card: bool) -> Option<Interrupted> {
        let bytes = store.get(interrupted::KEY)?;
        let (text, _) = personal::text(&bytes);
        match Interrupted::parse(&text) {
            Ok(game) => return Some(game),
            Err(e) => warn!("the game in progress is not read: {e}"),
        }
        if card {
            let copied = self.files.copy_aside(GAME, &bytes);
            if copied.is_ok()
                && let Err(e) = store.remove(interrupted::KEY)
            {
                warn!("the game in progress is not removed: {e}");
            }
            self.was_kept(GAME, copied);
        }
        None
    }

    /// The file was kept aside, or was already, or could not be.
    fn was_kept(&mut self, path: &str, kept: std::io::Result<bool>) {
        let aside = aside(path);
        match kept {
            Ok(new) => {
                info!("{path}: kept as {aside}");
                if new {
                    let name = aside.rsplit('/').next().unwrap_or(&aside);
                    self.kept_aside.push(name.to_string());
                }
            }
            Err(e) => warn!("{path} not kept as {aside}: {e}"),
        }
    }
}

impl App {
    /// Writes a file of the player's: whether it is on the card. A power cut leaves the old one or
    /// the new one.
    pub(crate) fn keep(&mut self, path: &str, text: &str) -> bool {
        // The scripted demos leave the card as they found it.
        if self.scripted || !self.card {
            return false;
        }
        match self.files.write_atomic(path, text.as_bytes()) {
            Ok(()) => {
                info!("saved {path}");
                true
            }
            Err(e) => {
                warn!("could not save {path}: {e}");
                false
            }
        }
    }
}
