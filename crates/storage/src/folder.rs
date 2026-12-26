//! A folder of the card opened to a stranger: a browser names its files.

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

use log::warn;

use crate::FolderFiles;

/// A folder of the card, reached without following a link, which could lead out of the card. Its
/// files go by their names; the caller refuses what is not one.
#[derive(Clone, Debug)]
pub struct Folder {
    path: PathBuf,
}

/// A file of a [`Folder`], read as it comes.
#[derive(Debug)]
pub struct Opened {
    file: File,
    length: u64,
}

impl Opened {
    pub fn length(&self) -> u64 {
        self.length
    }
}

impl Read for Opened {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file.read(buf)
    }
}

impl Seek for Opened {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}

/// A file being written, under a name that nothing had.
#[derive(Debug)]
pub struct NewFile(File);

impl NewFile {
    /// The file is whole: returns once it is on the card.
    pub fn finish(self) -> io::Result<()> {
        self.0.sync_all()
    }
}

impl Write for NewFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl FolderFiles {
    /// The folder at `path`, there or not yet.
    pub fn folder(&self, path: &str) -> io::Result<Folder> {
        let mut reached = self.root().to_path_buf();
        for part in path.split('/') {
            reached.push(part);
            if reached.is_symlink() {
                return Err(io::Error::other(format!("{part} is a link")));
            }
        }
        Ok(Folder { path: reached })
    }
}

impl Folder {
    /// Creates it if it is not there.
    pub fn create(&self) -> io::Result<()> {
        std::fs::create_dir_all(&self.path)
    }

    /// The names of its files, in the folder's order, neither folders nor links among them.
    pub fn names(&self) -> io::Result<impl Iterator<Item = io::Result<String>> + use<>> {
        let entries = match std::fs::read_dir(&self.path) {
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            entries => Some(entries?),
        };
        let name = |entry: io::Result<std::fs::DirEntry>| {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => return Some(Err(e)),
            };
            match entry.file_type() {
                Ok(kind) if kind.is_file() => entry.file_name().into_string().ok().map(Ok),
                Ok(_) => None,
                Err(e) => Some(Err(e)),
            }
        };
        Ok(entries.into_iter().flatten().filter_map(name))
    }

    /// Opens a plain file: [`ErrorKind::NotFound`] for anything else.
    pub fn open(&self, name: &str) -> io::Result<Opened> {
        let path = self.path.join(name);
        if path.is_symlink() || !path.is_file() {
            return Err(ErrorKind::NotFound.into());
        }
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        Ok(Opened { file, length })
    }

    /// Whether nothing has this name, not even a link that leads nowhere.
    pub fn is_free(&self, name: &str) -> io::Result<bool> {
        let path = self.path.join(name);
        Ok(!path.is_symlink() && !path.try_exists()?)
    }

    /// Creates a file to write; fails when something has its name.
    pub fn create_new(&self, name: &str) -> io::Result<NewFile> {
        let path = self.path.join(name);
        let file = OpenOptions::new().create_new(true).write(true).open(path)?;
        Ok(NewFile(file))
    }

    /// Removes a file that is of no more use, if it is there.
    pub fn discard(&self, name: &str) {
        if let Err(e) = std::fs::remove_file(self.path.join(name))
            && e.kind() != ErrorKind::NotFound
        {
            warn!("{name} stays on the card: {e}");
        }
    }
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn names(folder: &Folder) -> Vec<String> {
        let names = folder.names().expect("a folder");
        names.collect::<io::Result<_>>().expect("its files")
    }

    #[test]
    fn only_the_cards_own_plain_files_are_reached() {
        let root = std::env::temp_dir().join(format!("femtochess-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let card = FolderFiles::new(root.clone());
        let games = card.folder("deep/games").expect("no link");
        assert!(names(&games).is_empty(), "not there yet");
        games.create().expect("created");
        let mut file = games.create_new("a.pgn").expect("new");
        file.write_all(b"1. e4 *").expect("written");
        file.finish().expect("on the card");
        assert!(games.create_new("a.pgn").is_err(), "taken");
        std::fs::create_dir(root.join("deep/games/folder")).expect("a folder");
        symlink(root.join("nowhere"), root.join("deep/games/link")).expect("a link");
        assert_eq!(names(&games), ["a.pgn"]);

        let mut opened = games.open("a.pgn").expect("a file");
        assert_eq!(opened.length(), 7);
        let mut text = String::new();
        opened.read_to_string(&mut text).expect("read");
        assert_eq!(text, "1. e4 *");
        for name in ["folder", "link", "none"] {
            let refused = games.open(name).expect_err("no plain file");
            assert_eq!(refused.kind(), ErrorKind::NotFound, "{name}");
        }
        for (name, free) in [
            ("a.pgn", false),
            ("link", false),
            ("folder", false),
            ("b", true),
        ] {
            assert_eq!(games.is_free(name).expect("known"), free, "{name}");
        }
        games.discard("a.pgn");
        games.discard("a.pgn");
        assert!(names(&games).is_empty());

        // A link on the way to the folder.
        symlink(root.join("deep"), root.join("other")).expect("a link");
        assert!(card.folder("other/games").is_err());
        assert!(card.folder("other").is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
