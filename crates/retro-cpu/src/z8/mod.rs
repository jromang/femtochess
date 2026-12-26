//! Z8601 execution for the Fidelity MSC. The board uses the internal stack,
//! program ROM, ports and internal timers (IRQ4/5). No external data RAM,
//! serial device or external interrupt sources are connected here.
//! References: Zilog Z8 CPU User Manual UM0016 and MAME src/devices/cpu/z8
//! (Curt Coder, AJR, BSD-3-Clause). Instruction times are CPU cycles. The
//! oscillator runs twice as fast.

use super::Halt;

mod exec;

pub trait Bus {
    fn program(&self, address: u16) -> u8;
    fn read_sensors(&self) -> u8;
    fn output(&mut self, port: u8, value: u8);
}

const C: u8 = 128;
const Z: u8 = 64;
const S: u8 = 32;
const V: u8 = 16;
const D: u8 = 8;
const H: u8 = 4;
const TMR: usize = 0xf1;
const T0: usize = 0xf4;
const PRE: usize = 0xf5;
const IRQ: usize = 0xfa;
const IMR: usize = 0xfb;
const FLAGS: usize = 0xfc;
const RP: usize = 0xfd;
const SP: usize = 0xff;

#[derive(Clone)]
pub struct Cpu {
    pc: u16,
    r: [u8; 256],
    clocks: u64,
    timer: [u32; 2],
    initialized: bool,
}

debug_of! { [impl std::fmt::Debug for Cpu] "Cpu", pc, clocks }

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    pub fn new() -> Self {
        let mut r = [0; 256];
        r[3] = 0xf0;
        r[0xf6] = 0xff;
        r[0xf8] = 0x4d;
        Self {
            pc: 12,
            r,
            clocks: 0,
            timer: [0; 2],
            initialized: false,
        }
    }
    pub fn cycles(&self) -> u64 {
        self.clocks
    }

    // T0 and T1 have a divide-by-four stage, a 6-bit prescaler
    // and an 8-bit down counter. A zero load denotes the full range.
    fn divider(&self, t: usize) -> u32 {
        let p = self.r[PRE - 2 * t] >> 2;
        if p == 0 { 256 } else { 4 * u32::from(p) }
    }
    fn period(&self, t: usize) -> u32 {
        self.divider(t) * (1 + u32::from(self.r[T0 - 2 * t].wrapping_sub(1)))
    }
    fn advance(&mut self, n: u32) {
        self.clocks += u64::from(n) * 2;
        for t in 0..2 {
            let enable = 2 << (2 * t);
            if self.r[TMR] & enable == 0 || (t == 1 && self.r[PRE - 2] & 2 == 0) {
                continue;
            }
            if self.timer[t] > n {
                self.timer[t] -= n;
                continue;
            }
            if self.initialized {
                self.r[IRQ] |= 0x10 << t;
            }
            if self.r[PRE - 2 * t] & 1 != 0 {
                let period = self.period(t);
                self.timer[t] = period - (n - self.timer[t]) % period;
            } else {
                self.timer[t] = 0;
                self.r[TMR] &= !enable;
            }
        }
    }

    #[inline]
    fn read(&self, b: &mut impl Bus, i: u8) -> u8 {
        match i {
            0 => b.read_sensors() | 15,
            1 => 0xff,
            2 => self.r[2] | self.r[0xf6],
            3 => (self.r[3] & 0xf0) | (b.read_sensors() & 15),
            0x80..=0xf0 | 0xf3 | 0xf5..=0xf9 => 0xff,
            0xf4 => self.timer[0].div_ceil(self.divider(0)) as u8,
            0xf2 => self.timer[1].div_ceil(self.divider(1)) as u8,
            _ => self.r[i as usize],
        }
    }

    #[inline]
    fn write(&mut self, b: &mut impl Bus, i: u8, v: u8) {
        match i {
            0x80..=0xf0 => return,
            2 => b.output(2, v | self.r[0xf6]),
            3 => b.output(3, v & 0xf0),
            0xf1 => {
                if v & 1 != 0 {
                    self.timer[0] = self.period(0);
                }
                if v & 4 != 0 {
                    self.timer[1] = self.period(1);
                }
                self.r[TMR] = v & !5;
                return;
            }
            0xfa if !self.initialized => return,
            _ => {}
        }
        self.r[i as usize] = v;
    }

    #[inline]
    fn reg(&self, i: u8) -> u8 {
        (self.r[RP] & 0xf0) | (i & 15)
    }
    #[inline]
    fn direct(&self, i: u8) -> u8 {
        if i >> 4 == 14 { self.reg(i) } else { i }
    }
    #[inline]
    fn fetch(&mut self, b: &impl Bus) -> u8 {
        let v = b.program(self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }
    fn word(&mut self, b: &impl Bus) -> u16 {
        u16::from_be_bytes([self.fetch(b), self.fetch(b)])
    }
    fn pair(&self, b: &mut impl Bus, i: u8) -> u16 {
        u16::from_be_bytes([self.read(b, i), self.read(b, i.wrapping_add(1))])
    }
    fn set_pair(&mut self, b: &mut impl Bus, i: u8, w: u16) {
        let [h, l] = w.to_be_bytes();
        self.write(b, i, h);
        self.write(b, i.wrapping_add(1), l);
    }
    fn push(&mut self, b: &mut impl Bus, v: u8) {
        self.r[SP] = self.r[SP].wrapping_sub(1);
        self.write(b, self.r[SP], v);
    }
    fn push_pc(&mut self, b: &mut impl Bus) {
        let [h, l] = self.pc.to_be_bytes();
        self.push(b, l);
        self.push(b, h);
    }
    fn pop(&mut self, b: &mut impl Bus) -> u8 {
        let v = self.read(b, self.r[SP]);
        self.r[SP] = self.r[SP].wrapping_add(1);
        v
    }

    /// One instruction or IRQ entry: its CPU cycles. Reserved opcodes stop the machine.
    pub fn step(&mut self, b: &mut impl Bus) -> Result<u32, Halt> {
        let pending = self.r[IMR] & self.r[IRQ] & 0x30;
        let n = if self.r[IMR] & 0x80 != 0 && pending != 0 {
            let vector = if pending & 0x10 != 0 { 8 } else { 10 };
            self.r[IMR] &= 0x7f;
            self.r[IRQ] &= !(1 << (vector / 2));
            self.push_pc(b);
            self.push(b, self.r[FLAGS]);
            self.pc = u16::from_be_bytes([b.program(vector), b.program(vector + 1)]);
            27
        } else {
            let op = self.fetch(b);
            self.execute(b, op)
        };
        self.advance(n);
        if n == 0 { Err(Halt::Crashed) } else { Ok(n) }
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
