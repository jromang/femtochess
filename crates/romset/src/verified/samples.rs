//! Sets made up for the tests, which nobody verified.

use super::{VerifiedSet, identity};
use crate::set_files;

impl VerifiedSet {
    /// A set of the right size without its program, for the tests that need no ROM.
    pub fn blank(set: &str) -> VerifiedSet {
        let size = set_files(set).map(|file| file.size).sum();
        VerifiedSet::made_of(set, vec![0; size])
    }

    /// `bytes` in the place of `set`'s program.
    pub fn made_of(set: &str, bytes: Vec<u8>) -> VerifiedSet {
        let set = identity(set).unwrap_or_else(|| panic!("{set} is not in the catalogue"));
        VerifiedSet {
            set,
            bytes: bytes.into(),
        }
    }
}
