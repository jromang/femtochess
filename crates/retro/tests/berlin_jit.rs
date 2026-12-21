//! Run separately because the RV32 publisher is registered once per process.
#![cfg(feature = "m68k-jit")]

use femtochess_retro::modular::{Machine, Model};
use femtochess_retro::{rom, rv32};
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn the_berlin_programs_fit_in_one_rv32_region() {
    let Some(dir) = std::env::var_os("FEMTOCHESS_ROMS").map(std::path::PathBuf::from) else {
        return;
    };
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
        let path = dir.join(format!("{}.zip", rom::archive_set(model.set())));
        if !path.exists() {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        }
        let bytes = rom::load_set(&std::fs::read(path).expect("ROM archive"), model.set())
            .unwrap_or_else(|| panic!("{}", model.set()));
        let _machine = Machine::new(model, &model.image(&bytes));
        assert!(COMPILED.swap(false, Ordering::Relaxed), "{model:?}");
    }
}
