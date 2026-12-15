//! The SD card as a folder of the file system: where a board mounts it (`/sdcard`), or the folder
//! that stands for it on the PC.

use std::path::{Component, Path, PathBuf};

use femtochess_platform::{Files, ReadSeek};

/// Files under a root folder: the SD card.
#[derive(Debug)]
pub struct FolderFiles {
    root: PathBuf,
}

impl FolderFiles {
    pub fn new(root: PathBuf) -> FolderFiles {
        FolderFiles { root }
    }

    /// The card's root in the file system.
    pub fn root(&self) -> &Path {
        &self.root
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_written_read_and_kept_on_the_card() {
        let root = std::env::temp_dir().join(format!("femtochess-card-{}", std::process::id()));
        let mut card = FolderFiles::new(root.clone());
        card.write("games/a.pgn", b"1. e4 *").expect("written");
        assert_eq!(card.read("games/a.pgn").expect("read"), b"1. e4 *");
        let mut text = String::new();
        std::io::Read::read_to_string(&mut card.open("games/a.pgn").expect("opened"), &mut text)
            .expect("read");
        assert_eq!(text, "1. e4 *");
        assert!(card.read("../a.pgn").is_err());
        assert!(card.write("/tmp/a.pgn", b"").is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
