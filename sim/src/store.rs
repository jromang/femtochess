//! The simulator's stand-in for the board's NVS: one file per key in
//! `~/.local/share/femtochess/state/` (beside the SD folder, not in it), each written whole or not
//! at all (a temporary file, synced, then renamed over the old one).

use std::io::{self, Write};
use std::path::PathBuf;

use femtochess_platform::Store;

#[derive(Debug)]
pub struct FolderStore {
    dir: PathBuf,
}

impl FolderStore {
    pub fn new() -> FolderStore {
        let data = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."));
        FolderStore::at(data.join("femtochess").join("state"))
    }

    pub fn at(dir: PathBuf) -> FolderStore {
        FolderStore { dir }
    }

    /// A key's file: its letters, digits, `-` and `_` only.
    fn path(&self, key: &str) -> io::Result<PathBuf> {
        let safe = !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !safe {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad key"));
        }
        Ok(self.dir.join(key))
    }
}

impl Store for FolderStore {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path(key).ok()?).ok()
    }

    fn set(&mut self, key: &str, value: &[u8]) -> io::Result<()> {
        let path = self.path(key)?;
        std::fs::create_dir_all(&self.dir)?;
        let temporary = path.with_extension("tmp");
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(value)?;
        file.sync_all()?;
        std::fs::rename(&temporary, &path)
    }

    fn remove(&mut self, key: &str) -> io::Result<()> {
        match std::fs::remove_file(self.path(key)?) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            done => done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_kept_replaced_and_removed() {
        let dir = std::env::temp_dir().join(format!("femtochess-store-{}", std::process::id()));
        let mut store = FolderStore::at(dir.clone());
        assert_eq!(store.get("game"), None);
        store.set("game", b"one").expect("written");
        store.set("game", b"two").expect("replaced");
        assert_eq!(store.get("game").as_deref(), Some(&b"two"[..]));
        store.remove("game").expect("removed");
        store.remove("game").expect("removed again");
        assert_eq!(store.get("game"), None);
        assert!(store.set("../x", b"no").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
