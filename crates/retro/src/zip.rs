//! Zip archives: their directory, and their files unpacked.

use std::io::Read;

/// A file in a zip archive, from its central directory.
pub(crate) struct Entry<'a> {
    pub(crate) name: &'a [u8],
    method: u16,
    pub(crate) crc: u32,
    packed: usize,
    pub(crate) size: usize,
    local: usize,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

pub(crate) fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The entries of a zip archive; none if it is not one.
pub(crate) fn entries(zip: &[u8]) -> Vec<Entry<'_>> {
    // The end of the central directory: its signature, searched from the end (past a comment).
    let Some(end) = (0..zip.len().saturating_sub(21))
        .rev()
        .take(0x1_0000 + 22)
        .find(|&at| u32_at(zip, at) == Some(0x0605_4b50))
    else {
        return Vec::new();
    };
    let (Some(count), Some(start)) = (u16_at(zip, end + 10), u32_at(zip, end + 16)) else {
        return Vec::new();
    };
    let mut at = start as usize;
    let mut out = Vec::new();
    for _ in 0..count {
        let Some((entry, next)) = entry_at(zip, at) else {
            break;
        };
        out.push(entry);
        at = next;
    }
    out
}

/// The central directory's entry at `at`, and where the next one starts.
fn entry_at(zip: &[u8], at: usize) -> Option<(Entry<'_>, usize)> {
    if u32_at(zip, at)? != 0x0201_4b50 {
        return None;
    }
    let name_len = usize::from(u16_at(zip, at + 28)?);
    let next = at
        + 46
        + name_len
        + usize::from(u16_at(zip, at + 30)?)
        + usize::from(u16_at(zip, at + 32)?);
    Some((
        Entry {
            name: zip.get(at + 46..at + 46 + name_len)?,
            method: u16_at(zip, at + 10)?,
            crc: u32_at(zip, at + 16)?,
            packed: u32_at(zip, at + 20)? as usize,
            size: u32_at(zip, at + 24)? as usize,
            local: u32_at(zip, at + 42)? as usize,
        },
        next,
    ))
}

/// An entry's bytes, unpacked (stored or deflated) and checked against its CRC-32.
pub(crate) fn unpack(zip: &[u8], entry: &Entry<'_>) -> Option<Vec<u8>> {
    let bytes = extract(zip, entry)?;
    (crc32(&bytes) == entry.crc).then(|| bytes.into_owned())
}

/// The caller verifies the bytes before using them. Stored entries borrow the ZIP.
pub(crate) fn extract<'a>(zip: &'a [u8], entry: &Entry<'_>) -> Option<std::borrow::Cow<'a, [u8]>> {
    use std::borrow::Cow;
    if u32_at(zip, entry.local)? != 0x0403_4b50 {
        return None;
    }
    let data = entry.local
        + 30
        + usize::from(u16_at(zip, entry.local + 26)?)
        + usize::from(u16_at(zip, entry.local + 28)?);
    let bytes = zip.get(data..data.checked_add(entry.packed)?)?;
    let unpacked = match entry.method {
        0 => Cow::Borrowed(bytes),
        8 => {
            let mut out = Vec::with_capacity(entry.size);
            flate2::read::DeflateDecoder::new(bytes)
                .take(entry.size as u64 + 1)
                .read_to_end(&mut out)
                .ok()?;
            Cow::Owned(out)
        }
        _ => return None,
    };
    (unpacked.len() == entry.size).then_some(unpacked)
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
