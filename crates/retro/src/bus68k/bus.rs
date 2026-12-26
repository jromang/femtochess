//! The one bus of all the 68k machines. The CPU engines are built for each type of bus they
//! drive (the 68000's is a table of some 600 handlers, each with the bus's code inlined), so
//! every machine drives the same type, [`Bus68k`]: its memory map is data, its I/O is code
//! behind a call.
//!
//! - The ROM at 0 (where the 68k's reset vectors are) and a RAM are read and written inline,
//!   without a call: on most machines the program runs from the one and keeps its stack and
//!   variables in the other. The ROM's reads and the RAM's accesses can wait a number of cycles.
//! - A few more memories (a hash table, a second RAM, an opening book, a mirrored bank, a ROM
//!   elsewhere than at 0) are looked at out of line, in the order given, before the I/O.
//! - The rest goes to the machine's own code ([`Io68k`]).
//!
//! The address lines are applied out of line: a machine's memories lie within them, so an
//! address beyond them misses the ROM and the RAM inline, and is looked at again masked.
//!
//! The engines only make aligned accesses (a word at an even address, a long at a multiple of
//! four), so an access that starts in a memory lies all inside it when the memory starts and
//! ends on such boundaries (every machine's do). One that does not fit is passed on, as each
//! machine's own bus did, to the next memory or to the I/O.
//!
//! A word view of aligned ROMs lets RV32 fetch each instruction with one
//! halfword load. Unaligned or odd-sized images use the ordinary byte bus.

use m68k::{Bus, BusFault, FunctionCode, IackResponse, Size};

/// What a machine's run loop, its I/O and the bus share on every step.
#[derive(Clone, Debug, Default)]
pub(crate) struct Pins {
    #[cfg(feature = "m68k-jit")]
    pub(crate) classic: Option<crate::jit68k::Classic>,
    #[cfg(feature = "m68k-jit")]
    pub(crate) jit: Option<Box<crate::jit68k::Cache>>,
    /// The interrupt level the machine drives on the CPU's pins (0: none).
    pub(crate) ipl: u8,
    /// The cycles run in the slice so far, before the instruction about to run.
    pub(crate) elapsed: u32,
    /// Wait cycles of the accesses since the run loop last took them.
    pub(crate) waits: u32,
}

/// A machine's I/O: the accesses its memories do not answer (`a` within its address lines).
pub(crate) trait Io68k: std::any::Any {
    fn read(&mut self, pins: &mut Pins, a: u32, size: Size) -> u32;
    fn write(&mut self, pins: &mut Pins, a: u32, size: Size, value: u32);
    /// Bus address and side-effect-free V5 status. Stable until the
    /// next interpreted bus operation or the end of the current slice.
    #[cfg(feature = "m68k-jit")]
    fn link_status(&self) -> super::link::LinkStatus {
        super::link::LinkStatus::ABSENT
    }
    /// What the translator of the later processors has to know of the machine.
    #[cfg(feature = "m68k-jit")]
    fn jit_profile(&self) -> Option<&'static crate::jit68k::JitProfile> {
        None
    }
    /// Dedicated digit/LED and row selector ports. Writes here cannot insert
    /// waits, change interrupt levels or remap memory.
    #[cfg(feature = "m68k-jit")]
    fn display_ports(&self) -> Option<(u32, u32)> {
        None
    }
    /// The interrupt-acknowledge cycle for `level`.
    fn iack(&mut self, pins: &mut Pins, level: u8) -> IackResponse {
        let _ = (pins, level);
        IackResponse::Autovector
    }
    /// A look at the LEDs (the run loop's, now and then).
    fn sample(&mut self) {}
}

/// The bytes of a memory looked at out of line.
enum Bytes<'a> {
    Rom(&'a [u8]),
    Ram(&'a mut [u8]),
}

/// A memory looked at out of line: `len` addresses from `base`, `bytes` repeated through them.
struct Region<'a> {
    base: u32,
    len: u32,
    mask: u32,
    bytes: Bytes<'a>,
}

impl Default for Region<'_> {
    fn default() -> Self {
        Region {
            base: 0,
            len: 0,
            mask: 0,
            bytes: Bytes::Rom(&[]),
        }
    }
}

/// The memories looked at out of line, at most.
const MORE: usize = 3;

/// The bus a 68k machine's CPU drives, for the time of a run: its memories and its I/O.
pub(crate) struct Bus68k<'a> {
    #[cfg(feature = "m68k-jit")]
    pub(crate) classic: bool,
    #[cfg(feature = "m68k-jit")]
    pub(crate) text_written: bool,
    /// Reuse a validation across slices only while this bus exclusively
    /// borrows the same RAM and the last slice checked all its writes.
    #[cfg(feature = "m68k-jit")]
    pub(crate) text_checked: bool,
    /// The address lines.
    pub(crate) mask: u32,
    /// The ROM at 0, and the cycles each read of it waits.
    pub(crate) rom: &'a [u8],
    words: &'a [u16],
    pub(crate) rom_wait: u32,
    /// The RAM at `ram_base`, and the cycles each access to it waits.
    pub(crate) ram_base: u32,
    pub(crate) ram: &'a mut [u8],
    pub(crate) ram_wait: u32,
    more: [Region<'a>; MORE],
    /// The memories in `more`.
    count: usize,
    pub(crate) pins: &'a mut Pins,
    io: &'a mut dyn Io68k,
}

impl<'a> Bus68k<'a> {
    /// A bus of the address lines in `mask`, without memory yet: everything goes to `io`.
    #[inline(always)]
    pub(crate) fn new(mask: u32, pins: &'a mut Pins, io: &'a mut dyn Io68k) -> Self {
        Bus68k {
            #[cfg(feature = "m68k-jit")]
            classic: false,
            #[cfg(feature = "m68k-jit")]
            text_written: false,
            #[cfg(feature = "m68k-jit")]
            text_checked: false,
            mask,
            rom: &[],
            words: &[],
            rom_wait: 0,
            ram_base: 0,
            ram: &mut [],
            ram_wait: 0,
            more: Default::default(),
            count: 0,
            pins,
            io,
        }
    }

    /// A ROM at `base` (none if empty): the first at 0 is read inline, each read waiting `wait`
    /// cycles; the others out of line (without waits).
    #[inline(always)]
    pub(crate) fn rom(mut self, base: u32, bytes: &'a [u8], wait: u32) -> Self {
        if bytes.is_empty() {
            return self;
        }
        if base == 0 && self.rom.is_empty() {
            (self.rom, self.rom_wait) = (bytes, wait);
            self.words = bytemuck::try_cast_slice(bytes).unwrap_or_default();
            return self;
        }
        debug_assert_eq!(wait, 0, "waits only on the ROM read inline");
        self.add(base, bytes.len() as u32, Bytes::Rom(bytes))
    }

    /// A RAM at `base` (none if empty): the first is read and written inline, each access
    /// waiting `wait` cycles; the others out of line (without waits), in the order given.
    #[inline(always)]
    pub(crate) fn ram(mut self, base: u32, bytes: &'a mut [u8], wait: u32) -> Self {
        if bytes.is_empty() {
            return self;
        }
        if self.ram.is_empty() {
            (self.ram_base, self.ram, self.ram_wait) = (base, bytes, wait);
            return self;
        }
        debug_assert_eq!(wait, 0, "waits only on the RAM read inline");
        self.add(base, bytes.len() as u32, Bytes::Ram(bytes))
    }

    /// A RAM looked at out of line: `len` addresses from `base`, `bytes` (a power of two of
    /// them) repeated through them.
    pub(crate) fn mirror(self, base: u32, len: u32, bytes: &'a mut [u8]) -> Self {
        self.add(base, len, Bytes::Ram(bytes))
    }

    #[inline(always)]
    fn add(mut self, base: u32, len: u32, bytes: Bytes<'a>) -> Self {
        let size = match &bytes {
            Bytes::Rom(b) => b.len(),
            Bytes::Ram(b) => b.len(),
        } as u32;
        // Unmirrored, the bytes need no mask; mirrored, they are a power of two.
        debug_assert!(len <= size || size.is_power_of_two());
        let mask = if len <= size { u32::MAX } else { size - 1 };
        self.more[self.count] = Region {
            base,
            len,
            mask,
            bytes,
        };
        self.count += 1;
        self
    }

    #[cfg(feature = "m68k-jit")]
    pub(crate) fn jit_profile(&self) -> Option<&'static crate::jit68k::JitProfile> {
        self.io.jit_profile()
    }
    #[cfg(feature = "m68k-jit")]
    pub(crate) fn link_status(&self) -> super::link::LinkStatus {
        self.io.link_status()
    }
    /// Deliver every byte of a decoded shift loop at the same clock as
    /// the interpreter. Validate the entire run before its first write.
    #[cfg(feature = "m68k-jit")]
    pub(crate) fn display_bits(
        &mut self,
        address: u32,
        bits: u8,
        count: u32,
        start: u32,
        period: u32,
    ) -> Option<()> {
        let (base, _) = self.io.display_ports()?;
        let offset = address.checked_sub(base)?;
        if count == 0 || count > 8 || offset >= 16 || offset + 2 * (count - 1) >= 16 {
            return None;
        }
        for i in 0..count {
            self.pins.elapsed = start + i * period;
            self.io
                .write(self.pins, address + 2 * i, Size::Byte, u32::from(bits >> i));
        }
        Some(())
    }
    #[cfg(feature = "m68k-jit")]
    pub(crate) fn display_clear(&mut self, address: u32, start: u32) -> Option<()> {
        let (base, _) = self.io.display_ports()?;
        if address != base {
            return None;
        }
        for i in 0..9 {
            self.pins.elapsed = start + i * 8;
            self.io.write(self.pins, address + 2 * i, Size::Word, 0);
        }
        Some(())
    }

    #[cfg(feature = "m68k-jit")]
    pub(crate) fn display_select(&mut self, address: u32, bits: u8, start: u32) -> Option<()> {
        let (_, mux) = self.io.display_ports()?;
        if address != mux + 1 {
            return None;
        }
        for (i, offset) in [0, 12, 28, 44].into_iter().enumerate() {
            self.pins.elapsed = start + offset;
            self.io.write(
                self.pins,
                address + 2 * i as u32,
                Size::Byte,
                u32::from(bits >> i),
            );
        }
        Some(())
    }

    /// Borrow the original device between slices without rebuilding the
    /// whole map. The caller must request the type it gave to new().
    #[inline]
    pub(crate) fn device<I: Io68k>(&mut self) -> &mut I {
        (self.io as &mut dyn std::any::Any)
            .downcast_mut()
            .expect("the device should be of the type that the bus was made with")
    }

    /// A look at the machine's LEDs.
    pub(crate) fn sample(&mut self) {
        self.io.sample();
    }

    // Bound every direct window by the CPU and board address lines.
    #[cfg(feature = "m68k-jit")]
    pub(crate) fn linear(&self, cpu_mask: u32) -> bool {
        let mask = self.mask & cpu_mask;
        let fits = |addr: u32, len: u32| {
            addr.checked_add(len.saturating_sub(1))
                .is_some_and(|end| end <= mask)
        };
        mask & mask.wrapping_add(1) == 0
            && self.ram_base & 3 == 0
            && fits(self.ram_base, self.ram.len() as u32)
            && self.more[..self.count].iter().all(|r| fits(r.base, r.len))
    }

    /// Borrow a second, independent linear bank alongside the primary.
    /// Only the first extra mapping can be used without checking aliases.
    #[cfg(feature = "m68k-jit")]
    pub(crate) fn banks(&mut self, base: u32, len: usize) -> (&mut [u8], Option<&mut [u8]>) {
        let r = &mut self.more[0];
        let extra = if self.count > 0
            && r.base == base
            && r.len as usize == len
            && r.mask == u32::MAX
            && base as usize >= self.rom.len()
            && (u64::from(base) + len as u64 <= u64::from(self.ram_base)
                || u64::from(self.ram_base) + self.ram.len() as u64 <= u64::from(base))
            && let Bytes::Ram(b) = &mut r.bytes
            && b.as_ptr().addr() & 1 == 0
        {
            Some(&mut b[..len])
        } else {
            None
        };
        (self.ram, extra)
    }

    /// A contiguous, side-effect-free bus window. Refuse aliases, mirrors,
    /// bank crossings and I/O. Used only for proven linear loop accesses.
    #[cfg(feature = "m68k-jit")]
    pub(crate) fn span(&self, addr: u32) -> Option<(&[u8], u32)> {
        if (addr as usize) < self.rom.len() {
            return Some((&self.rom[addr as usize..], self.rom_wait));
        }
        let off = addr.wrapping_sub(self.ram_base) as usize;
        if off < self.ram.len() {
            return Some((&self.ram[off..], self.ram_wait));
        }
        if addr & !self.mask != 0 {
            return None;
        }
        for r in &self.more[..self.count] {
            let off = addr.wrapping_sub(r.base);
            if off < r.len {
                if r.mask != u32::MAX {
                    return None;
                }
                let bytes: &[u8] = match &r.bytes {
                    Bytes::Ram(b) => b,
                    Bytes::Rom(b) => b,
                };
                return Some((&bytes[off as usize..r.len as usize], 0));
            }
        }
        None
    }

    #[cfg(feature = "m68k-jit")]
    pub(crate) fn writable(&mut self, addr: u32) -> Option<(&mut [u8], u32)> {
        let off = addr.wrapping_sub(self.ram_base) as usize;
        if off < self.ram.len() {
            self.text_written = true;
            return Some((&mut self.ram[off..], self.ram_wait));
        }
        if addr & !self.mask != 0 || (addr as usize) < self.rom.len() {
            return None;
        }
        for r in &mut self.more[..self.count] {
            let off = addr.wrapping_sub(r.base);
            if off < r.len {
                if r.mask != u32::MAX {
                    return None;
                }
                let Bytes::Ram(b) = &mut r.bytes else {
                    return None;
                };
                return Some((&mut b[off as usize..r.len as usize], 0));
            }
        }
        None
    }

    /// A read of the ROM or the RAM.
    #[inline(always)]
    fn read_inline(&mut self, a: u32, size: Size) -> Option<u32> {
        if let Some(v) = load(self.rom, a, size) {
            if self.rom_wait != 0 {
                self.pins.waits += self.rom_wait;
            }
            return Some(v);
        }
        let v = load(self.ram, a.wrapping_sub(self.ram_base), size)?;
        if self.ram_wait != 0 {
            self.pins.waits += self.ram_wait;
        }
        Some(v)
    }

    /// A write to the RAM.
    #[inline(always)]
    fn write_inline(&mut self, a: u32, size: Size, value: u32) -> bool {
        if !store(self.ram, a.wrapping_sub(self.ram_base), size, value) {
            return false;
        }
        #[cfg(feature = "m68k-jit")]
        {
            let offset = a.wrapping_sub(self.ram_base);
            self.text_written |= if self.ram.len() == 0x40000 {
                let start = if self.ram_base == 0x8000_0000 {
                    0x25000
                } else {
                    0x4000
                };
                offset < start + 0x8000 && offset + size.bytes() > start
            } else if self.ram.len() == 0x100000 {
                offset < 0xec000 && offset + size.bytes() > 0xe4000
            } else {
                offset < 0x4000
            };
        }
        if self.ram_wait != 0 {
            self.pins.waits += self.ram_wait;
        }
        true
    }

    /// A read the ROM and the RAM did not answer at `address`: at the address the lines see,
    /// the ROM and the RAM again, the other memories, else the I/O.
    #[cold]
    #[inline(never)]
    fn read_more(&mut self, address: u32, size: Size) -> u32 {
        let a = address & self.mask;
        if a != address
            && let Some(v) = self.read_inline(a, size)
        {
            return v;
        }
        for r in &self.more[..self.count] {
            let off = a.wrapping_sub(r.base);
            if off < r.len {
                let bytes: &[u8] = match &r.bytes {
                    Bytes::Rom(b) => b,
                    Bytes::Ram(b) => b,
                };
                if let Some(v) = load(bytes, off & r.mask, size) {
                    return v;
                }
            }
        }
        self.io.read(self.pins, a, size)
    }

    /// A write the RAM did not take at `address`: at the address the lines see, the RAM again,
    /// the other RAMs, else the I/O.
    #[cold]
    #[inline(never)]
    fn write_more(&mut self, address: u32, size: Size, value: u32) {
        let a = address & self.mask;
        if a != address && self.write_inline(a, size, value) {
            return;
        }
        for r in &mut self.more[..self.count] {
            let off = a.wrapping_sub(r.base);
            if off < r.len
                && let Bytes::Ram(bytes) = &mut r.bytes
                && store(bytes, off & r.mask, size, value)
            {
                return;
            }
        }
        self.io.write(self.pins, a, size, value);
    }
}

impl Bus for Bus68k<'_> {
    const CAN_FAULT: bool = false;

    #[inline(always)]
    fn fetch_word(&mut self, address: u32, fc: FunctionCode) -> Result<u32, BusFault> {
        if let Some(&word) = self.words.get((address >> 1) as usize) {
            if self.rom_wait != 0 {
                self.pins.waits += self.rom_wait;
            }
            return Ok(u32::from(u16::from_be(word)));
        }
        // The faster machines copy their text to RAM. Check this bank
        // directly, without a second ROM lookup or a general data cycle.
        let off = address.wrapping_sub(self.ram_base) as usize;
        if off & 1 == 0
            && let Ok(words) = bytemuck::try_cast_slice::<u8, u16>(self.ram)
            && let Some(&word) = words.get(off >> 1)
        {
            self.pins.waits += self.ram_wait;
            return Ok(u32::from(u16::from_be(word)));
        }
        self.read(address, Size::Word, fc)
    }

    #[inline]
    fn read(&mut self, address: u32, size: Size, _fc: FunctionCode) -> Result<u32, BusFault> {
        Ok(match self.read_inline(address, size) {
            Some(v) => v,
            None => self.read_more(address, size),
        })
    }

    #[inline]
    fn write(
        &mut self,
        address: u32,
        size: Size,
        value: u32,
        _fc: FunctionCode,
    ) -> Result<(), BusFault> {
        if !self.write_inline(address, size, value) {
            self.write_more(address, size, value);
        }
        Ok(())
    }

    fn iack(&mut self, level: u8) -> IackResponse {
        self.io.iack(self.pins, level)
    }
}

/// Reads `size` big-endian bytes at `i` of `mem`, if they are all there.
#[inline(always)]
fn load(mem: &[u8], i: u32, size: Size) -> Option<u32> {
    // From `i` first: `i` is then within the length, and the size after it cannot wrap.
    let rest = mem.get(i as usize..)?;
    match size {
        Size::Byte => rest.first().map(|&b| u32::from(b)),
        Size::Word => rest
            .first_chunk()
            .map(|&w| u32::from(u16::from_be_bytes(w))),
        Size::Long => rest.first_chunk().map(|&l| u32::from_be_bytes(l)),
    }
}

/// Writes `size` big-endian bytes of `value` at `i` of `mem`, if they are all there.
#[inline(always)]
fn store(mem: &mut [u8], i: u32, size: Size, value: u32) -> bool {
    let Some(rest) = mem.get_mut(i as usize..) else {
        return false;
    };
    match size {
        Size::Byte => match rest.first_mut() {
            Some(b) => *b = value as u8,
            None => return false,
        },
        Size::Word => match rest.first_chunk_mut() {
            Some(w) => *w = (value as u16).to_be_bytes(),
            None => return false,
        },
        Size::Long => match rest.first_chunk_mut() {
            Some(l) => *l = value.to_be_bytes(),
            None => return false,
        },
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Io;
    impl Io68k for Io {
        fn read(&mut self, _: &mut Pins, _: u32, _: Size) -> u32 {
            0xfeed
        }
        fn write(&mut self, _: &mut Pins, _: u32, _: Size, _: u32) {
            unreachable!()
        }
    }

    #[cfg(feature = "m68k-jit")]
    #[test]
    fn writes_overlapping_translated_pages_invalidate_the_bank() {
        for (base, len, start) in [
            (0, 0x40000, 0x4000),
            (0x8000_0000, 0x40000, 0x25000),
            (0x400000, 0x100000, 0xe4000),
            (0x4000_0000, 0x100000, 0xe4000),
        ] {
            let mut pins = Pins::default();
            let mut ram = vec![0; len];
            let mut io = Io;
            let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(base, &mut ram, 0);
            let first = base + start;
            for (addr, expected) in [
                (first - 4, false),
                (first - 2, true),
                (first, true),
                (first + 0x7ffc, true),
                (first + 0x8000, false),
            ] {
                bus.text_written = false;
                assert!(bus.write_inline(addr, Size::Long, 0xdead_beef));
                assert_eq!(bus.text_written, expected);
            }
        }
    }

    #[test]
    fn program_fetch_preserves_endianness_waits_and_fallbacks() {
        let storage = [0x1234u16.to_be(), 0x5678u16.to_be(), 0];
        let bytes: &[u8] = bytemuck::cast_slice(&storage);
        for rom in [&bytes[..4], &bytes[1..5], &bytes[..3]] {
            let mut pins = Pins::default();
            let mut ram = [0xab, 0xcd];
            let mut io = Io;
            let mut bus = Bus68k::new(0xffff, &mut pins, &mut io)
                .rom(0, rom, 3)
                .ram(0x100, &mut ram, 1);
            let fc = FunctionCode(6);
            let expected = u32::from(u16::from_be_bytes([rom[0], rom[1]]));
            assert_eq!(
                bus.fetch_word(0, fc).expect("infallible machine bus"),
                expected
            );
            assert_eq!(
                bus.fetch_word(0x10000, fc).expect("infallible machine bus"),
                expected
            );
            assert_eq!(
                bus.fetch_word(0x100, fc).expect("infallible machine bus"),
                0xabcd
            );
            assert_eq!(
                bus.fetch_word(0x200, fc).expect("infallible machine bus"),
                0xfeed
            );
            assert_eq!(bus.pins.waits, 7);
        }
    }
}
