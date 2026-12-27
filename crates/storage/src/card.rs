//! The SD card as a folder of the file system: where a board mounts it (`/sdcard`), or the folder
//! that stands for it on the PC.

use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use femtochess_bounded::read_whole;
use femtochess_platform::{Files, ReadSeek};
use log::warn;

/// The card's free space, in bytes, as the host can tell it: the board's file system's (FAT's),
/// the PC's folder's.
pub type FreeSpace = Arc<dyn Fn() -> std::io::Result<u64> + Send + Sync>;

/// The longest file read whole: the openings' names are 0.4 MB, the settings and the progress less.
/// What may be longer is opened.
const LONGEST: usize = 4 * 1024 * 1024;

/// Files under a root folder: the SD card.
#[derive(Clone)]
pub struct FolderFiles {
    root: PathBuf,
    free_space: Option<FreeSpace>,
}

impl std::fmt::Debug for FolderFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FolderFiles")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl FolderFiles {
    /// A separate tree of files on this card, confined to its own directory.
    pub fn beneath(&self, path: &str) -> std::io::Result<Self> {
        let root = self.resolve(path)?;
        self.folder(path)?;
        Ok(Self::with_free_space(root, self.free_space.clone()))
    }

    /// Opens a file read through a buffer of `buffer` bytes.
    pub fn open_with(&self, buffer: usize, path: &str) -> std::io::Result<Box<dyn ReadSeek>> {
        let file = std::fs::File::open(self.resolve(path)?)?;
        Ok(Box::new(std::io::BufReader::with_capacity(buffer, file)))
    }

    pub fn new(root: PathBuf) -> FolderFiles {
        FolderFiles {
            root,
            free_space: None,
        }
    }

    /// The card, whose free space `free_space` tells.
    pub fn with_free_space(root: PathBuf, free_space: Option<FreeSpace>) -> FolderFiles {
        FolderFiles { root, free_space }
    }

    /// The card's root in the file system.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The length of the file at `path` and the time of its last change, in nanoseconds since 1970;
    /// none for a file that is not there, or whose file system keeps no time.
    pub fn stamp(&self, path: &str) -> Option<(u64, u64)> {
        let metadata = self.resolve(path).ok()?.metadata().ok()?;
        let changed = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some((metadata.len(), changed.as_nanos().try_into().ok()?))
    }

    /// Whether a file can be written at `path` without following a link out of the card: a plain
    /// file is there, or nothing.
    pub fn is_plain_or_free(&self, path: &str) -> bool {
        match self.resolve(path).and_then(std::fs::symlink_metadata) {
            Ok(there) => there.is_file(),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        }
    }

    /// The path under the root; paths leaving the card are refused.
    fn resolve(&self, path: &str) -> std::io::Result<PathBuf> {
        let relative = Path::new(path);
        if !path.is_empty()
            && relative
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

/// Opens a file that the host names by its path, on the card or anywhere else (the weights and the
/// book given to the simulator).
pub fn open(path: &Path) -> std::io::Result<Box<dyn ReadSeek>> {
    let file = std::fs::File::open(path)?;
    Ok(Box::new(std::io::BufReader::new(file)))
}

/// A card's root where nothing is found nor written: no file system takes a zero in a name. For a
/// start that leaves out the card in its slot.
pub fn nowhere() -> PathBuf {
    PathBuf::from("\0")
}

/// Creates the folders of the file at `full`.
fn folders_of(full: &Path) -> std::io::Result<()> {
    match full.parent() {
        Some(parent) => std::fs::create_dir_all(parent),
        None => Ok(()),
    }
}

impl Files for FolderFiles {
    fn write(&mut self, path: &str, data: &[u8]) -> std::io::Result<()> {
        let full = self.resolve(path)?;
        folders_of(&full)?;
        let mut file = std::fs::File::create(full)?;
        file.write_all(data)?;
        file.sync_all()
    }

    fn read(&self, path: &str) -> std::io::Result<Vec<u8>> {
        let file = std::fs::File::open(self.resolve(path)?)?;
        read_whole(file, "a file", LONGEST).map_err(|e| match e {
            femtochess_bounded::Error::Io(e) => e,
            e => std::io::Error::new(std::io::ErrorKind::InvalidData, e),
        })
    }

    fn open(&self, path: &str) -> std::io::Result<Box<dyn ReadSeek>> {
        self.open_with(8 * 1024, path)
    }

    fn create(&mut self, path: &str) -> std::io::Result<Box<dyn Write + Send>> {
        let full = self.resolve(path)?;
        folders_of(&full)?;
        let file = std::fs::File::create(full)?;
        // The card's blocks: writes of a few kilobytes at a time.
        Ok(Box::new(std::io::BufWriter::with_capacity(16 * 1024, file)))
    }

    fn rename(&mut self, from: &str, to: &str) -> std::io::Result<()> {
        let (from, to) = (self.resolve(from)?, self.resolve(to)?);
        folders_of(&to)?;
        match std::fs::rename(&from, &to) {
            // FAT renames only to a free name: the old file goes first.
            Err(_) if to.is_file() && from.is_file() => {
                std::fs::remove_file(&to)?;
                std::fs::rename(&from, &to)
            }
            done => done,
        }
    }

    fn remove(&mut self, path: &str) -> std::io::Result<()> {
        match std::fs::remove_file(self.resolve(path)?) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            done => done,
        }
    }

    fn exists(&self, path: &str) -> bool {
        self.resolve(path).is_ok_and(|full| full.is_file())
    }

    fn list(&self, path: &str) -> std::io::Result<Vec<String>> {
        match std::fs::read_dir(self.resolve(path)?) {
            Ok(entries) => Ok(entries
                .filter_map(|entry| entry.inspect_err(|e| warn!("{path}: {e}")).ok())
                // A path is text here: another name cannot be asked for.
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    fn free_space(&self) -> std::io::Result<u64> {
        match &self.free_space {
            Some(free_space) => free_space(),
            None => Err(std::io::ErrorKind::Unsupported.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty card in the temporary folder.
    fn card(name: &str) -> (PathBuf, FolderFiles) {
        let root =
            std::env::temp_dir().join(format!("femtochess-card-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        (root.clone(), FolderFiles::new(root))
    }

    #[test]
    fn files_are_written_read_and_kept_on_the_card() {
        let (root, mut card) = card("rw");
        card.write("games/a.pgn", b"1. e4 *").expect("written");
        assert_eq!(card.read("games/a.pgn").expect("read"), b"1. e4 *");
        let mut text = String::new();
        std::io::Read::read_to_string(&mut card.open("games/a.pgn").expect("opened"), &mut text)
            .expect("read");
        assert_eq!(text, "1. e4 *");
        assert!(card.read("../a.pgn").is_err());
        assert!(card.write("/tmp/a.pgn", b"").is_err());
        assert_eq!(card.list("games").expect("listed"), ["a.pgn"]);
        assert!(card.list("nowhere").expect("no folder").is_empty());
        assert!(card.list("..").is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_file_too_long_to_be_read_whole() {
        let (root, mut card) = card("long");
        card.write("a.toml", &vec![b' '; LONGEST]).expect("written");
        assert_eq!(card.read("a.toml").expect("read").len(), LONGEST);
        card.write("a.toml", &vec![b' '; LONGEST + 1])
            .expect("written");
        let refused = card.read("a.toml").expect_err("too long");
        assert_eq!(refused.kind(), std::io::ErrorKind::InvalidData);
        assert!(card.open("a.toml").is_ok());
        let missing = card.read("b.toml").expect_err("no such file");
        assert_eq!(missing.kind(), std::io::ErrorKind::NotFound);
        let _ = std::fs::remove_dir_all(root);
    }

    /// A download: written in parts to a file of its own, then renamed over the old one; the old
    /// name's file removed; what is there, known.
    #[test]
    fn a_download_is_written_in_parts_then_renamed() {
        let (root, mut card) = card("download");
        card.write("voices/en-al.opus", b"old").expect("written");
        {
            let mut part = card.create("voices/en-al.opus.part").expect("created");
            part.write_all(b"new ").expect("written");
            part.write_all(b"voice").expect("written");
            part.flush().expect("flushed");
        }
        assert_eq!(card.read("voices/en-al.opus").expect("read"), b"old");
        card.rename("voices/en-al.opus.part", "voices/en-al.opus")
            .expect("renamed");
        assert_eq!(card.read("voices/en-al.opus").expect("read"), b"new voice");
        assert!(card.exists("voices/en-al.opus"));
        assert!(!card.exists("voices/en-al.opus.part"));
        assert!(!card.exists("voices"), "a folder is no file");
        // Into a folder not there yet; a file created again is emptied first.
        card.write("a.part", b"long content").expect("written");
        card.create("a.part")
            .and_then(|mut w| w.write_all(b"short").and_then(|()| w.flush()))
            .expect("created again");
        card.rename("a.part", "update/femtochess.bin")
            .expect("renamed");
        assert_eq!(card.read("update/femtochess.bin").expect("read"), b"short");
        // Removed, twice.
        card.remove("update/femtochess.bin").expect("removed");
        card.remove("update/femtochess.bin")
            .expect("removed again: nothing to do");
        assert!(!card.exists("update/femtochess.bin"));
        assert!(card.rename("nowhere", "elsewhere").is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn paths_leaving_the_card_are_refused() {
        let (root, mut card) = card("leave");
        for path in ["../x", "/tmp/x", "a/../../x", ""] {
            assert!(card.create(path).is_err(), "{path}");
            assert!(card.remove(path).is_err(), "{path}");
            assert!(card.rename("a", path).is_err(), "{path}");
            assert!(card.rename(path, "a").is_err(), "{path}");
            assert!(!card.exists(path), "{path}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_neither_plain_nor_free() {
        let (root, mut card) = card("link");
        assert!(card.is_plain_or_free("a.idx"));
        assert_eq!(card.stamp("a.idx"), None);
        card.write("a.idx", b"four").expect("written");
        assert!(card.is_plain_or_free("a.idx"));
        assert_eq!(card.stamp("a.idx").map(|(length, _)| length), Some(4));
        std::os::unix::fs::symlink(root.join("a.idx"), root.join("b.idx")).expect("link");
        assert!(!card.is_plain_or_free("b.idx"));
        assert!(!card.is_plain_or_free("../b.idx"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_free_space_is_the_hosts() {
        let (root, card) = card("space");
        assert_eq!(
            card.free_space().map_err(|e| e.kind()),
            Err(std::io::ErrorKind::Unsupported)
        );
        let card = FolderFiles::with_free_space(root, Some(Arc::new(|| Ok(1234))));
        assert_eq!(card.free_space().ok(), Some(1234));
        assert_eq!(card.clone().free_space().ok(), Some(1234));
    }
}
