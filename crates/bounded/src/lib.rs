//! Reads data that nobody vouches for: a file of the card, an answer from the network, a ROM's
//! archive.
//!
//! A size, a count or an offset found there is a claim. Nothing here believes one: it is compared
//! with what the source holds, and with the most its reader expects, before any memory is asked for
//! and before any index is made. On the board `usize` has 32 bits and a failed allocation restarts
//! the device, so offsets are counted in 64 bits and every sum is checked.
//!
//! - [`Source`]: a file, or anything that seeks, read in little-endian fields.
//! - [`Bytes`]: the same over bytes in memory.
//! - [`read_whole`]: a small file or answer, whole, up to a maximum.

// Outside data: an index is one that was checked, and a number keeps its value.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        clippy::indexing_slicing,
        clippy::string_slice
    )
)]

mod bytes;
mod source;

pub use bytes::Bytes;
pub use source::{Source, read_whole};

/// Why data is refused.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// It says it holds more than there is.
    #[error("cut short")]
    CutShort,
    /// A length over the most its reader takes.
    #[error("{what} of {size} bytes, over the {most} expected")]
    TooLong {
        what: &'static str,
        size: u64,
        most: u64,
    },
    /// A number written on more bytes than its type has.
    #[error("a number too long")]
    Number,
}

impl Error {
    /// Whether there was no file to read, which is seldom a fault.
    pub fn is_missing(&self) -> bool {
        matches!(self, Error::Io(e) if e.kind() == std::io::ErrorKind::NotFound)
    }
}

/// `size`, when it is at most `most`, as a length in memory.
fn within(what: &'static str, size: u64, most: usize) -> Result<usize, Error> {
    usize::try_from(size)
        .ok()
        .filter(|&size| size <= most)
        .ok_or(Error::TooLong {
            what,
            size,
            most: most as u64,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error as Failure, ErrorKind};

    #[test]
    fn only_a_file_that_is_not_there_is_missing() {
        assert!(Error::from(Failure::from(ErrorKind::NotFound)).is_missing());
        assert!(!Error::from(Failure::from(ErrorKind::PermissionDenied)).is_missing());
        assert!(!Error::CutShort.is_missing());
    }
}
