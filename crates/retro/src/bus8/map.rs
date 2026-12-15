//! The memory map of an 8-bit machine as data: what serves each page of 256 bytes of its 64 KB
//! address space, for reads and for writes. A page is served by the machine's ROM (one image,
//! whatever its chips), by its RAM (one array, whatever its chips: battery-backed memory
//! included), or by its I/O, out of line. Mirrors are pages served by the same bytes; a page
//! reads one memory and writes another, or nothing, as the machine's decoding has it.
//!
//! Each entry holds the index of the page's bytes in the memories (the RAM's counted from
//! [`RAM`]) minus the page's address: an address plus its page's entry is the byte's index, a
//! single addition. An I/O page's entry is past both memories.
//!
//! One range of the ROM, where the program runs, is its window: read first, by a subtraction
//! and a comparison, before the tables. (On the RISC-V bench an HD6301 then runs as fast as on
//! its machine's own bus; through the tables first, 8 % slower.)
//!
//! This file needs only `core`: the RISC-V bench builds it as it is.

use core::ops::Range;

/// Where the RAM's indices start in the read table: past any ROM.
pub(crate) const RAM: u32 = 1 << 24;
/// An I/O page's entry: an address plus it is past both memories.
const IO: u32 = 1 << 31;

/// What serves each page of the address space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Map {
    read: [u32; 256],
    write: [u32; 256],
    /// The window: `len` bytes of the ROM from its byte `first`, read at the addresses from
    /// `base`.
    base: u32,
    first: u32,
    len: u32,
}

impl Default for Map {
    fn default() -> Self {
        Map::new()
    }
}

impl Map {
    /// A map of I/O only.
    pub(crate) const fn new() -> Map {
        Map {
            read: [IO; 256],
            write: [IO; 256],
            base: 0,
            first: 0,
            len: 0,
        }
    }

    /// The ROM read at `addresses` from its byte `first` on, and read there first: the window,
    /// where the program runs (one per map).
    pub(crate) fn window(mut self, addresses: Range<u32>, first: u32) -> Map {
        self.base = addresses.start;
        self.first = first;
        self.len = addresses.end - addresses.start;
        self.rom(addresses, first, u32::MAX)
    }

    /// The ROM read at `addresses`: the address `a` reads its byte `first + ((a - start) &
    /// mask)` (`mask` below the range's length: the bytes repeated through it).
    pub(crate) fn rom(mut self, addresses: Range<u32>, first: u32, mask: u32) -> Map {
        fill(&mut self.read, addresses, first, mask, 0);
        self
    }

    /// The RAM read and written at `addresses`, its bytes as [`Map::rom`]'s.
    pub(crate) fn ram(self, addresses: Range<u32>, first: u32, mask: u32) -> Map {
        self.ram_read(addresses.clone(), first, mask)
            .ram_write(addresses, first, mask)
    }

    /// The RAM read (not written) at `addresses`.
    pub(crate) fn ram_read(mut self, addresses: Range<u32>, first: u32, mask: u32) -> Map {
        fill(&mut self.read, addresses, first, mask, RAM);
        self
    }

    /// The RAM written (not read) at `addresses`.
    pub(crate) fn ram_write(mut self, addresses: Range<u32>, first: u32, mask: u32) -> Map {
        fill(&mut self.write, addresses, first, mask, 0);
        self
    }

    /// The index of the byte `a` reads, in the ROM (below [`RAM`]) or in the RAM (from
    /// [`RAM`]); past both for the I/O.
    #[inline(always)]
    pub(crate) fn read_index(&self, a: u16) -> usize {
        self.read[usize::from(a >> 8)].wrapping_add(u32::from(a)) as usize
    }

    /// The index in the RAM of the byte `a` writes; past it for the I/O.
    #[inline(always)]
    pub(crate) fn write_index(&self, a: u16) -> usize {
        self.write[usize::from(a >> 8)].wrapping_add(u32::from(a)) as usize
    }
}

/// The pages of `addresses` (a whole number of them).
fn pages(addresses: &Range<u32>) -> Range<usize> {
    debug_assert!(addresses.start.is_multiple_of(256) && addresses.end.is_multiple_of(256));
    debug_assert!(addresses.end <= 0x1_0000);
    (addresses.start >> 8) as usize..(addresses.end >> 8) as usize
}

fn fill(table: &mut [u32; 256], addresses: Range<u32>, first: u32, mask: u32, base: u32) {
    // A page's bytes stay together: the mask keeps the low 8 bits.
    debug_assert_eq!(mask & 0xff, 0xff);
    for page in pages(&addresses) {
        let address = (page as u32) << 8;
        let index = base + first + ((address - addresses.start) & mask);
        table[page] = index.wrapping_sub(address);
    }
}

/// The machine's memories for a run: its ROM and its RAM, as its [`Map`] serves them.
pub(crate) struct Memory<'a> {
    /// The ROM's window, and the address it starts at.
    window: &'a [u8],
    base: u32,
    map: &'a Map,
    rom: &'a [u8],
    pub(crate) ram: &'a mut [u8],
}

impl<'a> Memory<'a> {
    pub(crate) fn new(map: &'a Map, rom: &'a [u8], ram: &'a mut [u8]) -> Self {
        let window = map.first as usize..(map.first + map.len) as usize;
        Memory {
            window: rom.get(window).unwrap_or(&[]),
            base: map.base,
            map,
            rom,
            ram,
        }
    }

    /// The byte the memories answer at `a`, if they do: the window, the RAM, the rest of the
    /// ROM.
    #[inline(always)]
    pub(crate) fn read(&self, a: u16) -> Option<u8> {
        let w = u32::from(a).wrapping_sub(self.base) as usize;
        if let Some(&b) = self.window.get(w) {
            return Some(b);
        }
        let i = self.map.read_index(a);
        if let Some(&b) = self.ram.get(i.wrapping_sub(RAM as usize)) {
            return Some(b);
        }
        self.rom.get(i).copied()
    }

    /// Writes `value` at `a` if the RAM takes it there.
    #[inline(always)]
    pub(crate) fn write(&mut self, a: u16, value: u8) -> bool {
        match self.ram.get_mut(self.map.write_index(a)) {
            Some(b) => {
                *b = value;
                true
            }
            None => false,
        }
    }
}
