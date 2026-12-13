//! ROMs from the user's MAME sets: a zip per machine (`rebel5.zip`…), the program found by its
//! CRC-32, whatever its name in the set.

use std::io::Read;

/// The file in a zip archive whose CRC-32 is `crc`, unpacked and checked.
pub fn from_zip(zip: &[u8], crc: u32) -> Option<Vec<u8>> {
    let u16_at = |at: usize| {
        zip.get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let u32_at = |at: usize| {
        zip.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    // The end of the central directory: its signature, searched from the end (past a comment).
    let end = (0..zip.len().saturating_sub(21))
        .rev()
        .find(|&at| u32_at(at) == Some(0x0605_4b50))?;
    let entries = usize::from(u16_at(end + 10)?);
    let mut at = u32_at(end + 16)? as usize;
    for _ in 0..entries {
        if u32_at(at)? != 0x0201_4b50 {
            return None;
        }
        let method = u16_at(at + 10)?;
        let entry_crc = u32_at(at + 16)?;
        let packed = u32_at(at + 20)? as usize;
        let size = u32_at(at + 24)? as usize;
        let name_len = usize::from(u16_at(at + 28)?);
        let extra_len = usize::from(u16_at(at + 30)?);
        let comment_len = usize::from(u16_at(at + 32)?);
        let local = u32_at(at + 42)? as usize;
        at += 46 + name_len + extra_len + comment_len;
        if entry_crc != crc {
            continue;
        }
        if u32_at(local)? != 0x0403_4b50 {
            return None;
        }
        let data = local + 30 + usize::from(u16_at(local + 26)?) + usize::from(u16_at(local + 28)?);
        let bytes = zip.get(data..data + packed)?;
        let unpacked = match method {
            0 => bytes.to_vec(),
            8 => {
                let mut out = Vec::with_capacity(size);
                flate2::read::DeflateDecoder::new(bytes)
                    .read_to_end(&mut out)
                    .ok()?;
                out
            }
            _ => return None,
        };
        return (unpacked.len() == size && crc32(&unpacked) == crc).then_some(unpacked);
    }
    None
}

/// The CRC-32 of zip files.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    crc.sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A zip of one deflated file, as MAME's sets are.
    fn zip_of(name: &str, data: &[u8]) -> Vec<u8> {
        let mut packed = Vec::new();
        {
            let mut encoder =
                flate2::write::DeflateEncoder::new(&mut packed, flate2::Compression::default());
            encoder.write_all(data).expect("deflate");
        }
        let crc = crc32(data);
        let mut zip = Vec::new();
        let header = |sig: u32, central: bool| {
            let mut h = Vec::new();
            h.extend(sig.to_le_bytes());
            if central {
                h.extend(20u16.to_le_bytes());
            }
            h.extend(20u16.to_le_bytes());
            h.extend(0u16.to_le_bytes());
            h.extend(8u16.to_le_bytes());
            h.extend([0; 4]);
            h.extend(crc.to_le_bytes());
            h.extend((packed.len() as u32).to_le_bytes());
            h.extend((data.len() as u32).to_le_bytes());
            h.extend((name.len() as u16).to_le_bytes());
            h.extend(0u16.to_le_bytes());
            if central {
                h.extend([0; 10]);
                h.extend(0u32.to_le_bytes());
            }
            h.extend(name.as_bytes());
            h
        };
        let local = header(0x0403_4b50, false);
        let central = header(0x0201_4b50, true);
        zip.extend(&local);
        zip.extend(&packed);
        let directory = zip.len();
        zip.extend(&central);
        zip.extend(0x0605_4b50u32.to_le_bytes());
        zip.extend([0; 4]);
        zip.extend(1u16.to_le_bytes());
        zip.extend(1u16.to_le_bytes());
        zip.extend((central.len() as u32).to_le_bytes());
        zip.extend((directory as u32).to_le_bytes());
        zip.extend(0u16.to_le_bytes());
        zip
    }

    #[test]
    fn finds_the_file_by_its_crc() {
        let data: Vec<u8> = (0..4096u32).map(|i| (i * 7 % 251) as u8).collect();
        let zip = zip_of("rebel5.bin", &data);
        assert_eq!(from_zip(&zip, crc32(&data)), Some(data));
        assert_eq!(from_zip(&zip, 0x1234_5678), None);
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }
}
