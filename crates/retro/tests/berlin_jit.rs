//! Run separately because the RV32 publisher is registered once per process.
#![cfg(feature = "m68k-jit")]

use femtochess_retro::machines::mephisto::modular::{Machine, Model};
use femtochess_retro::{rom, rv32};
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
#[ignore = "needs the ROMs"]
fn the_berlin_programs_fit_in_one_rv32_region() {
    static COMPILED: AtomicBool = AtomicBool::new(false);
    rv32::install_regions(|image| {
        assert_eq!(image.cpu(), "68000");
        assert!(!image.words().is_empty());
        COMPILED.store(true, Ordering::Relaxed);
        None // No executable memory needed on the host.
    });
    for model in [
        Model::Berl16,
        Model::Berl16a,
        Model::Berl16l,
        Model::Berl16Oc,
        Model::Berl16aOc,
        Model::Berl16lOc,
    ] {
        let archive = femtochess_test_support::rom_archive(rom::archive_set(model.set()));
        let bytes = rom::load_set(&archive, model.set());
        let bytes = bytes.unwrap_or_else(|| panic!("{model:?}: an incomplete archive"));
        let _machine = Machine::new(model, &bytes);
        assert!(COMPILED.swap(false, Ordering::Relaxed), "{model:?}");
    }
}
