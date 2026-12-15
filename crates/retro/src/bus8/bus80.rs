//! The one bus of all the Z80 and 8080 machines. A core is built for each type of bus it drives
//! (its instructions' code generic over it), so every machine drives the same type, [`Bus80`]:
//! its memory map is data ([`Map`]), its I/O code behind a call ([`Io80`]).
//!
//! The ROM and the RAM are read and written inline through the map; the I/O pages, the I/O
//! ports, the interrupt acknowledge and RETI go to the machine's code, out of line, which is
//! told the cycle count of the instruction under way ([`Pins80`]). The machine's code also
//! answers the run loop between its slices: the looks at its LEDs, the changes its board makes
//! by itself, its interrupt requests.
//!
//! This file needs only `core`, the map and the cores: the RISC-V bench builds it as it is.

use super::map::{Map, Memory};
use crate::cpu::{i8080, z80};

/// What a machine's run loop, its I/O and the bus share on every step.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pins80 {
    /// The cycle count the slice started at.
    pub(crate) start: u64,
    /// The cycles run in the slice before the instruction under way.
    pub(crate) elapsed: u32,
    /// The I/O holds the CPU after the instruction under way (a machine's own run loop looks).
    pub(crate) stall: bool,
}

impl Pins80 {
    /// The cycle count of the instruction under way.
    #[inline]
    pub(crate) fn now(&self) -> u64 {
        self.start + u64::from(self.elapsed)
    }
}

/// A machine's I/O: the accesses its memories do not answer, its ports, its interrupts, and
/// what the run loop asks of its board between slices.
pub(crate) trait Io80 {
    /// A read of `a`, which the map leaves to the I/O (`memory` for a decoding the map cannot
    /// tell: two memories answering together). Nothing drives the bus: 0xff.
    fn read(&mut self, memory: &mut Memory<'_>, pins: &mut Pins80, a: u16) -> u8 {
        let _ = (memory, pins, a);
        0xff
    }

    /// A write of `a`, which the map leaves to the I/O.
    fn write(&mut self, memory: &mut Memory<'_>, pins: &mut Pins80, a: u16, value: u8) {
        let _ = (memory, pins, a, value);
    }

    /// Reads an I/O port ([`z80::Bus::input`]).
    fn input(&mut self, pins: &mut Pins80, port: u16) -> u8 {
        let _ = (pins, port);
        0xff
    }

    /// Writes an I/O port ([`z80::Bus::output`]).
    fn output(&mut self, pins: &mut Pins80, port: u16, value: u8) {
        let _ = (pins, port, value);
    }

    /// The interrupt acknowledge cycle ([`z80::Bus::interrupt_ack`]).
    fn interrupt_ack(&mut self) -> u8 {
        0xff
    }

    /// RETI ran ([`z80::Bus::reti`]).
    fn reti(&mut self) {}

    /// A look at the LEDs and displays.
    fn sample(&mut self);

    /// When the board next changes by itself (a pressed square let go); `u64::MAX` if never.
    fn next_event(&self) -> u64 {
        u64::MAX
    }

    /// The change due at `now`.
    fn service(&mut self, now: u64) {
        let _ = now;
    }

    /// An edge of the machine's periodic signal, for a board it drives.
    fn signal(&mut self, high: bool) {
        let _ = high;
    }

    /// A request of the board's devices for an interrupt, looked at the end of each slice:
    /// `Some(true)` asserts INT until the CPU acknowledges it, `Some(false)` withdraws it.
    fn take_int(&mut self) -> Option<bool> {
        None
    }
}

/// The bus a Z80 or 8080 machine's CPU drives, for the time of a run: its memories and its I/O.
pub(crate) struct Bus80<'a> {
    memory: Memory<'a>,
    pub(crate) pins: &'a mut Pins80,
    pub(crate) io: &'a mut dyn Io80,
}

impl<'a> Bus80<'a> {
    pub(crate) fn new(
        map: &'a Map,
        rom: &'a [u8],
        ram: &'a mut [u8],
        pins: &'a mut Pins80,
        io: &'a mut dyn Io80,
    ) -> Self {
        Bus80 {
            memory: Memory::new(map, rom, ram),
            pins,
            io,
        }
    }

    #[inline(always)]
    fn read(&mut self, a: u16) -> u8 {
        match self.memory.read(a) {
            Some(b) => b,
            None => self.read_io(a),
        }
    }

    #[inline(always)]
    fn write(&mut self, a: u16, value: u8) {
        if !self.memory.write(a, value) {
            self.write_io(a, value);
        }
    }

    #[cold]
    #[inline(never)]
    fn read_io(&mut self, a: u16) -> u8 {
        self.io.read(&mut self.memory, self.pins, a)
    }

    #[cold]
    #[inline(never)]
    fn write_io(&mut self, a: u16, value: u8) {
        self.io.write(&mut self.memory, self.pins, a, value);
    }
}

impl z80::Bus for Bus80<'_> {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        Bus80::read(self, address)
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        Bus80::write(self, address, value);
    }

    fn input(&mut self, port: u16) -> u8 {
        self.io.input(self.pins, port)
    }

    fn output(&mut self, port: u16, value: u8) {
        self.io.output(self.pins, port, value);
    }

    fn interrupt_ack(&mut self) -> u8 {
        self.io.interrupt_ack()
    }

    fn reti(&mut self) {
        self.io.reti();
    }
}

impl i8080::Bus for Bus80<'_> {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        Bus80::read(self, address)
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        Bus80::write(self, address, value);
    }

    fn input(&mut self, port: u16) -> u8 {
        self.io.input(self.pins, port)
    }

    fn output(&mut self, port: u16, value: u8) {
        self.io.output(self.pins, port, value);
    }

    fn interrupt_ack(&mut self) -> u8 {
        self.io.interrupt_ack()
    }
}
