//! The subset of the Zstandard seekable format written by the board's pack.py.
//! Only individual frames have checksums. The seek table must account for
//! the entire linker slice before any frame can be read.

use std::io::Read;

use ruzstd::decoding::errors::{DictionaryDecodeError, FrameDecoderError};
use ruzstd::decoding::{Dictionary, FrameDecoder, StreamingDecoder};

const SMALL: usize = 128 * 1024;
const BOOT: usize = 512 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid asset seek table")]
    Index,
    #[error("invalid asset size")]
    Size,
    #[error("invalid asset frame: {0}")]
    Frame(#[from] FrameDecoderError),
    #[error("invalid dictionary: {0}")]
    Dictionary(#[from] DictionaryDecodeError),
    #[error("reading asset: {0}")]
    Read(#[from] std::io::Error),
    #[error("asset checksum failed")]
    Checksum,
    #[error("invalid raster layout")]
    Raster,
    #[error("invalid language index")]
    Language,
    #[error("invalid language text: {0}")]
    Text(#[from] std::string::FromUtf8Error),
}

fn word(input: &[u8]) -> Result<u32, Error> {
    let bytes = input.first_chunk().ok_or(Error::Size)?;
    Ok(u32::from_le_bytes(*bytes))
}

#[derive(Clone, Copy, Debug)]
struct Frame<'a> {
    input: &'a [u8],
    size: usize,
}

impl Frame<'_> {
    fn decode(self, decoder: &mut FrameDecoder, out: &mut [u8]) -> Result<(), Error> {
        if out.len() != self.size {
            return Err(Error::Size);
        }
        let mut reader = StreamingDecoder::new_with_decoder(self.input, decoder)?;
        reader.read_exact(out)?;
        if reader.read(&mut [0])? != 0 || !reader.get_ref().is_empty() {
            return Err(Error::Size);
        }
        let crc = reader.decoder.get_checksum_from_data();
        if crc.is_none() || crc != reader.decoder.get_calculated_checksum() {
            return Err(Error::Checksum);
        }
        Ok(())
    }

    fn small(self, decoder: &mut FrameDecoder) -> Result<Vec<u8>, Error> {
        if self.size > SMALL {
            return Err(Error::Size);
        }
        decoder.set_max_window_size(SMALL as u64);
        let mut bytes = vec![0; self.size];
        self.decode(decoder, &mut bytes)?;
        Ok(bytes)
    }
}

fn frames(mut bytes: &[u8], languages: usize) -> Result<Vec<Frame<'_>>, Error> {
    // Limit the index independently of the untrusted footer. Two frames
    // precede the languages: the raster description and the boot data.
    if !(1..=32).contains(&languages) {
        return Err(Error::Index);
    }
    let count = languages + 2;
    let payload = count * 8 + 9;
    let start = bytes.len().checked_sub(payload + 8).ok_or(Error::Index)?;
    let table = &bytes[start..];
    bytes = &bytes[..start];
    let footer = &table[table.len() - 9..];
    if word(table)? != 0x184d_2a5e
        || word(&table[4..])? as usize != payload
        || word(footer)? as usize != count
        || footer[4] != 0
        || word(&footer[5..])? != 0x8f92_eab1
    {
        return Err(Error::Index);
    }
    let mut frames = Vec::with_capacity(count);
    let (entries, _) = table[8..8 + count * 8].as_chunks::<8>();
    for entry in entries {
        let compressed = word(entry)? as usize;
        let size = word(&entry[4..])? as usize;
        let (input, rest) = bytes.split_at_checked(compressed).ok_or(Error::Index)?;
        if size == 0 || input.is_empty() {
            return Err(Error::Size);
        }
        frames.push(Frame { input, size });
        bytes = rest;
    }
    if !bytes.is_empty() {
        return Err(Error::Index);
    }
    Ok(frames)
}

fn unfilter(data: &mut [u8], rows: &[u8]) -> Result<(), Error> {
    let mut rest = data;
    let (pairs, odd) = rows.as_chunks::<2>();
    for &[width, height] in pairs {
        if width == 0 || height == 0 {
            return Err(Error::Raster);
        }
        let width = usize::from(width);
        let area = width * usize::from(height);
        // Slint stores one extra byte after each raster.
        let (glyph, next) = rest.split_at_mut_checked(area + 1).ok_or(Error::Raster)?;
        for i in width..area {
            glyph[i] = glyph[i].wrapping_add(glyph[i - width]);
        }
        rest = next;
    }
    if !rest.is_empty() || !odd.is_empty() {
        return Err(Error::Raster);
    }
    Ok(())
}

/// The directory survives only while the asset task needs the language frames.
#[derive(Debug)]
pub struct Languages<'a> {
    codes: Vec<u8>,
    frames: Vec<Frame<'a>>,
    dictionary: Vec<u8>,
}

/// Restores the data with the exact bounds supplied by the linker. The
/// boot decoder and its large window die before the dictionary is loaded.
pub fn restore<'a>(
    packed: &'a [u8],
    data: &mut [u8],
    glyph_bytes: usize,
    languages: usize,
) -> Result<Languages<'a>, Error> {
    let frames = frames(packed, languages)?;
    let header = frames[0].small(&mut FrameDecoder::new())?;
    let (prefix, rest) = header.split_at_checked(8).ok_or(Error::Size)?;
    let (rows, codes) = rest
        .split_at_checked(word(&prefix[4..])? as usize)
        .ok_or(Error::Size)?;
    if codes.len() != languages * 2 || !codes.starts_with(b"en") {
        return Err(Error::Language);
    }
    let mut decoder = FrameDecoder::new();
    decoder.set_max_window_size(BOOT as u64);
    frames[1].decode(&mut decoder, data)?;
    drop(decoder);
    unfilter(data.get_mut(..glyph_bytes).ok_or(Error::Raster)?, rows)?;
    if crc32fast::hash(data) != word(prefix)? {
        return Err(Error::Checksum);
    }
    let dictionary = frames[2].small(&mut FrameDecoder::new())?;
    Ok(Languages {
        codes: codes.to_vec(),
        frames,
        dictionary,
    })
}

impl Languages<'_> {
    /// Reuse the restored dictionary. Each other language needs just its
    /// own frame. Nothing retains decoder scratch space.
    pub fn read(&self, code: &str) -> Result<String, Error> {
        let (codes, _) = self.codes.as_chunks::<2>();
        let i = codes
            .iter()
            .position(|c| c == code.as_bytes())
            .ok_or(Error::Language)?;
        let dictionary = Dictionary::decode_dict(&self.dictionary)?;
        let bytes = if i == 0 {
            dictionary.dict_content
        } else {
            let mut decoder = FrameDecoder::new();
            decoder.add_dict(dictionary)?;
            self.frames[i + 2].small(&mut decoder)?
        };
        Ok(String::from_utf8(bytes)?)
    }
}
