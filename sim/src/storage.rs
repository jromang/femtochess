//! The SD card on the PC: a folder.

use std::path::{Component, Path, PathBuf};

use femtochess_platform::{Files, ReadSeek};

/// Files under a root folder that stands for the SD card.
#[derive(Debug)]
pub struct FolderFiles {
    root: PathBuf,
}

impl FolderFiles {
    pub fn new(root: PathBuf) -> FolderFiles {
        FolderFiles { root }
    }

    /// The default card: `$XDG_DATA_HOME/femtochess/sd`, else `~/.local/share/femtochess/sd`.
    pub fn default_root() -> PathBuf {
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_default();
        data.join("femtochess/sd")
    }

    /// The path under the root; paths leaving the card are refused.
    fn resolve(&self, path: &str) -> std::io::Result<PathBuf> {
        let relative = Path::new(path);
        if relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        {
            Ok(self.root.join(relative))
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("not a path on the card: {path}"),
            ))
        }
    }
}

impl Files for FolderFiles {
    fn write(&mut self, path: &str, data: &[u8]) -> std::io::Result<()> {
        let full = self.resolve(path)?;
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(full, data)
    }

    fn read(&self, path: &str) -> std::io::Result<Vec<u8>> {
        std::fs::read(self.resolve(path)?)
    }

    fn open(&self, path: &str) -> std::io::Result<Box<dyn ReadSeek>> {
        let file = std::fs::File::open(self.resolve(path)?)?;
        Ok(Box::new(std::io::BufReader::new(file)))
    }
}
