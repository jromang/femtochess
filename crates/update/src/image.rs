//! The board's application image, as ESP-IDF's build makes it (`esp_image_format.h`): a header, up
//! to 16 segments, a checksum that ends on 16 bytes, then the SHA-256 of all that. The board looks
//! at it before it writes one over the firmware, and to know the length of the one that runs; the
//! release tool, before it is published.

use std::ops::Range;

use femtochess_sdpack::hash::Sha256;

const MAGIC: u8 = 0xE9;
const CHIP_ESP32P4: u16 = 0x0012;
const HEADER: usize = 24;
const SEGMENT_HEADER: usize = 8;
const MOST_SEGMENTS: u8 = 16;
/// The first word of the application's description, which starts the first segment.
const DESCRIPTION: [u8; 4] = 0xABCD_5432u32.to_le_bytes();
const DIGEST: usize = 32;
/// What the checksum starts from.
const CHECKSUM_SEED: u8 = 0xEF;
/// A full revision that says "any" (`max_chip_rev_full`, `max_efuse_blk_rev_full`).
pub const ANY_REVISION: u16 = 0xFFFF;

/// What a firmware built for tests holds, and no other: the emulator's, which trusts the test key,
/// and the one that crashes on purpose. The release tool looks for it before it signs.
pub const TEST_BUILD_MARK: &[u8] = b"FemtoChess built for tests, never to be released";

/// What went wrong in reading the flash or the file.
type Unread = Box<dyn std::error::Error + Send + Sync>;

/// Why bytes are not an application image for the board.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("not an application image (magic 0x{0:02X})")]
    Magic(u8),
    #[error("an image for chip 0x{0:04X}, not the ESP32-P4")]
    Chip(u16),
    #[error("{0} segments")]
    Segments(u8),
    #[error("a segment too long")]
    SegmentLength,
    #[error("the image ends early")]
    CutShort,
    /// It goes on after what its segments say, with more than padding.
    #[error("the image's segments say {said} bytes, the file has {held}")]
    Longer { said: usize, held: usize },
    #[error("the image's own SHA-256 does not match its content")]
    Digest,
    #[error("the image's checksum is not its segments'")]
    Checksum,
    #[error("no application description in the first segment")]
    Description,
    #[error(transparent)]
    Unread(#[from] Unread),
}

/// What the header of an ESP-IDF image says, an application's or a bootloader's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// The chip it is for (`esp_chip_id_t`).
    pub chip: u16,
    /// The full revisions of the chip it runs on, major × 100 + minor; the highest may be
    /// [`ANY_REVISION`].
    pub min_revision: u16,
    pub max_revision: u16,
    pub segments: u8,
    /// Whether the build appended the image's SHA-256.
    pub has_digest: bool,
}

impl Header {
    /// The header of `image`, whatever its chip and what follows.
    pub fn read(image: &[u8]) -> Result<Header, Error> {
        Header::parse(image.first_chunk().ok_or(Error::CutShort)?)
    }

    fn parse(bytes: &[u8; HEADER]) -> Result<Header, Error> {
        if bytes[0] != MAGIC {
            return Err(Error::Magic(bytes[0]));
        }
        let segments = bytes[1];
        if !(1..=MOST_SEGMENTS).contains(&segments) {
            return Err(Error::Segments(segments));
        }
        let word = |low: usize| u16::from_le_bytes([bytes[low], bytes[low + 1]]);
        Ok(Header {
            chip: word(12),
            min_revision: word(15),
            max_revision: word(17),
            segments,
            has_digest: bytes[23] == 1,
        })
    }
}

/// An image's length from its header and its segments', which `read` gives: it fills a buffer from
/// an offset, or fails beyond what there is.
pub fn length(
    mut read: impl FnMut(usize, &mut [u8]) -> Result<(), Unread>,
) -> Result<usize, Error> {
    let mut header = [0u8; HEADER];
    read(0, &mut header)?;
    let header = Header::parse(&header)?;
    if header.chip != CHIP_ESP32P4 {
        return Err(Error::Chip(header.chip));
    }
    // Sixteen lengths of 32 bits: their sum needs more than the board's `usize`.
    let place = |at: u64| usize::try_from(at).map_err(|_| Error::SegmentLength);
    let mut at = HEADER as u64;
    for _ in 0..header.segments {
        let mut segment = [0u8; SEGMENT_HEADER];
        read(place(at)?, &mut segment)?;
        let [_, _, _, _, length @ ..] = segment;
        at += SEGMENT_HEADER as u64 + u64::from(u32::from_le_bytes(length));
    }
    // The checksum's byte is the last of 16.
    let end = (at + 1).next_multiple_of(16);
    let digest = if header.has_digest { DIGEST } else { 0 };
    place(end + digest as u64)
}

/// Checks an image held whole, as the bootloader will: as long as its segments say (or padded
/// after), its checksum and the SHA-256 it ends with its content's, its description where it
/// belongs. Its length.
pub fn check(image: &[u8]) -> Result<usize, Error> {
    let length = length(|at, into| {
        let part = image
            .get(at..)
            .and_then(|rest| rest.get(..into.len()))
            .ok_or(Error::CutShort)?;
        into.copy_from_slice(part);
        Ok(())
    })?;
    let (content, padding) = image.split_at_checked(length).ok_or(Error::CutShort)?;
    if padding.iter().any(|&b| b != 0xFF && b != 0) {
        return Err(Error::Longer {
            said: length,
            held: image.len(),
        });
    }
    let header = Header::read(image)?;
    check_checksum(content, header.segments)?;
    if header.has_digest {
        let (hashed, digest) = content
            .split_last_chunk::<DIGEST>()
            .ok_or(Error::CutShort)?;
        if Sha256::digest(hashed).as_ref() != Some(digest) {
            return Err(Error::Digest);
        }
    }
    description(content)?;
    Ok(length)
}

/// Checks the checksum that ends the `segments` of an image held whole.
fn check_checksum(image: &[u8], segments: u8) -> Result<(), Error> {
    let mut rest = image.get(HEADER..).ok_or(Error::CutShort)?;
    let mut sum = CHECKSUM_SEED;
    for _ in 0..segments {
        let (segment, after) = rest
            .split_first_chunk::<SEGMENT_HEADER>()
            .ok_or(Error::CutShort)?;
        let [_, _, _, _, length @ ..] = *segment;
        let (data, after) = usize::try_from(u32::from_le_bytes(length))
            .ok()
            .and_then(|length| after.split_at_checked(length))
            .ok_or(Error::CutShort)?;
        sum = data.iter().fold(sum, |sum, byte| sum ^ byte);
        rest = after;
    }
    // The checksum's byte is the last of 16.
    let end = (image.len() - rest.len() + 1).next_multiple_of(16);
    if image.get(end - 1) == Some(&sum) {
        Ok(())
    } else {
        Err(Error::Checksum)
    }
}

/// The application's description, at the start of the first segment, and what follows it.
fn description(image: &[u8]) -> Result<&[u8], Error> {
    image
        .get(HEADER + SEGMENT_HEADER..)
        .filter(|segment| segment.starts_with(&DESCRIPTION))
        .ok_or(Error::Description)
}

/// What an application's description says (`esp_app_desc.h`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description {
    pub version: String,
    pub project: String,
    /// Its build's date and time.
    pub built: String,
    /// ESP-IDF's version.
    pub idf: String,
    /// The full revisions of the eFuse blocks it accepts, the lowest and the highest.
    pub min_efuse_blocks: u16,
    pub max_efuse_blocks: u16,
}

impl Description {
    pub fn read(image: &[u8]) -> Result<Description, Error> {
        let bytes: &[u8; 180] = description(image)?.first_chunk().ok_or(Error::CutShort)?;
        // Zero-ended, or as long as its field.
        let text = |field: Range<usize>| {
            let field = &bytes[field];
            let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
            String::from_utf8_lossy(&field[..end]).into_owned()
        };
        let word = |low: usize| u16::from_le_bytes([bytes[low], bytes[low + 1]]);
        Ok(Description {
            version: text(16..48),
            project: text(48..80),
            built: format!("{} {}", text(96..112), text(80..96)),
            idf: text(112..144),
            min_efuse_blocks: word(176),
            max_efuse_blocks: word(178),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_test_support::esp_image::{self, app_image};

    /// An image of these segments' lengths, its checksum and its SHA-256 appended.
    fn image(segments: &[u32]) -> Vec<u8> {
        let mut image = vec![0u8; HEADER];
        image[0] = MAGIC;
        image[1] = segments.len() as u8;
        image[12..14].copy_from_slice(&CHIP_ESP32P4.to_le_bytes());
        image[23] = 1;
        for &length in segments {
            image.extend([0; 4]);
            image.extend(length.to_le_bytes());
            let start = image.len();
            image.resize(start + length as usize, 0x5A);
        }
        image[HEADER + SEGMENT_HEADER..][..4].copy_from_slice(&DESCRIPTION);
        image.resize((image.len() + 1).next_multiple_of(16), 0);
        // What fills the segments cancels out, two by two, but for the description.
        let odd = segments.iter().sum::<u32>() % 2 == 1;
        let filled = DESCRIPTION
            .iter()
            .fold(CHECKSUM_SEED, |sum, byte| sum ^ byte);
        let last = image.len() - 1;
        image[last] = if odd { filled ^ 0x5A } else { filled };
        let digest = Sha256::digest(&image).expect("a SHA-256");
        image.extend(digest);
        image
    }

    #[test]
    fn a_whole_image_and_a_padded_one() {
        let mut image = image(&[40, 7, 256]);
        let length = image.len();
        assert_eq!(check(&image).expect("an image"), length);
        image.extend([0xFF; 100]);
        assert_eq!(check(&image).expect("a padded image"), length);
        image.push(1);
        assert!(matches!(check(&image), Err(Error::Longer { said, .. }) if said == length));
    }

    #[test]
    fn a_header_that_claims_too_much() {
        let good = image(&[40, 40]);
        let with = |at: usize, field: &[u8]| {
            let mut image = good.clone();
            image[at..at + field.len()].copy_from_slice(field);
            check(&image)
        };
        assert!(matches!(with(0, &[0]), Err(Error::Magic(0))));
        assert!(matches!(with(12, &[9]), Err(Error::Chip(9))));
        assert!(matches!(with(1, &[0]), Err(Error::Segments(0))));
        assert!(matches!(with(1, &[255]), Err(Error::Segments(255))));
        // The first segment's length, then the last one's.
        for at in [HEADER + 4, HEADER + SEGMENT_HEADER + 40 + 4] {
            assert!(with(at, &[0xFF; 4]).is_err());
        }
        assert!(check(&good[..good.len() - 1]).is_err());
        assert!(check(&[]).is_err());
    }

    /// Lengths whose sum is beyond 32 bits: an error, not a small number.
    #[test]
    fn segments_longer_than_the_flash_together() {
        let read = |at: usize, into: &mut [u8]| {
            into.fill(0xFF);
            if at == 0 {
                into[..HEADER].copy_from_slice(&image(&[4; 16])[..HEADER]);
            }
            Ok(())
        };
        let said = length(read);
        if usize::BITS == 32 {
            assert!(matches!(said, Err(Error::SegmentLength)));
        } else {
            assert!(said.is_ok_and(|length| length as u64 > 15 << 32));
        }
    }

    #[test]
    fn a_cut_anywhere() {
        let image = app_image(300, 399, &[b"code", b"data"]);
        assert_eq!(check(&image).expect("an image"), image.len());
        for length in 0..image.len() {
            assert!(check(&image[..length]).is_err(), "{length} bytes");
        }
    }

    #[test]
    fn the_header_tells_the_chips_that_start_it() {
        let header = Header::read(&app_image(300, 399, &[b"code"])).expect("a header");
        assert_eq!((header.min_revision, header.max_revision), (300, 399));
        assert_eq!(header.chip, CHIP_ESP32P4);
        // A bootloader's, for another chip.
        let other = Header::read(&esp_image::header(5, 0, ANY_REVISION)).expect("a header");
        assert_eq!((other.chip, other.max_revision), (5, ANY_REVISION));
        assert!(matches!(Header::read(&[MAGIC; 23]), Err(Error::CutShort)));
    }

    /// The bootloader refuses it, whatever its SHA-256 says: the board would not start again.
    #[test]
    fn a_checksum_that_is_not_the_segments() {
        let good = app_image(300, 399, &[b"code", &[7; 1000]]);
        let content = good.len() - DIGEST;
        for at in [esp_image::DESCRIPTION + 200, content - 1] {
            let mut changed = good.clone();
            changed[at] ^= 1;
            let digest = Sha256::digest(&changed[..content]).expect("a SHA-256");
            changed[content..].copy_from_slice(&digest);
            assert!(matches!(check(&changed), Err(Error::Checksum)), "byte {at}");
        }
    }

    #[test]
    fn the_description_tells_the_build() {
        let image = app_image(300, 399, &[b"code"]);
        let found = Description::read(&image).expect("a description");
        assert_eq!(found.version, "0.2.0");
        assert_eq!(found.project, "femtochess");
        assert_eq!(found.built, "Dec 18 2026 15:00:00");
        assert_eq!(found.idf, "v6.1.1");
        assert_eq!((found.min_efuse_blocks, found.max_efuse_blocks), (0, 99));

        // A field without an end is taken whole, and no further.
        let mut full = image.clone();
        full[esp_image::DESCRIPTION..][16..48].fill(b'x');
        let found = Description::read(&full).expect("a description");
        assert_eq!(found.version, "x".repeat(32));

        let cut = Description::read(&image[..esp_image::DESCRIPTION + 20]);
        assert!(matches!(cut, Err(Error::CutShort)));
    }

    #[test]
    fn content_that_changed() {
        let good = image(&[40]);
        let mut changed = good.clone();
        changed[HEADER + SEGMENT_HEADER + 10] ^= 1;
        assert!(matches!(check(&changed), Err(Error::Checksum)));
        // The header is the SHA-256's alone.
        let mut changed = good.clone();
        changed[3] ^= 1;
        assert!(matches!(check(&changed), Err(Error::Digest)));
        let mut other = good;
        other[23] = 0;
        other.truncate(other.len() - DIGEST);
        assert!(check(&other).is_ok(), "no SHA-256 to compare");
        // Two changes that the checksum does not see.
        other[HEADER + SEGMENT_HEADER] ^= 1;
        other[HEADER + SEGMENT_HEADER + 10] ^= 1;
        assert!(matches!(check(&other), Err(Error::Description)));
    }
}
