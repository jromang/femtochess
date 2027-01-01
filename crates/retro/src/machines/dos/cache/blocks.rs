//! Keep the compression workspace small while the contiguous DOS heap
//! is still reserved. The catalogue determines the exact expansion of
//! each block, including the last one. No size on the card can override it.
use std::io::{self, Read, Seek, SeekFrom, Write};

use bincode::config::standard;
use lz4_flex::block::{compress_into, decompress_into, get_maximum_output_size};

const BLOCK: usize = 64 * 1024;
const INVALID: io::ErrorKind = io::ErrorKind::InvalidData;

pub(super) fn buffer(size: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size).map_err(io::Error::other)?;
    bytes.resize(size, 0);
    Ok(bytes)
}

pub(super) fn write(mut output: impl Write, bytes: &[u8]) -> io::Result<usize> {
    let mut block = buffer(get_maximum_output_size(BLOCK))?;
    let mut total = 0usize;
    for chunk in bytes.chunks(BLOCK) {
        let n = compress_into(chunk, &mut block).map_err(io::Error::other)?;
        let written = bincode::encode_into_std_write(&block[..n], &mut output, standard())
            .map_err(io::Error::other)?;
        total = total.checked_add(written).ok_or(INVALID)?;
    }
    if total >= bytes.len() {
        return Err(INVALID.into());
    }
    output.flush()?;
    Ok(total)
}

pub(super) fn read(mut input: impl Read + Seek, size: usize) -> io::Result<Vec<u8>> {
    let len = usize::try_from(input.seek(SeekFrom::End(0))?).map_err(|_| INVALID)?;
    if len == 0 || len >= size {
        return Err(INVALID.into());
    }
    input.rewind()?;
    let mut packed = buffer(len)?;
    input.read_exact(&mut packed)?;
    let mut rest = packed.as_slice();
    let mut bytes = buffer(size)?;
    for chunk in bytes.chunks_mut(BLOCK) {
        let (block, used): (&[u8], _) = bincode::borrow_decode_from_slice(rest, standard())
            .map_err(|error| io::Error::new(INVALID, error))?;
        if block.len() > get_maximum_output_size(chunk.len())
            || decompress_into(block, chunk).map_err(|error| io::Error::new(INVALID, error))?
                != chunk.len()
        {
            return Err(INVALID.into());
        }
        rest = rest.get(used..).ok_or(INVALID)?;
    }
    if !rest.is_empty() {
        return Err(INVALID.into());
    }
    Ok(bytes)
}
