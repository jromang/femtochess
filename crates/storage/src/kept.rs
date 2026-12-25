//! What the player keeps: a file replaced whole or not at all, a damaged one kept aside.
//!
//! FAT and exFAT rename only to a free name, so a file cannot take another's place in one step. A
//! power cut may fall between any two of these:
//!
//! 1. the new file is written whole to `NAME.part`;
//! 2. `NAME` becomes `NAME.replaced`;
//! 3. `NAME.part` becomes `NAME`;
//! 4. `NAME.replaced` is removed.
//!
//! `NAME` missing beside a `NAME.replaced` is thus a cut between 2 and 3, when `NAME.part` is whole:
//! [`Storage::settle`] puts it in place. Without `NAME.replaced`, a `NAME.part` may be half of a file
//! and is never read. The PC follows the same steps, so that its tests are the board's.

use std::io;

use femtochess_platform::Files;
use log::{info, warn};

/// Of a file being written.
const PART: &str = ".part";
/// Of the old file, while the new one takes its place.
const REPLACED: &str = ".replaced";
/// Of a file that could not be read whole.
const DAMAGED: &str = ".bad";

/// Where a damaged file is kept: beside it, `config/settings.toml.bad`.
pub fn aside(path: &str) -> String {
    format!("{path}{DAMAGED}")
}

/// The personal files among a card's [`Files`]. Everything the player would miss is written by
/// [`Storage::write_atomic`] and read by [`Storage::read_kept`].
pub trait Storage: Files {
    /// The file as it was last written whole; `None` when there is none.
    fn read_kept(&mut self, path: &str) -> io::Result<Option<Vec<u8>>> {
        match self.read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            read => return read.map(Some),
        }
        if self.settle(path)? {
            self.read(path).map(Some)
        } else {
            Ok(None)
        }
    }

    /// Writes a file whole, in place of the old one if there is one: after a power cut or a
    /// failure, [`Storage::read_kept`] gives one or the other.
    fn write_atomic(&mut self, path: &str, bytes: &[u8]) -> io::Result<()> {
        // Its `.part` may be the only whole one left.
        self.settle(path)?;
        let part = format!("{path}{PART}");
        // Never through a link that would have its name.
        self.remove(&part)?;
        if let Err(e) = self.write(&part, bytes) {
            tidy(self, &part);
            return Err(e);
        }
        self.put_in_place(&part, path)
    }

    /// Puts `from`, written whole in the same folder, in place of the file `path`.
    fn put_in_place(&mut self, from: &str, path: &str) -> io::Result<()> {
        let part = format!("{path}{PART}");
        if from != part {
            // Half of a file, left by a cut: it would be taken for the new one.
            self.remove(&part)?;
        }
        if !self.exists(path) {
            return self.rename(from, path);
        }
        let replaced = format!("{path}{REPLACED}");
        self.remove(&replaced)?;
        self.rename(path, &replaced)?;
        if let Err(e) = self.rename(from, path) {
            self.rename(&replaced, path)?;
            tidy(self, from);
            return Err(e);
        }
        tidy(self, &replaced);
        Ok(())
    }

    /// Finishes a replacement that a power cut stopped, if one was: whether the file is there.
    fn settle(&mut self, path: &str) -> io::Result<bool> {
        if self.exists(path) {
            return Ok(true);
        }
        let replaced = format!("{path}{REPLACED}");
        if !self.exists(&replaced) {
            return Ok(false);
        }
        info!("{path}: its replacement was cut, and is finished");
        let part = format!("{path}{PART}");
        if self.exists(&part) {
            self.rename(&part, path)?;
            tidy(self, &replaced);
        } else {
            self.rename(&replaced, path)?;
        }
        Ok(true)
    }

    /// The names of the files right in the folder, as [`Files::list`], once the replacements that
    /// a power cut stopped there are finished.
    fn list_kept(&mut self, folder: &str) -> io::Result<Vec<String>> {
        let names = self.list(folder)?;
        let cut: Vec<&str> = names
            .iter()
            .filter_map(|name| name.strip_suffix(REPLACED))
            .collect();
        if cut.is_empty() {
            return Ok(names);
        }
        for name in cut {
            let path = format!("{folder}/{name}");
            if names.iter().any(|other| other == name) {
                tidy(self, &format!("{path}{REPLACED}"));
            } else if let Err(e) = self.settle(&path) {
                warn!("{path}: {e}");
            }
        }
        self.list(folder)
    }

    /// Keeps the `bytes` of a damaged file [`aside`], the file itself staying until it is written
    /// again: whether they were not there already. One copy is kept, the last.
    fn copy_aside(&mut self, path: &str, bytes: &[u8]) -> io::Result<bool> {
        let aside = aside(path);
        if self.read(&aside).is_ok_and(|kept| kept == bytes) {
            return Ok(false);
        }
        self.write_atomic(&aside, bytes)?;
        Ok(true)
    }

    /// Moves [`aside`] a file that cannot even be read.
    fn move_aside(&mut self, path: &str) -> io::Result<()> {
        let aside = aside(path);
        self.remove(&aside)?;
        self.rename(path, &aside)
    }
}

impl<F: Files + ?Sized> Storage for F {}

/// Removes what is of no more use. Left behind, it does no harm: the next write removes it.
fn tidy(files: &mut (impl Files + ?Sized), path: &str) {
    if let Err(e) = files.remove(path) {
        warn!("{path} not removed: {e}");
    }
}

#[cfg(test)]
mod tests;
