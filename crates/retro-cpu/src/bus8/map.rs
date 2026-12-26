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
//! Two ranges are looked at first, by a subtraction and a comparison each, before the tables:
//! the ROM's window, where the program runs, and the RAM's, its first range. (On the RISC-V
//! bench an HD6301 then runs as fast as on its machine's own bus, 7 % slower through the
//! tables alone; the RAM's window saves a Z80 1 %.)
//!
//! This file needs only `core`: the RISC-V bench builds it as it is.

use core::ops::Range;

/// Where the RAM's indices start in the read table: past any ROM.
pub(crate) const RAM: u32 = 1 << 24;
/// An I/O page's entry: an address plus it is past both memories.
const IO: u32 = 1 << 31;

/// What serves each page of the address space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Map {
    read: [u32; 256],
    write: [u32; 256],
    /// The ROM's window: `len` bytes of the ROM from its byte `first`, read at the addresses
    /// from `base`.
    base: u32,
    first: u32,
    len: u32,
    /// The RAM's window: its first `ram_len` bytes, read and written at the addresses from
    /// `ram_base`.
    ram_base: u32,
    ram_len: u32,
}

impl Default for Map {
    fn default() -> Self {
        Map::new()
    }
}

impl Map {
    /// A map of I/O only.
    pub const fn new() -> Map {
        Map {
            read: [IO; 256],
            write: [IO; 256],
            base: 0,
            first: 0,
            len: 0,
            ram_base: 0,
            ram_len: 0,
        }
    }

    /// The ROM read at `addresses` from its byte `first` on, and read there first: the window,
    /// where the program runs (one per map; its pages not mapped again).
    #[must_use]
    pub fn window(mut self, addresses: Range<u32>, first: u32) -> Map {
        self.base = addresses.start;
        self.first = first;
        self.len = addresses.end - addresses.start;
        self.rom(addresses, first, u32::MAX)
    }

    /// The ROM read at `addresses`: the address `a` reads its byte `first + ((a - start) &
    /// mask)` (`mask` below the range's length: the bytes repeated through it).
    #[must_use]
    pub fn rom(mut self, addresses: Range<u32>, first: u32, mask: u32) -> Map {
        fill(&mut self.read, addresses, first, mask, 0);
        self
    }

    /// The RAM read and written at `addresses`, its bytes as [`Map::rom`]'s. The first such
    /// range from the RAM's first byte is its window, looked at first (its first copy if
    /// mirrored; its pages not mapped again).
    #[must_use]
    pub fn ram(mut self, addresses: Range<u32>, first: u32, mask: u32) -> Map {
        if self.ram_len == 0 && first == 0 {
            self.ram_base = addresses.start;
            self.ram_len = (addresses.end - addresses.start).min(mask.saturating_add(1));
        }
        self.ram_read(addresses.clone(), first, mask)
            .ram_write(addresses, first, mask)
    }

    /// The RAM read (not written) at `addresses`.
    #[must_use]
    pub fn ram_read(mut self, addresses: Range<u32>, first: u32, mask: u32) -> Map {
        fill(&mut self.read, addresses, first, mask, RAM);
        self
    }

    /// The RAM written (not read) at `addresses`.
    #[must_use]
    pub fn ram_write(mut self, addresses: Range<u32>, first: u32, mask: u32) -> Map {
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

    /// The windows say what the tables say.
    fn windows_agree(&self) -> bool {
        let rom = pages(&(self.base..self.base + self.len))
            .all(|page| self.read[page] == self.first.wrapping_sub(self.base));
        let ram = pages(&(self.ram_base..self.ram_base + self.ram_len)).all(|page| {
            self.read[page] == RAM.wrapping_sub(self.ram_base)
                && self.write[page] == 0u32.wrapping_sub(self.ram_base)
        });
        rom && ram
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
pub struct Memory<'a> {
    /// The ROM's window, and the address it starts at.
    window: &'a [u8],
    base: u32,
    /// The RAM's window: its first `ram_len` bytes from `ram_base`.
    ram_base: u32,
    ram_len: u32,
    map: &'a Map,
    rom: &'a [u8],
    pub ram: &'a mut [u8],
}

debug_of! { [impl std::fmt::Debug for Memory<'_>] "Memory", base, ram_base }

impl<'a> Memory<'a> {
    pub fn new(map: &'a Map, rom: &'a [u8], ram: &'a mut [u8]) -> Self {
        debug_assert!(map.windows_agree());
        let window = map.first as usize..(map.first + map.len) as usize;
        Memory {
            window: rom.get(window).unwrap_or(&[]),
            base: map.base,
            ram_base: map.ram_base,
            ram_len: map.ram_len,
            map,
            rom,
            ram,
        }
    }

    /// Immutable linear code, with the same priority as in read().
    pub(crate) fn rom_window(&self) -> (u32, &'a [u8]) {
        (self.base, self.window)
    }

    /// The ROM, all of it.
    pub fn rom(&self) -> &'a [u8] {
        self.rom
    }

    /// The byte the memories answer at `a`, if they do: the ROM's window, the RAM's, the
    /// rest of the RAM, the rest of the ROM.
    #[inline(always)]
    pub fn read(&self, a: u16) -> Option<u8> {
        let w = u32::from(a).wrapping_sub(self.base) as usize;
        if let Some(&b) = self.window.get(w) {
            return Some(b);
        }
        let r = u32::from(a).wrapping_sub(self.ram_base);
        if r < self.ram_len
            && let Some(&b) = self.ram.get(r as usize)
        {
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
    pub fn write(&mut self, a: u16, value: u8) -> bool {
        let r = u32::from(a).wrapping_sub(self.ram_base);
        let i = if r < self.ram_len {
            r as usize
        } else {
            self.map.write_index(a)
        };
        match self.ram.get_mut(i) {
            Some(b) => {
                *b = value;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ROM of 16 KB whose bytes tell their index's high byte, a RAM of 1 KB.
    fn memories() -> ([u8; 0x4000], [u8; 0x400]) {
        (core::array::from_fn(|i| (i >> 8) as u8), [0; 0x400])
    }

    #[test]
    fn pages_read_and_write_as_mapped() {
        let map = Map::new()
            .window(0x0000..0x1000, 0)
            .rom(0x4000..0x5000, 0x1000, u32::MAX)
            .rom(0x8000..0xa000, 0x3000, 0xfff)
            .ram(0x6000..0x8000, 0, 0x3ff)
            .ram_read(0xc000..0xc400, 0, u32::MAX);
        let (rom, mut ram) = memories();
        let mut memory = Memory::new(&map, &rom, &mut ram);
        assert_eq!(memory.read(0x0123), Some(0x01));
        assert_eq!(memory.read(0x4a00), Some(0x1a));
        // Mirrored: $9xxx reads $8xxx's bytes.
        assert_eq!(memory.read(0x8500), Some(0x35));
        assert_eq!(memory.read(0x9500), Some(0x35));
        // The RAM, mirrored every 1 KB; read-only at $C000.
        assert!(memory.write(0x6005, 7));
        assert_eq!(memory.read(0x6405), Some(7));
        assert_eq!(memory.read(0x7c05), Some(7));
        assert_eq!(memory.read(0xc005), Some(7));
        assert!(!memory.write(0xc005, 9));
        // The I/O: the pages left alone, and the writes to the ROM.
        assert_eq!(memory.read(0x2000), None);
        assert_eq!(memory.read(0xffff), None);
        assert!(!memory.write(0x0123, 1));
        assert_eq!(memory.read(0x0123), Some(0x01));
    }

    #[test]
    fn the_windows_are_the_first_ranges() {
        let map = Map::new()
            .window(0x8000..0xc000, 0)
            .ram(0x2000..0x4000, 0, 0x3ff)
            .ram(0x4000..0x4400, 0, u32::MAX);
        assert_eq!((map.base, map.len), (0x8000, 0x4000));
        assert_eq!((map.ram_base, map.ram_len), (0x2000, 0x400));
        assert!(map.windows_agree());
        let remapped = map.rom(0x8000..0x8100, 0x100, u32::MAX);
        assert!(!remapped.windows_agree());
    }
}
