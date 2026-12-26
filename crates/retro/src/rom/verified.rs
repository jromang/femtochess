//! A set's files read from its archive, and the proof that they are the catalogue's.

use std::fmt;

use sha2::{Digest, Sha256};

use super::{CARTRIDGES, machine, set_files};
use crate::zip::{entries, extract};

/// The files of a machine's or a cartridge's set, one after the other in the order the machine
/// reads them. Only [`load_set`] and [`load_set_with`] make one, once each file has the
/// catalogue's size and SHA-256: a machine built from it reads its program at fixed offsets.
#[derive(Clone)]
pub struct VerifiedSet {
    set: &'static str,
    bytes: Vec<u8>,
}

impl VerifiedSet {
    /// The MAME set, or the machine's identifier when it shares another's archive.
    pub fn set(&self) -> &'static str {
        self.set
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// A set of the right size without its program, for the tests that need no ROM.
    #[cfg(test)]
    pub(crate) fn blank(set: &str) -> VerifiedSet {
        let size = set_files(set).map(|file| file.size).sum();
        VerifiedSet::made_of(set, vec![0; size])
    }

    /// `bytes` in the place of `set`'s program.
    #[cfg(test)]
    pub(crate) fn made_of(set: &str, bytes: Vec<u8>) -> VerifiedSet {
        let set = identity(set).unwrap_or_else(|| panic!("{set} is not in the catalogue"));
        VerifiedSet { set, bytes }
    }
}

impl fmt::Debug for VerifiedSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VerifiedSet")
            .field("set", &self.set)
            .field("size", &self.bytes.len())
            .finish()
    }
}

/// The catalogue's own name for `set`.
fn identity(set: &str) -> Option<&'static str> {
    let cartridge = || CARTRIDGES.iter().find(|cartridge| cartridge.set == set);
    machine(set)
        .map(|machine| machine.set)
        .or_else(|| cartridge().map(|cartridge| cartridge.set))
}

/// Why an archive gives no set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SetError {
    #[error("the set is not in the catalogue")]
    Unknown,
    /// No file of the archive has its size and its CRC-32.
    #[error("{0} is not in the archive")]
    Missing(&'static str),
    #[error("{0} cannot be unpacked")]
    Damaged(&'static str),
    #[error("{0} is not the catalogue's")]
    Other(&'static str),
    /// The SHA-256 failed, which the board has in hardware.
    #[error("{0} could not be checked")]
    Unchecked(&'static str),
}

/// A machine's program in chip order, checked against the catalogue.
pub fn load_set(zip: &[u8], set: &str) -> Result<VerifiedSet, SetError> {
    load_set_with(zip, set, |bytes| Some(Sha256::digest(bytes).into()))
}

/// As [`load_set`], using the board's SHA-256. The ZIP directory CRC locates
/// each chip. Its expected size bounds extraction and its SHA-256 verifies it.
pub fn load_set_with(
    zip: &[u8],
    set: &str,
    sha256: impl Fn(&[u8]) -> Option<[u8; 32]>,
) -> Result<VerifiedSet, SetError> {
    let set = identity(set).ok_or(SetError::Unknown)?;
    let entries = entries(zip);
    let mut bytes = Vec::new();
    for file in set_files(set) {
        let entry = entries
            .iter()
            .find(|e| e.crc == file.crc32 && e.size == file.size)
            .ok_or(SetError::Missing(file.file))?;
        let chip = extract(zip, entry).ok_or(SetError::Damaged(file.file))?;
        if sha256(&chip).ok_or(SetError::Unchecked(file.file))? != file.sha256 {
            return Err(SetError::Other(file.file));
        }
        bytes.extend_from_slice(&chip);
    }
    Ok(VerifiedSet { set, bytes })
}
