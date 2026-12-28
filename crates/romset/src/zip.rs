//! Zip archives: their directory, and their files unpacked. Every offset and size in one is a claim,
//! which nothing here believes.

use std::borrow::Cow;
use std::io::Read;

use femtochess_bounded::{Bytes, Error};

pub mod archive;

const END: [u8; 4] = 0x0605_4b50u32.to_le_bytes();
const DIRECTORY: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;
/// The end's length without the archive's comment, and the longest comment.
const END_LENGTH: usize = 22;
const LONGEST_COMMENT: usize = 0xffff;

/// The largest file unpacked: a ROM is a few megabytes at most, a collection of archives more.
pub(crate) const LARGEST: usize = 64 << 20;
/// The most a deflated byte gives: 258 bytes from two bits.
const INFLATION: usize = 1032;

/// A file in a zip archive, from its central directory.
pub(crate) struct Entry<'a> {
    pub(crate) name: &'a [u8],
    method: u16,
    pub(crate) crc: u32,
    packed: usize,
    pub(crate) size: usize,
    local: u64,
}

/// The entries of a zip archive, up to the first that is damaged; none if it is not one.
pub(crate) fn entries(zip: &[u8]) -> Vec<Entry<'_>> {
    let mut out = Vec::new();
    let Ok((count, mut directory)) = directory(zip) else {
        return out;
    };
    for _ in 0..count {
        let Ok(entry) = entry(&mut directory) else {
            break;
        };
        out.push(entry);
    }
    out
}

/// How many entries an archive says it has, and its central directory.
fn directory(zip: &[u8]) -> Result<(u16, Bytes<'_>), Error> {
    // The end of the central directory: its signature, searched from the end (past a comment).
    let end = zip
        .windows(END_LENGTH)
        .rev()
        .take(LONGEST_COMMENT + 1)
        .find(|end| end.starts_with(&END))
        .ok_or(Error::CutShort)?;
    let mut end = Bytes::new(end);
    // The signature, the disks' numbers, and the entries on this disk.
    end.take(10)?;
    let count = end.u16()?;
    // The directory's length.
    end.take(4)?;
    Ok((count, Bytes::at(zip, end.u32()?.into())?))
}

/// The central directory's next entry.
fn entry<'a>(directory: &mut Bytes<'a>) -> Result<Entry<'a>, Error> {
    if directory.u32()? != DIRECTORY {
        return Err(Error::CutShort);
    }
    // The versions and the flags.
    directory.take(6)?;
    let method = directory.u16()?;
    // The time and the date.
    directory.take(4)?;
    let (crc, packed, size) = (directory.u32()?, directory.u32()?, directory.u32()?);
    let name = directory.u16()?;
    let extra = usize::from(directory.u16()?) + usize::from(directory.u16()?);
    // The disk and the attributes.
    directory.take(8)?;
    let local = directory.u32()?;
    let name = directory.take(name.into())?;
    directory.take(extra)?;
    Ok(Entry {
        name,
        method,
        crc,
        packed: packed as usize,
        size: size as usize,
        local: local.into(),
    })
}

/// An entry's bytes, unpacked (stored or deflated) and checked against its CRC-32.
pub(crate) fn unpack(zip: &[u8], entry: &Entry<'_>) -> Option<Vec<u8>> {
    let bytes = extract(zip, entry)?;
    (crc32(&bytes) == entry.crc).then(|| bytes.into_owned())
}

/// The caller verifies the bytes before using them. Stored entries borrow the ZIP.
pub(crate) fn extract<'a>(zip: &'a [u8], entry: &Entry<'_>) -> Option<Cow<'a, [u8]>> {
    let packed = packed(zip, entry).ok()?;
    let unpacked = match entry.method {
        0 => Cow::Borrowed(packed),
        // The room asked for is no more than these bytes can fill.
        8 if entry.size <= LARGEST.min(packed.len().saturating_mul(INFLATION)) => {
            let mut out = Vec::with_capacity(entry.size);
            flate2::read::DeflateDecoder::new(packed)
                .take(entry.size as u64 + 1)
                .read_to_end(&mut out)
                .ok()?;
            Cow::Owned(out)
        }
        _ => return None,
    };
    (unpacked.len() == entry.size).then_some(unpacked)
}

/// An entry's bytes as the archive holds them, after its local header.
fn packed<'a>(zip: &'a [u8], entry: &Entry<'_>) -> Result<&'a [u8], Error> {
    let mut local = Bytes::at(zip, entry.local)?;
    if local.u32()? != LOCAL {
        return Err(Error::CutShort);
    }
    // What the directory says too.
    local.take(22)?;
    let skipped = usize::from(local.u16()?) + usize::from(local.u16()?);
    local.take(skipped)?;
    local.take(entry.packed)
}

/// The file in a zip archive whose CRC-32 is `crc`, unpacked and checked.
pub fn from_zip(zip: &[u8], crc: u32) -> Option<Vec<u8>> {
    entries(zip)
        .iter()
        .find(|e| e.crc == crc)
        .and_then(|e| unpack(zip, e))
}

/// The CRC-32 of zip files.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    crc.sum()
}
