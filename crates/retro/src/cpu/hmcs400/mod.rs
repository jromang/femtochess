//! Hitachi HMCS404 and HMCS414, following MAME's devices/cpu/hmcs400
//! (BSD-3-Clause, copyright hap). The PC counts linearly, one cycle per
//! eight oscillator clocks. INT0 and INT1 are tied high on these boards.
//! Serial transfers are unsupported. Clones share only the program ROM.

use super::Halt;
use super::hmcs40::{ROM_WORDS, rom_image};
use peripherals::Timers;
use std::sync::Arc;

mod exec;
mod peripherals;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Hd614042,
    Hd614140,
}

/// Pin levels and the cycle at which the CPU drives them.
pub(crate) trait Bus {
    fn read_d(&self) -> u16;
    fn read_r(&self, port: u8) -> u8;
    fn write_d(&mut self, now: u64, pins: u16);
    fn write_r(&mut self, now: u64, port: u8, pins: u8);
}

#[derive(Clone, Debug)]
pub(crate) struct Cpu {
    rom: Arc<[u16; ROM_WORDS]>,
    ram: [u8; 192],
    ram_end: u16,
    stack: [u8; 64],
    sp: u8,
    pc: u16,
    a: u8,
    b: u8,
    w: u8,
    x: u8,
    y: u8,
    spx: u8,
    spy: u8,
    st: bool,
    carry: bool,
    r: [u8; 11],
    d: u16,
    pmr: u8,
    // Two bits per R port, low bit for input and high bit for output.
    directions: u32,
    flags: u16,
    irq_mask: u16,
    timers: Timers,
    standby: bool,
    stopped: bool,
    now: u64,
}

impl Cpu {
    /// Power on with a 4096-word program in little-endian 16-bit slots.
    pub(crate) fn new(part: Part, image: &[u8], bus: &mut impl Bus) -> Option<Self> {
        if image.len() != 2 * ROM_WORDS {
            return None;
        }
        let (ram_end, irq_mask, directions) = match part {
            Part::Hd614042 => (0xe0, 0x33ff, 0x16affe),
            Part::Hd614140 => (0x80, 0x033f, 0x16affe & !0xffc00),
        };
        let r = [0, 0, 0, 15, 15, 15, 15, 15, 15, 15, 0];
        bus.write_d(0, 15);
        for (port, pins) in r.iter().enumerate() {
            if directions >> (2 * port) & 2 != 0 {
                bus.write_r(0, port as u8, *pins);
            }
        }
        Some(Self {
            rom: rom_image(image),
            ram: [0; 192],
            ram_end,
            stack: [0; 64],
            sp: 63,
            pc: 0,
            a: 0,
            b: 0,
            w: 0,
            x: 0,
            y: 0,
            spx: 0,
            spy: 0,
            st: true,
            carry: false,
            r,
            d: 15,
            pmr: 0,
            directions,
            flags: 0xaaa8,
            irq_mask,
            timers: Timers {
                phase: 0,
                div: [1024; 2],
                count: [0; 2],
                reload: false,
                load: 0,
                low: 0,
            },
            standby: false,
            stopped: false,
            now: 0,
        })
    }

    pub(crate) fn cycles(&self) -> u64 {
        self.now
    }

    #[inline]
    fn cycle(&mut self) {
        self.now += 1;
        self.timers.tick(&mut self.flags);
    }

    fn fetch(&mut self) -> u16 {
        let op = self.rom.get(usize::from(self.pc)).copied().unwrap_or(0x3ff);
        self.pc = (self.pc + 1) & 0x3fff;
        self.cycle();
        op & 0x3ff
    }

    // Stack addresses $3c0..$3ff are also accessible through W:X:Y.
    fn push(&mut self) {
        let mut frame = (!self.pc << 1 & 0x7f00)
            | (!self.pc & 0x7f)
            | (u16::from(self.carry) << 7)
            | (u16::from(self.st) << 15);
        for _ in 0..4 {
            self.stack[usize::from(self.sp)] = frame as u8 & 15;
            self.sp = self.sp.wrapping_sub(1) & 63;
            frame >>= 4;
        }
    }
    fn ret(&mut self, interrupt: bool) {
        self.cycle();
        self.cycle();
        let mut frame = 0u16;
        for _ in 0..4 {
            self.sp = (self.sp + 1) & 63;
            frame = frame << 4 | u16::from(self.stack[usize::from(self.sp)]);
        }
        self.pc = (!frame & 0x7f00) >> 1 | (!frame & 0x7f);
        if interrupt {
            self.carry = frame & 0x80 != 0;
            self.st = frame & 0x8000 != 0;
            self.flags |= 1;
        }
    }

    #[inline]
    fn interrupts(&mut self) {
        // Request and inhibit alternate. The lowest unmasked request wins.
        let pairs = (self.flags & self.irq_mask) >> 2;
        let pending = pairs & !(pairs >> 1) & 0x1555;
        if pending != 0 {
            self.standby = false;
            if self.flags & 1 != 0 {
                self.cycle();
                self.cycle();
                self.push();
                self.flags &= !1;
                self.pc = 2 + pending.trailing_zeros() as u16;
            }
        }
    }

    fn read(&mut self, addr: u16) -> u8 {
        match addr {
            10 => self.timers.low,
            11 => {
                self.timers.low = self.timers.count[1] & 15;
                self.timers.count[1] >> 4
            }
            0x20.. if addr < self.ram_end => self.ram[usize::from(addr - 0x20)],
            0x3c0..=0x3ff => self.stack[usize::from(addr & 63)],
            _ => 15,
        }
    }

    fn write(&mut self, bus: &mut impl Bus, addr: u16, value: u8) {
        match addr {
            4 if self.pmr != value & 12 => {
                self.pmr = value & 12;
                self.write_r(bus, 3, self.r[3]);
            }
            8 if self.irq_mask & 0x40 != 0 => self.timers.mode(0, value),
            9 => self.timers.mode(1, value),
            10 => self.timers.load = (self.timers.load & 0xf0) | value,
            11 => {
                self.timers.load = (self.timers.load & 15) | (value << 4);
                self.timers.count[1] = self.timers.load;
            }
            0x20.. if addr < self.ram_end => self.ram[usize::from(addr - 0x20)] = value,
            0x3c0..=0x3ff => self.stack[usize::from(addr & 63)] = value,
            _ => (),
        }
    }
}

impl<B: Bus> super::Cpu<B> for Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> Result<u32, Halt> {
        Cpu::step(self, bus)
    }
}

#[cfg(test)]
mod tests;
