//! What a machine tells the translator of itself: which part of its RAM the search runs in, what
//! memories it reaches, and what was measured of its program.
//!
//! None of it is trusted with more than speed. An address that is not where the profile says goes
//! to the interpreter, a place that is not what was recorded is translated as any other, and what
//! a program keeps in a register is checked in the code before it is relied on.
mod eag;
mod modules;

pub(crate) use eag::EAG_040;
pub(crate) use modules::{BERLIN_PRO, GENIUS, MODULE, TOURNAMENT};
use std::ops::Range;

/// The machines that have nothing but their fast RAM.
pub(crate) static FAST_RAM: JitProfile = JitProfile::FAST_RAM;

#[derive(Debug)]
pub(crate) struct JitProfile {
    /// The size of the primary bank of RAM.
    pub(crate) ram: usize,
    /// The part of it that is translated: the program copies its search there.
    pub(crate) window: Range<usize>,
    /// How far into the window the first translation is made. Before that the program waits for
    /// keys, in loops that have translations of their own.
    pub(crate) search: usize,
    /// How far into the window a translation that is there is gone on with, if no such loop runs:
    /// `None` for anywhere, out of the window too.
    pub(crate) resume: Option<usize>,
    /// Fewer instructions than this at a time, and again from the same places, are a loop that
    /// waits.
    pub(crate) idle_steps: u32,
    /// The ROM that translated code can read.
    pub(crate) rom: Rom,
    /// Whether pages of the ROM are translated too, as they get busy.
    pub(crate) rom_pages: bool,
    /// A second bank, which the search uses as its hash table.
    pub(crate) hash_bank: Option<HashBank>,
    /// Whether a search is worth a second translation of what it runs the most.
    pub(crate) second: bool,
    /// Of the 4 KiB after A5's data segment starts, the page that is used the most, as an offset
    /// in the RAM. With it, A5 is taken to stay as it is when the code is entered.
    pub(crate) data_page: Option<u32>,
    /// Where A3 points in the RAM while the search runs.
    pub(crate) frame: Option<u32>,
    /// Whether the program has words of data between its routines, and reads its opening book by
    /// a pair of moves from the ROM.
    pub(crate) mixed: bool,
    /// What was recorded of a game.
    pub(crate) recorded: Option<&'static Recorded>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rom {
    pub(crate) bytes: usize,
    pub(crate) wait: u32,
}

#[derive(Debug)]
pub(crate) struct HashBank {
    pub(crate) base: u32,
    /// The sizes that there are.
    pub(crate) sizes: &'static [usize],
    /// Whether an operand can be in it: its effective address, its size (0 for a byte, 2 for a
    /// long), and whether it is written. The others are looked for in the primary bank alone.
    pub(crate) holds: fn(ea: u32, size: u32, write: bool) -> bool,
}

/// The blocks of a program that ran the most, by their offsets in the window.
#[derive(Debug)]
pub(crate) struct Recorded {
    /// The value of A5, as an offset in the RAM, by which the program is known.
    pub(crate) anchor: u32,
    /// The order in which their code is best placed.
    pub(crate) block_order: &'static [u16],
    /// For each, the least share of the times that the next one came before or after it, in
    /// hundredths.
    pub(crate) shares: &'static [u8],
    /// Where the indirect jumps at the end of a block went, the most frequent places first.
    pub(crate) return_hints: &'static [(u16, &'static [u16])],
}

impl Recorded {
    /// Where the indirect jump at the end of the block `entry` went.
    pub(crate) fn targets(&self, entry: u16) -> &'static [u16] {
        let hint = self.return_hints.iter().find(|hint| hint.0 == entry);
        hint.map_or(&[], |hint| hint.1)
    }
}

impl JitProfile {
    /// A machine with 32 KiB of RAM without wait states, the lower half for the program.
    pub(crate) const FAST_RAM: Self = Self {
        ram: 0x8000,
        window: 0..0x4000,
        search: 0,
        resume: None,
        idle_steps: 16,
        rom: Rom {
            bytes: 0x2_0000,
            wait: 0,
        },
        rom_pages: true,
        hash_bank: None,
        second: true,
        data_page: None,
        frame: None,
        mixed: false,
        recorded: None,
    };
}
