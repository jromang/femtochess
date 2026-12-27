//! What the translator is told of the boards with a 68020 or a 68030, whose programs copy their
//! search to the upper part of a large RAM.
use super::{HashBank, JitProfile, Rom};

/// The 32 bit modules.
const MODULE_RAM: JitProfile = JitProfile {
    ram: 0x10_0000,
    window: 0xe4000..0xec000,
    search: 0x2000,
    resume: Some(0x1000),
    rom_pages: false,
    ..JitProfile::FAST_RAM
};

pub static MODULE: JitProfile = MODULE_RAM;

/// Almeria's move generator starts in the page before Portorose's.
/// The search spends much of its time in the first two pages after it.
pub static ALMERIA: JitProfile = JitProfile {
    window: 0xe3000..0xeb000,
    search: 0x1000,
    resume: Some(0x600),
    ..MODULE_RAM
};

pub static BERLIN_PRO: JitProfile = JitProfile {
    search: 0x1400,
    window: 0xe4000..0xec000,
    ram: 0x10_0000,
    resume: Some(0x1000),
    rom_pages: false,
    ..JitProfile::FAST_RAM
};

/// The tournament machines, whose RAM is at zero.
pub static TOURNAMENT: JitProfile = JitProfile {
    ram: 0x4_0000,
    window: 0x4000..0xc000,
    search: 0x1400,
    resume: Some(0x1000),
    rom_pages: false,
    hash_bank: Some(HashBank {
        base: 0x8000_0000,
        sizes: &[0x20_0000, 0x80_0000],
        // The search looks at its table through A2.
        holds: |ea, _, _| matches!(ea, 18 | 26 | 34 | 42 | 50),
    }),
    ..JitProfile::FAST_RAM
};

/// The window starts a page later than on the tournament boards, to include London's evaluation.
pub static GENIUS: JitProfile = JitProfile {
    ram: 0x4_0000,
    window: 0x25000..0x2d000,
    search: 0x1000,
    resume: None,
    // The loop that waits for a key calls two routines outside the window.
    idle_steps: 24,
    rom: Rom {
        bytes: 0x4_0000,
        wait: 20,
    },
    rom_pages: false,
    hash_bank: Some(HashBank {
        base: 0x4000_0000,
        sizes: &[0x8_0000],
        // The words that are read at a displacement from A2 are fields in the main RAM.
        holds: |ea, size, write| {
            matches!(ea, 18 | 26 | 34 | 50) || ea == 42 && (write || size != 1)
        },
    }),
    // The search warms up in the opening book, which is not what to translate again.
    second: false,
    frame: Some(0x7f00),
    mixed: true,
    ..JitProfile::FAST_RAM
};
