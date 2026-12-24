//! A ZIP archive of files stored as they are (FLAC does not compress further), written as it
//! goes: one file in memory at a time.

use std::io::{Result, Write};

/// What a file costs in the archive besides its bytes and twice its name.
pub const OVERHEAD: usize = 76;

#[derive(Debug)]
pub struct Zip<W: Write> {
    out: W,
    written: u32,
    directory: Vec<u8>,
    files: u16,
}

impl<W: Write> Zip<W> {
    pub fn new(out: W) -> Zip<W> {
        Zip {
            out,
            written: 0,
            directory: Vec::new(),
            files: 0,
        }
    }

    /// Adds a file; its name in ASCII.
    pub fn add(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        // From the version needed to the lengths, the same in both headers: stored, no date.
        let mut common = Vec::with_capacity(26);
        for field in [20u16, 0, 0, 0, 0x21] {
            common.extend(field.to_le_bytes());
        }
        common.extend(crc32fast::hash(bytes).to_le_bytes());
        common.extend((bytes.len() as u32).to_le_bytes());
        common.extend((bytes.len() as u32).to_le_bytes());
        common.extend((name.len() as u16).to_le_bytes());
        common.extend([0; 2]);
        self.directory.extend(b"PK\x01\x02\x14\0");
        self.directory.extend(&common);
        // No comment, first disk, no attributes.
        self.directory.extend([0; 10]);
        self.directory.extend(self.written.to_le_bytes());
        self.directory.extend(name.as_bytes());
        self.out.write_all(b"PK\x03\x04")?;
        self.out.write_all(&common)?;
        self.out.write_all(name.as_bytes())?;
        self.out.write_all(bytes)?;
        self.written += (4 + common.len() + name.len() + bytes.len()) as u32;
        self.files += 1;
        Ok(())
    }

    /// Ends the archive: its size.
    pub fn finish(mut self) -> Result<u32> {
        self.out.write_all(&self.directory)?;
        let mut end = b"PK\x05\x06\0\0\0\0".to_vec();
        end.extend(self.files.to_le_bytes());
        end.extend(self.files.to_le_bytes());
        end.extend((self.directory.len() as u32).to_le_bytes());
        end.extend(self.written.to_le_bytes());
        end.extend([0; 2]);
        self.out.write_all(&end)?;
        self.out.flush()?;
        Ok(self.written + (self.directory.len() + end.len()) as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_of_two_files() {
        let mut out = Vec::new();
        let mut zip = Zip::new(&mut out);
        zip.add("a/one.txt", b"123456789").expect("added");
        zip.add("a/two", b"").expect("added");
        let size = zip.finish().expect("written") as usize;
        assert_eq!(size, out.len());
        let names = 2 * ("a/one.txt".len() + "a/two".len());
        assert_eq!(size, 9 + names + 2 * OVERHEAD + 22);
        // The checksum of "123456789", in both headers.
        let crc = 0xcbf4_3926u32.to_le_bytes();
        assert_eq!(out[14..18], crc);
        let end = size - 22;
        let directory = u32::from_le_bytes(out[end + 16..end + 20].try_into().expect("four"));
        let entry = &out[directory as usize..];
        assert_eq!(entry[..4], *b"PK\x01\x02");
        assert_eq!(entry[16..20], crc);
        assert_eq!(entry[46..55], *b"a/one.txt");
        let second = &entry[55..];
        let offset = u32::from_le_bytes(second[42..46].try_into().expect("four")) as usize;
        assert_eq!(out[offset..offset + 4], *b"PK\x03\x04");
    }
}
