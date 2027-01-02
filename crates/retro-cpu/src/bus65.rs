//! The one bus of all the 6502 machines. The core ([`crate::m65`]) is built for each type of
//! bus it drives. Most machines share the paged loop ([`run`]). The fastest
//! fixed-map boards use [`run_flat`] to access ROM and RAM directly.
//!
//! - The memory map is data: a page table ([`Memory::map`], 256 pages of 256 bytes), each page
//!   read from the ROM or read and written in the RAM at an offset, inline, without a call (an
//!   opcode or an operand looked for in the ROM first, data in the RAM). A mirror is a page
//!   mapped twice; a bank switch rewrites the pages it moves.
//! - A second RAM (a banked one, a RAM elsewhere) is looked at out of line, as are the pages
//!   whose accesses the clock divider counts (Fidelity's boards).
//! - The rest (the I/O, and the pages that mix memory and I/O) goes to the machine's own code
//!   ([`Io65`]) behind a call, out of line, the memories at hand.
//! - The interrupt lines, the time and the end of the slice are data the loop, the bus and the
//!   I/O share ([`Pins`]): the loop hands the lines to the CPU when they change (a held request,
//!   a pulse: data too), counts the time in 32 bits from the slice's start, and ends the slice
//!   where the I/O brings it forward (a timer set). The machines' consts (a held IRQ, the
//!   divider, a waiting CPU idling) are data too.

use std::sync::Arc;

mod bus;

pub use bus::{
    Bus65, Chip, Cpu65, Io65, Map, Mem, Pins, RomFrom, run, run_banked, run_flat, run_timed,
};

/// A machine's memories and the state the bus shares: its ROMs (shared by its snapshots), its
/// RAMs, its page table and its lines.
#[derive(Clone, Debug)]
pub struct Memory {
    pub rom: Arc<[u8]>,
    pub ram: Box<[u8]>,
    pub ram2: Box<[u8]>,
    pub map: Map,
    pub pins: Pins,
}

impl Memory {
    /// Populate a socket in an address-aligned 64 KiB image before boot.
    pub fn cartridge(&mut self, start: u16, data: &[u8]) {
        let end = usize::from(start) + data.len();
        Arc::make_mut(&mut self.rom)[usize::from(start)..end].copy_from_slice(data);
        self.map.rom(start, (end - 1) as u16, usize::from);
    }

    /// The ROM and a RAM of `ram` bytes (zeroed), every page to the I/O until mapped.
    pub fn new(rom: Arc<[u8]>, ram: usize) -> Memory {
        Memory {
            rom,
            ram: vec![0; ram].into_boxed_slice(),
            ram2: Box::default(),
            map: Map::new(),
            pins: Pins::default(),
        }
    }

    /// RAM starting at zero, decoded up to its last address.
    pub fn low_ram(rom: Arc<[u8]>, last: u16) -> Memory {
        Self::mirrored_ram(rom, last, last)
    }

    /// Only the low address lines in `mask` reach the chip. The other
    /// lines select copies of the same bytes throughout the window.
    pub fn mirrored_ram(rom: Arc<[u8]>, mask: u16, last: u16) -> Memory {
        debug_assert!((usize::from(mask) + 1).is_power_of_two());
        debug_assert_eq!(mask & 0xff, 0xff);
        debug_assert_eq!(last & 0xff, 0xff);
        let mut memory = Self::new(rom, usize::from(mask) + 1);
        memory.map.ram(0, last, |a| usize::from(a & mask));
        memory
    }

    /// The bus for the time of a run, the I/O `io`'s.
    #[inline]
    pub fn bus<'a>(&'a mut self, io: &'a mut dyn Io65) -> Bus65<'a> {
        Bus65::new(
            Mem {
                map: &mut self.map,
                rom: &self.rom,
                ram: &mut self.ram,
                ram2: &mut self.ram2,
                pins: &mut self.pins,
            },
            io,
        )
    }
}
