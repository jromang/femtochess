//! ESP-IDF's application image (`esp_image_format.h`, `esp_app_desc.h`), as `espflash save-image`
//! writes it and a board's bootloader starts it: a header, segments, a checksum that ends a block
//! of 16 bytes, and the SHA-256 the build appends. The first segment starts with the application's
//! description.
//!
//! An image is untrusted: a card's file, or a flash half written. Its offsets are counted in `u32`,
//! as on the chip, whatever machine reads it.

use std::ops::Range;

use femtochess_sdpack::hash::Sha256;
use thiserror::Error;

const MAGIC: u8 = 0xe9;
const HEADER: usize = 24;
const SEGMENT_HEADER: u32 = 8;
const MAX_SEGMENTS: u8 = 16;
const CHECKSUM_SEED: u8 = 0xef;
const SHA256: u32 = 32;

/// The ESP32-P4's chip id (`esp_chip_id_t`).
pub const ESP32_P4: u16 = 0x0012;
/// A full revision that says "any" (`max_chip_rev_full`, `max_efuse_blk_rev_full`).
pub const ANY_REVISION: u16 = 0xffff;

const DESCRIPTION_MAGIC: u32 = 0xabcd_5432;
/// Where the description is: at the start of the first segment.
const DESCRIPTION: usize = HEADER + SEGMENT_HEADER as usize;
/// Its fields: its version, the project's name, the build's time and date, ESP-IDF's version, the
/// eFuse block revisions it accepts.
const VERSION: Range<usize> = 16..48;
const PROJECT: Range<usize> = 48..80;
const TIME: Range<usize> = 80..96;
const DATE: Range<usize> = 96..112;
const IDF: Range<usize> = 112..144;
const EFUSE_BLOCKS: usize = 176;

/// Why bytes are not a whole application image.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum ImageError {
    #[error("not an ESP-IDF image (magic 0x{0:02X})")]
    Magic(u8),
    #[error("an image for chip 0x{found:04X}, not for 0x{expected:04X}")]
    Chip { found: u16, expected: u16 },
    #[error("{0} segments")]
    Segments(u8),
    #[error("a segment past 4 GB")]
    TooLong,
    #[error("the image ends early")]
    EndsEarly,
    #[error("its segments say {says} bytes, the file has {has}")]
    Short { says: u32, has: usize },
    #[error("bytes after its end ({0} bytes)")]
    Trailing(u32),
    #[error("its checksum is not its segments'")]
    Checksum,
    #[error("its appended SHA-256 is not its content's")]
    Hash,
    #[error("its SHA-256 could not be made")]
    HashFailed,
    #[error("no application description in its first segment")]
    NoDescription,
}

/// Why an image was not measured.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum MeasureError<E> {
    #[error("{0}")]
    Image(ImageError),
    /// Its bytes could not be read.
    #[error("{0}")]
    Read(E),
}

impl<E> From<ImageError> for MeasureError<E> {
    fn from(error: ImageError) -> MeasureError<E> {
        MeasureError::Image(error)
    }
}

/// What an image's header says: the chip it is for, the chip revisions it runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub chip: u16,
    /// Full revisions, major × 100 + minor; the highest may be [`ANY_REVISION`].
    pub min_revision: u16,
    pub max_revision: u16,
    pub segments: u8,
    pub hash_appended: bool,
}

impl Header {
    /// The header at the start of an ESP-IDF image, an application's or a bootloader's.
    pub fn read(image: &[u8]) -> Result<Header, ImageError> {
        let bytes = image.first_chunk().ok_or(ImageError::EndsEarly)?;
        Header::parse(bytes)
    }

    fn parse(bytes: &[u8; HEADER]) -> Result<Header, ImageError> {
        if bytes[0] != MAGIC {
            return Err(ImageError::Magic(bytes[0]));
        }
        let segments = bytes[1];
        if segments == 0 || segments > MAX_SEGMENTS {
            return Err(ImageError::Segments(segments));
        }
        Ok(Header {
            chip: u16::from_le_bytes([bytes[12], bytes[13]]),
            min_revision: u16::from_le_bytes([bytes[15], bytes[16]]),
            max_revision: u16::from_le_bytes([bytes[17], bytes[18]]),
            segments,
            hash_appended: bytes[23] == 1,
        })
    }

    /// Checks that the image is for `chip`.
    pub fn is_for(&self, chip: u16) -> Result<(), ImageError> {
        if self.chip == chip {
            Ok(())
        } else {
            Err(ImageError::Chip {
                found: self.chip,
                expected: chip,
            })
        }
    }
}

/// How far an application image goes, from its header and its segments' headers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extent {
    pub header: Header,
    /// Each segment's data.
    segments: Vec<Range<u32>>,
    /// The end of the block that the checksum ends.
    end: u32,
    size: u32,
}

impl Extent {
    /// Measures an image from `read`, which fills a buffer with its bytes from an offset on: those
    /// of a flash, of which only the headers are read.
    pub fn measure<E>(
        mut read: impl FnMut(u32, &mut [u8]) -> Result<(), E>,
    ) -> Result<Extent, MeasureError<E>> {
        let mut bytes = [0; HEADER];
        read(0, &mut bytes).map_err(MeasureError::Read)?;
        let header = Header::parse(&bytes)?;
        let mut segments = Vec::with_capacity(usize::from(header.segments));
        let mut at = HEADER as u32;
        for _ in 0..header.segments {
            let mut segment = [0; SEGMENT_HEADER as usize];
            read(at, &mut segment).map_err(MeasureError::Read)?;
            let [_, _, _, _, len @ ..] = segment;
            let start = at.checked_add(SEGMENT_HEADER);
            let data = start.and_then(|start| {
                let end = start.checked_add(u32::from_le_bytes(len))?;
                Some(start..end)
            });
            let data = data.ok_or(ImageError::TooLong)?;
            at = data.end;
            segments.push(data);
        }
        // The checksum's byte, at least, after the segments.
        let end = at
            .checked_add(1)
            .and_then(|n| n.checked_next_multiple_of(16));
        let end = end.ok_or(ImageError::TooLong)?;
        let hash = if header.hash_appended { SHA256 } else { 0 };
        let size = end.checked_add(hash).ok_or(ImageError::TooLong)?;
        Ok(Extent {
            header,
            segments,
            end,
            size,
        })
    }

    /// Measures an image held whole, padded or not after its end: every segment is in it, and
    /// nothing but padding follows it.
    pub fn of(image: &[u8]) -> Result<Extent, ImageError> {
        let extent = Extent::measure(|at, buf: &mut [u8]| {
            let part = image
                .get(at as usize..)
                .and_then(|rest| rest.get(..buf.len()));
            buf.copy_from_slice(part.ok_or(ImageError::EndsEarly)?);
            Ok(())
        })
        .map_err(|e| match e {
            MeasureError::Image(e) | MeasureError::Read(e) => e,
        })?;
        let says = extent.size;
        let after = image.get(says as usize..).ok_or(ImageError::Short {
            says,
            has: image.len(),
        })?;
        if after.iter().any(|&b| b != 0xff && b != 0) {
            return Err(ImageError::Trailing(says));
        }
        Ok(extent)
    }

    /// The image's size: up to its checksum, and to the SHA-256 appended if there is one.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Checks the checksum of `image`, the one measured: its segments' bytes, one with the other.
    pub fn check_checksum(&self, image: &[u8]) -> Result<(), ImageError> {
        let mut sum = CHECKSUM_SEED;
        for segment in &self.segments {
            let data = image.get(segment.start as usize..segment.end as usize);
            sum = data
                .ok_or(ImageError::EndsEarly)?
                .iter()
                .fold(sum, |sum, b| sum ^ b);
        }
        if image.get(self.end as usize - 1) == Some(&sum) {
            Ok(())
        } else {
            Err(ImageError::Checksum)
        }
    }

    /// Checks the SHA-256 appended to `image`, the one measured, if there is one.
    pub fn check_hash(&self, image: &[u8]) -> Result<(), ImageError> {
        if !self.header.hash_appended {
            return Ok(());
        }
        let (content, hash) = image
            .get(..self.size as usize)
            .and_then(|whole| whole.split_at_checked(self.end as usize))
            .ok_or(ImageError::EndsEarly)?;
        let digest = Sha256::digest(content).ok_or(ImageError::HashFailed)?;
        if digest == hash {
            Ok(())
        } else {
            Err(ImageError::Hash)
        }
    }
}

/// Checks that `image` has an application's description where it belongs.
pub fn check_description(image: &[u8]) -> Result<(), ImageError> {
    let found = image.get(DESCRIPTION..).and_then(<[u8]>::first_chunk);
    if found == Some(&DESCRIPTION_MAGIC.to_le_bytes()) {
        Ok(())
    } else {
        Err(ImageError::NoDescription)
    }
}

/// An application's description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description {
    pub version: String,
    pub project: String,
    /// Its build's date and time.
    pub built: String,
    /// ESP-IDF's version.
    pub idf: String,
    /// The eFuse block revisions it accepts, the lowest and the highest.
    pub min_efuse_blocks: u16,
    pub max_efuse_blocks: u16,
}

impl Description {
    pub fn read(image: &[u8]) -> Result<Description, ImageError> {
        check_description(image)?;
        let bytes: &[u8; EFUSE_BLOCKS + 4] = image
            .get(DESCRIPTION..)
            .and_then(<[u8]>::first_chunk)
            .ok_or(ImageError::EndsEarly)?;
        let text = |field: Range<usize>| {
            let field = &bytes[field];
            let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
            String::from_utf8_lossy(&field[..end]).into_owned()
        };
        let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        Ok(Description {
            version: text(VERSION),
            project: text(PROJECT),
            built: format!("{} {}", text(DATE), text(TIME)),
            idf: text(IDF),
            min_efuse_blocks: word(EFUSE_BLOCKS),
            max_efuse_blocks: word(EFUSE_BLOCKS + 2),
        })
    }
}

#[cfg(test)]
mod tests;
