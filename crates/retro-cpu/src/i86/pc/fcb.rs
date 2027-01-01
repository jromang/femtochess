//! DOS random block reads (INT 21h, AH=27h). The caller sets the
//! record size after opening the file, independently for each overlay.

use super::{Halt, Memory, addr, word};

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum TransferArea {
    Real { segment: u16, offset: u16 },
    Flat(usize),
}

#[repr(u8)]
pub(super) enum Status {
    Complete = 0,
    End = 1,
    SegmentWrap = 2,
    Partial = 3,
}

pub(super) struct Read<'a> {
    data: &'a [u8],
    padded: usize,
    pub records: u16,
    pub status: Status,
}

impl Read<'_> {
    pub(super) fn copy(&self, memory: &mut Memory, at: usize) -> Result<(), Halt> {
        if self.padded != 0 {
            let out = memory.edit(at, self.padded)?;
            let (data, padding) = out.split_at_mut(self.data.len());
            data.copy_from_slice(self.data);
            padding.fill(0);
            memory.written(at, self.padded);
        }
        Ok(())
    }
}

impl TransferArea {
    pub(super) fn real(segment: u16, offset: u16) -> Self {
        Self::Real { segment, offset }
    }

    pub(super) fn address(self) -> usize {
        match self {
            Self::Real { segment, offset } => addr(segment, offset) as usize,
            Self::Flat(address) => address,
        }
    }

    pub(super) fn read<'a>(
        self,
        block: &mut [u8; 37],
        file: &'a [u8],
        requested: u16,
    ) -> Result<Read<'a>, Halt> {
        let size = usize::from(word(block, 14)?);
        if size == 0 {
            return Err(Halt::Refused);
        }
        let bytes = usize::from(requested)
            .checked_mul(size)
            .ok_or(Halt::Refused)?;
        // Keep the original segment and offset. A normalised far pointer
        // would hide a transfer crossing the end of the caller's segment.
        let Self::Real { offset, .. } = self else {
            return Err(Halt::Refused);
        };
        if bytes > 0x10000 - usize::from(offset) {
            return Ok(Read {
                data: &[],
                padded: 0,
                records: 0,
                status: Status::SegmentWrap,
            });
        }
        // DOS uses a fourth byte only for records shorter than 64 bytes.
        let width = if size < 64 { 4 } else { 3 };
        let field = &mut block[33..33 + width];
        let mut raw = [0; 4];
        raw[..width].copy_from_slice(field);
        let first = u32::from_le_bytes(raw);
        let offset = (first as usize).checked_mul(size).unwrap_or(file.len());
        let remaining = &file[offset.min(file.len())..];
        let data = &remaining[..remaining.len().min(bytes)];
        let records = u16::try_from(data.len().div_ceil(size)).map_err(|_| Halt::Refused)?;
        let padded = usize::from(records)
            .checked_mul(size)
            .ok_or(Halt::Refused)?;
        let next = first.checked_add(u32::from(records)).ok_or(Halt::Refused)?;
        field.copy_from_slice(&next.to_le_bytes()[..width]);
        // A subsequent sequential read starts at the same record.
        block[12..14].copy_from_slice(&((next >> 7) as u16).to_le_bytes());
        block[32] = (next & 127) as u8;
        let status = if padded != data.len() {
            Status::Partial
        } else if records < requested {
            Status::End
        } else {
            Status::Complete
        };
        Ok(Read {
            data,
            padded,
            records,
            status,
        })
    }
}
