//! A set's files read from its archive, and the proof that they are the catalogue's.

use std::fmt;
use std::io::{Read, Seek};

use sha2::{Digest, Sha256};

use crate::archive::Directory;
use crate::zip::{entries, extract};
use crate::{CARTRIDGES, machine, set_files};

#[cfg(any(test, feature = "samples"))]
mod samples;

/// The files of a machine's or a cartridge's set, one after the other in the order the machine
/// reads them. The loaders construct one only once each file has the
/// catalogue's size and SHA-256: a machine built from it reads its program at fixed offsets.
#[derive(Clone)]
pub struct VerifiedSet {
    set: &'static str,
    bytes: bytes::Bytes,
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
        self.bytes.into()
    }

    /// Keep a single backing allocation when DOS opens several files from
    /// the same verified set, including across takebacks.
    pub fn shared_bytes(&self) -> bytes::Bytes {
        self.bytes.clone()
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
    #[error("insufficient memory for the verified set")]
    NoMemory,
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

/// A card archive failed before its verified program could be mounted.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error(transparent)]
    Archive(#[from] femtochess_bounded::Error),
    #[error(transparent)]
    Set(#[from] SetError),
    #[error("could not unpack {file}")]
    Extract {
        file: &'static str,
        #[source]
        source: std::io::Error,
    },
}

/// Verify a seekable card archive without holding it alongside the
/// uncompressed set. The largest DOS graphics file alone takes 12 MB.
pub fn read_set(input: &mut (impl Read + Seek), set: &str) -> Result<VerifiedSet, ReadError> {
    let set = identity(set).ok_or(SetError::Unknown)?;
    let bytes = extract_set(input, set, |total| {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(total)
            .map_err(|_| SetError::NoMemory)?;
        Ok(bytes)
    })?;
    Ok(VerifiedSet {
        set,
        bytes: bytes.into(),
    })
}

/// Check the menu entry even when the running game already holds the
/// largest set that fits in PSRAM.
pub fn check_set(input: &mut (impl Read + Seek), set: &str) -> Result<(), ReadError> {
    let set = identity(set).ok_or(SetError::Unknown)?;
    extract_set(input, set, |_| Ok(std::io::sink()))?;
    Ok(())
}

fn extract_set<W: std::io::Write>(
    input: &mut (impl Read + Seek),
    set: &str,
    destination: impl FnOnce(usize) -> Result<W, SetError>,
) -> Result<W, ReadError> {
    let mut directory = Directory::open(input)?;
    let files = set_files(set).collect::<Vec<_>>();
    // Keep at most one location per catalogue file, regardless of the
    // number of unrelated entries or duplicate names on the card.
    let mut entries = std::collections::BTreeMap::new();
    while let Some(entry) = directory.next_member(input)? {
        if files
            .iter()
            .any(|f| f.size == entry.size && f.crc32 == entry.crc)
        {
            entries.entry((entry.size, entry.crc)).or_insert(entry);
        }
    }
    let members = files
        .iter()
        .map(|file| {
            entries
                .get(&(file.size, file.crc32))
                .ok_or(SetError::Missing(file.file))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let total = files
        .iter()
        .try_fold(0usize, |sum, f| sum.checked_add(f.size))
        .ok_or(SetError::NoMemory)?;
    let mut output = destination(total)?;
    for (file, entry) in files.iter().zip(members) {
        let hash = entry
            .extract(input, &mut output)
            .map_err(|source| ReadError::Extract {
                file: file.file,
                source,
            })?;
        if hash != file.sha256 {
            return Err(SetError::Other(file.file).into());
        }
    }
    Ok(output)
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
    // The compressed archive stays live throughout verification. Growing the
    // output by doubling can need both the old and new buffers in PSRAM.
    let size = set_files(set)
        .try_fold(0usize, |total, file| total.checked_add(file.size))
        .ok_or(SetError::NoMemory)?;
    let mut bytes = Vec::new();
    for file in set_files(set) {
        let entry = entries
            .iter()
            .find(|e| e.crc == file.crc32 && e.size == file.size)
            .ok_or(SetError::Missing(file.file))?;
        if bytes.capacity() == 0 {
            bytes
                .try_reserve_exact(size)
                .map_err(|_| SetError::NoMemory)?;
        }
        let chip = extract(zip, entry).ok_or(SetError::Damaged(file.file))?;
        if sha256(&chip).ok_or(SetError::Unchecked(file.file))? != file.sha256 {
            return Err(SetError::Other(file.file));
        }
        bytes.extend_from_slice(&chip);
    }
    Ok(VerifiedSet {
        set,
        bytes: bytes.into(),
    })
}
