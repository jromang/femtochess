//! H8S/2000 in advanced mode, with the H8S/2312 memory and peripheral map.
//! Instruction formats and clock model follow MAME's H8 core (Olivier
//! Galibert and hap, BSD-3-Clause). A fetch or data word costs one system clock.
//! Board wait states are not modelled. Unsupported opcodes stop the CPU.

use super::Halt;
use super::h8_flags::{C, H, I, N, V, Z};
use Width::{Byte, Long, Word};
#[cfg(feature = "h8-jit-check")]
pub use jit::check_opcodes;
use peripherals::Devices;
use std::sync::Arc;

mod exec;

mod alu;
#[cfg(feature = "h8-jit")]
mod jit;
mod peripherals;
#[cfg(test)]
mod tests;

const MASK: u32 = 0xff_ffff;
pub(super) const INTERNAL: u32 = 0xffdc00;
const IO: u32 = 0xfffe00;
const EXTERNAL: u32 = 0x400000;

/// Pin names use the data-register offset, e.g. P1 = 0, PF = 14.
/// Called only for I/O, with time in system clocks.
pub trait Board {
    fn pins(&self, _now: u64, _port: u8) -> u8 {
        0xff
    }

    fn drive(&mut self, _now: u64, _port: u8, _data: u8, _mask: u8) {}
    fn serial(&mut self, _now: u64, _channel: u8, _byte: u8) {}
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Width {
    Byte,
    Word,
    Long,
}
impl Width {
    pub(super) fn bits(self) -> u32 {
        8 << (self as u32)
    }

    fn mask(self) -> u32 {
        u32::MAX >> (32 - self.bits())
    }

    fn signed(self, x: u32) -> i32 {
        let n = 32 - self.bits();
        (x << n) as i32 >> n
    }
}

/// The CPU and RAM of the ROM-less part. Snapshots share the immutable
/// program. Stack pointers and arithmetic stay 32-bit until a bus access.
#[derive(Clone)]
pub struct Cpu {
    er: [u32; 8],
    pc: u32,
    ccr: u8,
    exr: u8,
    rom: Arc<[u16]>,
    #[cfg(feature = "h8-jit")]
    native: crate::rv32::RomCache,
    external: Box<[u8]>,
    internal: Box<[u8]>,
    devices: Devices,
    sleeping: bool,
    defer: bool,
    // Rebase at each slice so the inner dispatch loop only needs 32-bit
    // elapsed time and the next device or cancellation deadline on RV32.
    base: u64,
    elapsed: u32,
    next: u32,
}

impl std::fmt::Debug for Cpu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cpu")
            .field("pc", &self.pc)
            .field("er", &self.er)
            .field("ccr", &self.ccr)
            .field("exr", &self.exr)
            .field("clocks", &self.now())
            .finish_non_exhaustive()
    }
}

impl Cpu {
    /// Program bytes in CPU order. The Novag boards have 256 KiB of
    /// external SRAM at 0x400000, cleared on cold start.
    pub fn new(rom: &[u8]) -> Self {
        Self::from_words(rom, u16::from_be_bytes)
    }

    /// MAME ROM_LOAD16_WORD_SWAP archives store each word low byte first.
    pub(crate) fn word_swapped(rom: &[u8]) -> Self {
        Self::from_words(rom, u16::from_le_bytes)
    }

    fn from_words(rom: &[u8], decode: fn([u8; 2]) -> u16) -> Self {
        let rom: Arc<[u16]> = rom
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(decode)
            .collect::<Vec<_>>()
            .into();
        let pc = rom
            .get(..2)
            .map_or(0, |v| (u32::from(v[0]) << 16 | u32::from(v[1])) & MASK);
        Self {
            er: [0; 8],
            pc,
            ccr: I,
            exr: 0x7f,
            rom,
            #[cfg(feature = "h8-jit")]
            native: Default::default(),
            external: vec![0; 0x40000].into_boxed_slice(),
            internal: vec![0; 8192].into_boxed_slice(),
            devices: Devices::new(),
            sleeping: false,
            defer: false,
            base: 0,
            elapsed: 0,
            next: 0,
        }
    }

    pub fn pc(&self) -> u32 {
        self.pc
    }

    pub fn now(&self) -> u64 {
        self.base + u64::from(self.elapsed)
    }

    // The high index bit selects RnL for bytes and En for words.
    // Longword operands always select the whole ERn register.
    #[inline(always)]
    fn reg(&self, w: Width, n: u8) -> u32 {
        let v = self.er[(n & 7) as usize];
        match w {
            Byte => (v >> ((!n) & 8)) & 255,
            Word => (v >> ((n & 8) * 2)) & 65535,
            Long => v,
        }
    }

    #[inline(always)]
    fn put(&mut self, w: Width, n: u8, v: u32) {
        let r = &mut self.er[(n & 7) as usize];
        let shift = match w {
            Byte => (!n) & 8,
            Word => (n & 8) * 2,
            Long => {
                *r = v;
                return;
            }
        };
        *r = (*r & !(w.mask() << shift)) | ((v & w.mask()) << shift);
    }

    #[inline(always)]
    fn fetch(&mut self, b: &mut impl Board) -> u16 {
        let addr = self.pc;
        self.pc = (addr + 2) & MASK;
        if let Some(&v) = self.rom.get((addr >> 1) as usize) {
            v
        } else {
            self.read(b, addr, Word) as u16
        }
    }

    fn immediate(&mut self, b: &mut impl Board, long: bool) -> u32 {
        let hi = u32::from(self.fetch(b));
        if long {
            hi << 16 | u32::from(self.fetch(b))
        } else {
            hi
        }
    }

    #[inline(always)]
    fn read(&mut self, b: &mut impl Board, address: u32, w: Width) -> u32 {
        let a = address & MASK;
        if w == Long {
            let a = a & !1;
            return self.read_bus(b, a, Word) << 16 | self.read_bus(b, (a + 2) & MASK, Word);
        }
        self.read_bus(b, a, w)
    }

    // A longword is two 16-bit cycles, each with its own address decode.
    #[inline]
    fn read_bus(&mut self, b: &mut impl Board, a: u32, w: Width) -> u32 {
        if let Some(&v) = self.rom.get((a >> 1) as usize) {
            return if w == Word {
                v.into()
            } else {
                u32::from(v >> ((!a & 1) * 8)) & 255
            };
        }
        let ext = a.wrapping_sub(EXTERNAL) as usize;
        let int = a.wrapping_sub(INTERNAL) as usize;
        let (ram, i) = if ext < self.external.len() {
            (&self.external, ext)
        } else if int < self.internal.len() && self.devices.ram_enabled() {
            (&self.internal, int)
        } else if a >= IO {
            let i = (a - IO) as usize;
            if w == Byte {
                return self.devices.read(b, self.now(), i).into();
            }
            let now = self.now();
            return u32::from(self.devices.read(b, now, i & !1)) << 8
                | u32::from(self.devices.read(b, now, i | 1));
        } else {
            return w.mask();
        };
        if w == Byte {
            u32::from(ram[i])
        } else {
            u32::from(ram[i & !1]) << 8 | u32::from(ram[i | 1])
        }
    }

    #[inline]
    fn write(&mut self, b: &mut impl Board, address: u32, w: Width, v: u32) {
        let a = address & MASK;
        if w == Long {
            let a = a & !1;
            self.write_bus(b, a, Word, v >> 16);
            self.write_bus(b, (a + 2) & MASK, Word, v);
        } else {
            self.write_bus(b, a, w, v);
        }
    }

    #[inline]
    fn write_bus(&mut self, b: &mut impl Board, a: u32, w: Width, v: u32) {
        let ext = a.wrapping_sub(EXTERNAL) as usize;
        let int = a.wrapping_sub(INTERNAL) as usize;
        let (ram, i) = if ext < self.external.len() {
            (&mut self.external, ext)
        } else if int < self.internal.len() && self.devices.ram_enabled() {
            (&mut self.internal, int)
        } else {
            if a >= IO {
                let i = (a - IO) as usize;
                let now = self.now();
                if w == Byte {
                    self.devices.write(b, now, i, v as u8);
                } else {
                    self.devices.write(b, now, i & !1, (v >> 8) as u8);
                    self.devices.write(b, now, i | 1, v as u8);
                }
                self.next = self.elapsed;
            }
            return;
        };
        if w == Byte {
            ram[i] = v as u8;
        } else {
            ram[i & !1] = (v >> 8) as u8;
            ram[i | 1] = v as u8;
        }
    }

    fn push(&mut self, b: &mut impl Board, v: u32) {
        self.er[7] = self.er[7].wrapping_sub(4);
        self.write(b, self.er[7], Long, v);
    }

    fn pop(&mut self, b: &mut impl Board) -> u32 {
        let v = self.read(b, self.er[7], Long);
        self.er[7] = self.er[7].wrapping_add(4);
        v
    }

    fn exception(&mut self, b: &mut impl Board, vector: u8) {
        self.sleeping = false;
        self.push(b, self.pc | (u32::from(self.ccr) << 24));
        if self.devices.extended() {
            self.er[7] = self.er[7].wrapping_sub(2);
            self.write(b, self.er[7], Word, u32::from(self.exr) << 8);
            if (8..=11).contains(&vector) {
                self.ccr |= I;
                self.exr &= 0x7f;
            } else {
                self.exr = 0x78 | self.devices.priority(vector);
            }
        } else {
            self.ccr |= I;
        }
        self.pc = self.read(b, u32::from(vector) * 4, Long) & MASK;
    }

    /// Deliver a completed byte on SCI0 or SCI1 at the current boundary.
    /// The sender controls frame timing. Disabled receivers discard input.
    pub fn receive(&mut self, channel: u8, byte: u8) {
        self.devices.receive(channel.into(), byte);
    }

    /// Latch a non-maskable edge (the Star Diamond power switch).
    pub fn nmi(&mut self) {
        self.devices.nmi = true;
    }

    /// Run to the next instruction boundary at or past the requested time.
    pub fn run(
        &mut self,
        b: &mut impl Board,
        clocks: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let end = self.now().saturating_add(clocks);
        #[cfg(feature = "h8-jit")]
        let native = jit::get(self);
        while self.now() < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            self.base = self.now();
            self.elapsed = 0;
            let limit = (end - self.base).min(32768) as u32;
            while self.elapsed < limit {
                let now = self.now();
                self.next = limit.min(self.elapsed + self.devices.sync(now));
                if self.defer {
                    self.defer = false;
                    self.next = self.elapsed + 1;
                } else if let Some(vector) = self.devices.interrupt(self.ccr, self.exr) {
                    self.exception(b, vector);
                    self.elapsed += 8;
                    continue;
                }
                if self.sleeping {
                    self.elapsed = self.next;
                    continue;
                }
                while self.elapsed < self.next {
                    #[cfg(feature = "h8-jit")]
                    if let Some(code) = native.as_deref()
                        && self.pc < crate::cpu::h8_jit::TEXT as u32
                        && self.devices.ram_enabled()
                        // Adjacent port accesses (LCD clock/data) and RTE
                        // never need an empty trip through the native frame.
                        && !matches!(self.rom[self.pc as usize/2]>>8, 0x20..=0x3f | 0x56 | 0x7e | 0x7f)
                    {
                        jit::enter(self, code);
                        if self.elapsed >= self.next {
                            break;
                        }
                    }
                    self.elapsed += self.step(b)?;
                }
            }
        }
        Ok(())
    }

    fn status(&mut self, ext: bool, op: u8, v: u8) {
        let r = if ext { &mut self.exr } else { &mut self.ccr };
        *r = match op {
            4 => *r | v,
            5 => *r ^ v,
            6 => *r & v,
            _ => v,
        };
        if ext {
            *r |= 0x78;
        }
        self.defer = true;
        self.next = self.elapsed;
    }
}
