//! The board's application image, as ESP-IDF's build makes it (`esp_image_format.h`): a header, up
//! to 16 segments, a checksum that ends on 16 bytes, then the SHA-256 of all that. The board looks
//! at it before it writes one over the firmware, and to know the length of the one that runs.

use femtochess_sdpack::hash::Sha256;

const MAGIC: u8 = 0xE9;
const CHIP_ESP32P4: u16 = 0x0012;
const HEADER: usize = 24;
const SEGMENT_HEADER: usize = 8;
const MOST_SEGMENTS: u8 = 16;
/// The first word of the application's description, which starts the first segment.
const DESCRIPTION: [u8; 4] = 0xABCD_5432u32.to_le_bytes();
const DIGEST: usize = 32;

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
    #[error("no application description in the first segment")]
    Description,
    #[error(transparent)]
    Unread(#[from] Unread),
}

/// Whether the build appended the image's SHA-256.
fn has_digest(header: &[u8; HEADER]) -> bool {
    header[23] == 1
}

/// An image's length from its header and its segments', which `read` gives: it fills a buffer from
/// an offset, or fails beyond what there is.
pub fn length(
    mut read: impl FnMut(usize, &mut [u8]) -> Result<(), Unread>,
) -> Result<usize, Error> {
    let mut header = [0u8; HEADER];
    read(0, &mut header)?;
    if header[0] != MAGIC {
        return Err(Error::Magic(header[0]));
    }
    let chip = u16::from_le_bytes([header[12], header[13]]);
    if chip != CHIP_ESP32P4 {
        return Err(Error::Chip(chip));
    }
    let segments = header[1];
    if !(1..=MOST_SEGMENTS).contains(&segments) {
        return Err(Error::Segments(segments));
    }
    // Sixteen lengths of 32 bits: their sum needs more than the board's `usize`.
    let place = |at: u64| usize::try_from(at).map_err(|_| Error::SegmentLength);
    let mut at = HEADER as u64;
    for _ in 0..segments {
        let mut segment = [0u8; SEGMENT_HEADER];
        read(place(at)?, &mut segment)?;
        let [_, _, _, _, length @ ..] = segment;
        at += SEGMENT_HEADER as u64 + u64::from(u32::from_le_bytes(length));
    }
    // The checksum's byte is the last of 16.
    let end = (at + 1).next_multiple_of(16);
    let digest = if has_digest(&header) { DIGEST } else { 0 };
    place(end + digest as u64)
}

/// Checks an image held whole: as long as its segments say (or padded after), the SHA-256 it ends
/// with its content's, its description where it belongs. Its length.
pub fn check(image: &[u8]) -> Result<usize, Error> {
    let length = length(|at, into| {
        let part = image
            .get(at..)
            .and_then(|rest| rest.get(..into.len()))
            .ok_or(Error::CutShort)?;
        into.copy_from_slice(part);
        Ok(())
    })?;
    let (Some((header, _)), Some((content, padding))) =
        (image.split_first_chunk(), image.split_at_checked(length))
    else {
        return Err(Error::CutShort);
    };
    if padding.iter().any(|&b| b != 0xFF && b != 0) {
        return Err(Error::Longer {
            said: length,
            held: image.len(),
        });
    }
    if has_digest(header) {
        let (hashed, digest) = content
            .split_last_chunk::<DIGEST>()
            .ok_or(Error::CutShort)?;
        if Sha256::digest(hashed).as_ref() != Some(digest) {
            return Err(Error::Digest);
        }
    }
    let first = content.get(HEADER + SEGMENT_HEADER..);
    if first.is_none_or(|segment| !segment.starts_with(&DESCRIPTION)) {
        return Err(Error::Description);
    }
    Ok(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An image of these segments' lengths, its SHA-256 appended.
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
    fn content_that_changed() {
        let mut changed = image(&[40]);
        changed[HEADER + SEGMENT_HEADER + 10] ^= 1;
        assert!(matches!(check(&changed), Err(Error::Digest)));
        let mut other = image(&[40]);
        other[23] = 0;
        other.truncate(other.len() - DIGEST);
        assert!(check(&other).is_ok(), "no SHA-256 to compare");
        other[HEADER + SEGMENT_HEADER] ^= 1;
        assert!(matches!(check(&other), Err(Error::Description)));
    }
}
