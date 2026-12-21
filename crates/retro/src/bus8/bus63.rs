//! The one bus of all the HD6301 machines. The core is built for each type of bus it drives
//! (its step is inlined in the run loop), so every machine drives the same type, [`Bus63`]:
//! its memory map is data ([`Map`]), its I/O code behind a call ([`Io63`]).
//!
//! The chip answers its own registers and RAM; the bus sees the rest. The ROM and the RAM are
//! read and written inline through the map; the I/O pages and the ports go to the machine's
//! code, out of line. The machine's code is told the cycle count of the instruction that makes
//! the access ([`Pins63`]), so the LEDs' on-times and a serial line's bits are timed to the
//! cycle.
//!
//! This file needs only `core`, the map and the core: the RISC-V bench builds it as it is.

use super::map::{Map, Memory};
use crate::cpu::hd6301::{Bus, Cpu};

/// What a machine's run loop and the bus share on every step.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pins63 {
    /// The E cycle count the slice started at.
    pub(crate) start: u64,
    /// The cycles run in the slice before the instruction under way.
    pub(crate) elapsed: u32,
}

impl Pins63 {
    /// The E cycle count of the instruction under way.
    #[inline]
    pub(crate) fn now(&self) -> u64 {
        self.start + u64::from(self.elapsed)
    }
}

/// A machine's I/O: the accesses its memories do not answer, its ports, and the changes its
/// board makes by itself. `now` is the E cycle count of the instruction making the access.
pub(crate) trait Io63 {
    /// A read of `a`, which the map leaves to the I/O.
    fn read(&mut self, now: u64, a: u16) -> u8 {
        let _ = (now, a);
        0
    }

    /// A write of `a`, which the map leaves to the I/O.
    fn write(&mut self, now: u64, a: u16, value: u8) {
        let _ = (now, a, value);
    }

    /// The pins of `port` (1 to 7) as the machine drives them ([`Bus::port_read`]).
    fn port_read(&mut self, now: u64, port: u8) -> u8 {
        let _ = (now, port);
        0xff
    }

    /// The CPU has written `port` or its direction ([`Bus::port_write`]).
    fn port_write(&mut self, now: u64, port: u8, value: u8) {
        let _ = (now, port, value);
    }

    /// When the board next changes by itself (a pressed square let go, a serial bit);
    /// `u64::MAX` if never.
    fn next_event(&self) -> u64 {
        u64::MAX
    }

    /// The change due at `now`; the board may drive the CPU's input lines.
    fn service(&mut self, cpu: &mut Cpu, now: u64) {
        let _ = (cpu, now);
    }
}

/// The bus an HD6301 machine's CPU drives, for the time of a run: its memories and its I/O.
pub(crate) struct Bus63<'a> {
    memory: Memory<'a>,
    pub(crate) pins: &'a mut Pins63,
    pub(crate) io: &'a mut dyn Io63,
}

impl<'a> Bus63<'a> {
    pub(crate) fn new(
        map: &'a Map,
        rom: &'a [u8],
        ram: &'a mut [u8],
        pins: &'a mut Pins63,
        io: &'a mut dyn Io63,
    ) -> Self {
        Bus63 {
            memory: Memory::new(map, rom, ram),
            pins,
            io,
        }
    }

    pub(crate) fn rom_window(&self) -> (u32, &'a [u8]) {
        self.memory.rom_window()
    }

    // Keep the full page map out of each inlined instruction fetch.
    #[inline(never)]
    fn read_mapped(&mut self, address: u16) -> u8 {
        match self.memory.read(address) {
            Some(b) => b,
            None => self.read_io(address),
        }
    }

    #[cold]
    #[inline(never)]
    fn read_io(&mut self, a: u16) -> u8 {
        self.io.read(self.pins.now(), a)
    }

    #[cold]
    #[inline(never)]
    fn write_io(&mut self, a: u16, value: u8) {
        self.io.write(self.pins.now(), a, value);
    }
}

impl Bus for Bus63<'_> {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        let (base, code) = self.memory.rom_window();
        match code.get(u32::from(address).wrapping_sub(base) as usize) {
            Some(&byte) => byte,
            None => self.read_mapped(address),
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        if !self.memory.write(address, value) {
            self.write_io(address, value);
        }
    }

    fn port_read(&mut self, port: u8) -> u8 {
        self.io.port_read(self.pins.now(), port)
    }

    fn port_write(&mut self, port: u8, value: u8) {
        self.io.port_write(self.pins.now(), port, value);
    }
}
