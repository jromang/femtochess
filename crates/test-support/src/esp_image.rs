//! ESP-IDF's application images, made as `espflash save-image` writes them, from the format's
//! documentation (`esp_image_format.h`, `esp_app_desc.h`) and not from the code that reads them.

use sha2::{Digest, Sha256};

/// Where the first segment's data, the application's description, start: after the image's header
/// and the segment's.
pub const DESCRIPTION: usize = 24 + 8;

/// The ESP32-P4's chip id.
const ESP32_P4: u16 = 0x0012;

/// The header of an image of one segment for `chip`, of revisions `min` to `max` (major × 100 +
/// minor), with a SHA-256 after it: a bootloader's is enough to know which chips it starts.
pub fn header(chip: u16, min: u16, max: u16) -> Vec<u8> {
    let mut header = vec![0; 24];
    header[0] = 0xe9;
    header[1] = 1;
    header[12..14].copy_from_slice(&chip.to_le_bytes());
    header[15..17].copy_from_slice(&min.to_le_bytes());
    header[17..19].copy_from_slice(&max.to_le_bytes());
    header[23] = 1;
    header
}

/// The description of femtochess 0.2.0, for eFuse blocks v0.0 to v0.99.
fn description() -> Vec<u8> {
    let mut bytes = vec![0; 256];
    bytes[..4].copy_from_slice(&0xabcd_5432u32.to_le_bytes());
    for (at, text) in [
        (16, "0.2.0"),
        (48, "femtochess"),
        (80, "15:00:00"),
        (96, "Dec 18 2026"),
        (112, "v6.1.1"),
    ] {
        bytes[at..at + text.len()].copy_from_slice(text.as_bytes());
    }
    bytes[178..180].copy_from_slice(&99u16.to_le_bytes());
    bytes
}

/// A whole application image for the ESP32-P4, of revisions `min` to `max`: its header, the
/// `segments`, the first after the application's description, the checksum, the SHA-256.
///
/// # Panics
///
/// Without a segment.
pub fn app_image(min: u16, max: u16, segments: &[&[u8]]) -> Vec<u8> {
    assert!(!segments.is_empty(), "an image has a segment");
    let mut image = header(ESP32_P4, min, max);
    image[1] = segments.len() as u8;
    let mut checksum = 0xef;
    let mut data = description();
    for segment in segments {
        data.extend_from_slice(segment);
        checksum = data.iter().fold(checksum, |sum, b| sum ^ b);
        image.extend_from_slice(&0x4ff0_0000u32.to_le_bytes());
        image.extend_from_slice(&(data.len() as u32).to_le_bytes());
        image.append(&mut data);
    }
    image.resize((image.len() + 1).next_multiple_of(16) - 1, 0);
    image.push(checksum);
    let digest = Sha256::digest(&image);
    image.extend_from_slice(&digest);
    image
}
