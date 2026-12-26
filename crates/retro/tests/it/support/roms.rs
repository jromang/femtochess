//! The machines' ROMs.

use femtochess_retro::rom::{self, VerifiedSet};

/// A set's ROMs in order, from the user's archives. A test that calls it is marked
/// `#[ignore = "needs the ROMs"]`: `cargo xtask test --full` runs it, and it fails without them.
pub(crate) fn load(set: &str) -> VerifiedSet {
    let archive = femtochess_test_support::rom_archive(rom::archive_set(set));
    rom::load_set(&archive, set).unwrap_or_else(|| panic!("{set}: an incomplete archive"))
}
