//! ZIP32 collections on storage. An archive name never becomes a path on the card.
use super::{END, END_LENGTH, INFLATION, LOCAL, LONGEST_COMMENT, entry};
use femtochess_bounded::{Bytes, Error, Source};
use sha2::{Digest, Sha256};
use std::io::{self, Read, Seek, SeekFrom, Write};

const FIXED: usize = 46;
const META: usize = 8192;

/// Coordinates in the central directory, so an outer file can be closed while reading a child.
#[derive(Debug)]
pub struct Directory {
    start: u64,
    at: u64,
    end: u64,
    left: u16,
}

/// A possible chip or a nested archive. No memory depends on its uncompressed size.
#[derive(Debug)]
pub struct Member {
    pub nested: bool,
    pub size: usize,
    pub crc: u32,
    start: u64,
    packed: u64,
    method: u16,
}

impl Directory {
    pub fn open(file: &mut (impl Read + Seek)) -> Result<Self, Error> {
        let mut src = Source::new(file)?;
        let max = END_LENGTH + LONGEST_COMMENT;
        let start = src.len().saturating_sub(max as u64);
        src.seek(start)?;
        let tail = src.bytes("zip tail", src.left(), max)?;
        let (offset, _) = tail
            .windows(END_LENGTH)
            .enumerate()
            .rev()
            .find(|(i, h)| {
                h.starts_with(&END)
                    && usize::from(u16::from_le_bytes([h[20], h[21]]))
                        == tail.len() - i - END_LENGTH
            })
            .ok_or(Error::CutShort)?;
        let mut end = Bytes::new(&tail[offset..]);
        end.take(4)?;
        if end.u32()? != 0 {
            return Err(Error::CutShort);
        }
        let left = end.u16()?;
        if end.u16()? != left || left == u16::MAX {
            return Err(Error::CutShort);
        }
        let bytes = u64::from(end.u32()?);
        let at = u64::from(end.u32()?);
        let limit = start.checked_add(offset as u64).ok_or(Error::CutShort)?;
        if at.checked_add(bytes) != Some(limit) || u64::from(left) * FIXED as u64 > bytes {
            return Err(Error::CutShort);
        }
        Ok(Self {
            start: at,
            at,
            end: limit,
            left,
        })
    }

    pub fn next_member(&mut self, file: &mut (impl Read + Seek)) -> Result<Option<Member>, Error> {
        if self.left == 0 {
            return if self.at == self.end {
                Ok(None)
            } else {
                Err(Error::CutShort)
            };
        }
        let mut src = Source::new(file)?;
        src.seek(self.at)?;
        let fixed = src.array::<FIXED>()?;
        let mut lengths = Bytes::at(&fixed, 28)?;
        let extra =
            usize::from(lengths.u16()?) + usize::from(lengths.u16()?) + usize::from(lengths.u16()?);
        let next = src
            .at()
            .checked_add(extra as u64)
            .filter(|n| *n <= self.end)
            .ok_or(Error::CutShort)?;
        if extra > META || fixed[8] & 1 != 0 {
            return Err(Error::CutShort);
        }
        let mut record = fixed.to_vec();
        record.resize(FIXED + extra, 0);
        src.read(&mut record[FIXED..])?;
        let e = entry(&mut Bytes::new(&record))?;
        let nested = e
            .name
            .last_chunk::<4>()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(b".zip"));
        src.seek(e.local)?;
        if src.u32()? != LOCAL {
            return Err(Error::CutShort);
        }
        src.skip(2)?;
        if src.u16()? & 1 != 0 || src.u16()? != e.method {
            return Err(Error::CutShort);
        }
        src.skip(16)?;
        let skip = u64::from(src.u16()?) + u64::from(src.u16()?);
        src.skip(skip)?;
        let packed = e.packed as u64;
        if src
            .at()
            .checked_add(packed)
            .is_none_or(|end| end > self.start)
            || e.size > e.packed.saturating_mul(INFLATION)
        {
            return Err(Error::CutShort);
        }
        self.left -= 1;
        self.at = next;
        Ok(Some(Member {
            nested,
            size: e.size,
            crc: e.crc,
            start: src.at(),
            packed,
            method: e.method,
        }))
    }
}

impl Member {
    /// Size and checksum are verified before the caller can use the staged result.
    pub fn extract(
        &self,
        file: &mut (impl Read + Seek),
        out: &mut impl Write,
    ) -> io::Result<[u8; 32]> {
        file.seek(SeekFrom::Start(self.start))?;
        let packed = file.take(self.packed);
        match self.method {
            0 if self.packed == self.size as u64 => self.copy(packed, out),
            8 => {
                let mut stream = flate2::read::DeflateDecoder::new(packed);
                let hash = self.copy(&mut stream, out)?;
                if stream.total_in() != self.packed {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                Ok(hash)
            }
            _ => Err(io::ErrorKind::InvalidData.into()),
        }
    }

    fn copy(&self, mut input: impl Read, out: &mut impl Write) -> io::Result<[u8; 32]> {
        let mut crc = flate2::Crc::new();
        let mut hash = Sha256::new();
        let mut buf = vec![0; 8192];
        let mut remaining = self.size;
        while remaining > 0 {
            let n = remaining.min(buf.len());
            let bytes = &mut buf[..n];
            input.read_exact(bytes)?;
            crc.update(bytes);
            hash.update(&*bytes);
            out.write_all(bytes)?;
            remaining -= n;
        }
        if input.read(&mut buf[..1])? != 0 || crc.sum() != self.crc {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(hash.finalize().into())
    }
}
