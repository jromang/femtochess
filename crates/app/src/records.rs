//! What the device keeps of the player's: their files on the card, and the store's few values (the
//! NVS on a board), which a power cut must not lose. A scripted run keeps nothing: it leaves both
//! as it found them.

use std::collections::HashMap;

use femtochess_core::interrupted::{self, Interrupted};
use femtochess_platform::{DateTime, Files as _, Store};
use femtochess_storage::{FolderFiles, Storage as _};
use log::{info, warn};

use crate::games;

/// Whether what changes is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keeps {
    Changes,
    /// A scripted run's: the card and the store stay as they were found.
    Nothing,
}

impl Keeps {
    pub(crate) fn of(scripted: bool) -> Keeps {
        if scripted {
            Keeps::Nothing
        } else {
            Keeps::Changes
        }
    }
}

pub(crate) struct Records {
    files: FolderFiles,
    personal: Option<FolderFiles>,
    store: Box<dyn Store>,
    keeps: Keeps,
    /// A card to save to.
    card: bool,
    /// The file of each game already saved, by the session's game id.
    games: HashMap<u64, String>,
    /// How many times the profiles' list was written, for the browsers that show it: none when it
    /// is not kept.
    profiles: Option<u64>,
}

impl Records {
    pub(crate) fn new(
        files: FolderFiles,
        store: Box<dyn Store>,
        keeps: Keeps,
        card: bool,
    ) -> Records {
        Records {
            personal: Some(files.clone()),
            files,
            store,
            keeps,
            card,
            games: HashMap::new(),
            profiles: (card && keeps == Keeps::Changes).then_some(0),
        }
    }

    pub(crate) fn files(&self) -> &FolderFiles {
        &self.files
    }

    pub(crate) fn files_mut(&mut self) -> &mut FolderFiles {
        &mut self.files
    }

    pub(crate) fn personal(&mut self) -> Option<&mut FolderFiles> {
        self.personal.as_mut()
    }

    pub(crate) fn select(&mut self, files: Option<FolderFiles>) {
        self.games.clear();
        self.personal = files;
    }

    pub(crate) fn has_card(&self) -> bool {
        self.card
    }

    /// The player's files change: there is a card, and the run is not a scripted one.
    pub(crate) fn writes(&self) -> bool {
        self.card && self.keeps == Keeps::Changes
    }

    /// Writes a file of the player's: whether it is on the card. A power cut leaves the old one or
    /// the new one.
    pub(crate) fn keep(&mut self, path: &str, text: &str) -> bool {
        if !self.writes() {
            return false;
        }
        Self::write(&mut self.files, path, text)
    }

    pub(crate) fn keep_personal(&mut self, path: &str, text: &str) {
        if self.writes()
            && let Some(files) = self.personal()
        {
            Self::write(files, path, text);
        }
    }

    fn write(files: &mut FolderFiles, path: &str, text: &str) -> bool {
        match files.write_atomic(path, text.as_bytes()) {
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

    /// Keeps the game in progress where a power cut cannot lose it, or forgets it.
    pub(crate) fn persist(&mut self, game: Option<&Interrupted>) {
        if self.keeps == Keeps::Nothing || self.personal.is_none() {
            return;
        }
        let done = match game {
            Some(game) => self.store.set(interrupted::KEY, game.to_text().as_bytes()),
            None => self.store.remove(interrupted::KEY),
        };
        if let Err(e) = done {
            warn!("could not keep the game in progress: {e}");
        }
    }

    /// The game in progress that the store kept, as it was written.
    pub(crate) fn interrupted(&self) -> Option<Vec<u8>> {
        self.store.get(interrupted::KEY)
    }

    /// The file of the game `id`, the same each time it is saved: named after `date`, else
    /// numbered.
    pub(crate) fn game_path(&mut self, id: u64, date: Option<&DateTime>) -> Option<String> {
        if let Some(path) = self.games.get(&id) {
            return Some(path.clone());
        }
        let files = self.personal.as_ref()?;
        let path = games::new_path(date, self.store.as_mut(), |p| files.exists(p));
        self.games.insert(id, path.clone());
        Some(path)
    }

    /// Whether what changes is written.
    pub(crate) fn keeps(&self) -> Keeps {
        self.keeps
    }

    /// A value of the store: none in a scripted run, which starts afresh.
    pub(crate) fn recall(&self, key: &str) -> Option<String> {
        if self.keeps == Keeps::Nothing {
            return None;
        }
        String::from_utf8(self.store.get(key)?)
            .inspect_err(|e| warn!("the store's {key}: {e}"))
            .ok()
    }

    /// Keeps a value of the store.
    pub(crate) fn remember(&mut self, key: &str, value: &str) -> std::io::Result<()> {
        if self.keeps == Keeps::Nothing {
            return Ok(());
        }
        self.store.set(key, value.as_bytes())
    }

    /// Asks something of the next start, a scripted run's too.
    pub(crate) fn ask_next_start(&mut self, key: &str) -> std::io::Result<()> {
        self.store.set(key, b"1")
    }

    /// The number of the profiles' list, which changes with it: none when it is not kept.
    pub(crate) fn profiles_revision(&self) -> Option<u64> {
        self.profiles
    }

    pub(crate) fn profiles_changed(&mut self) {
        self.profiles = self.profiles.map(|revision| revision.wrapping_add(1));
    }
}
