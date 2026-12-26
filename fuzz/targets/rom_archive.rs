//! An archive of ROMs, as the installer searches it and as a machine loads it.
#![no_main]

use femtochess_romset::{self as romset, KnownRom};
use libfuzzer_sys::fuzz_target;
use sha2::{Digest, Sha256};

fuzz_target!(|data: &[u8]| {
    // The program that the seeds hold: no ROM, sixteen bytes that count.
    let program: [u8; 16] = std::array::from_fn(|n| n as u8);
    let known = KnownRom {
        set: "fake",
        name: "Fake 1999",
        file: "fake.bin",
        size: program.len(),
        crc32: romset::crc32(&program),
        sha256: Sha256::digest(program).into(),
    };
    for (_, bytes) in romset::scan(data, &[known]) {
        assert_eq!(bytes, program);
    }
    let _ = romset::load_set(data, "rebel5");
    romset::from_zip(data, known.crc32);
});
