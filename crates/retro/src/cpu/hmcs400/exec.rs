//! The HMCS400's instructions.

use super::{Bus, Cpu, Halt};

impl Cpu {
    // Interrupt controls accept bit accesses only. Testing a timer register
    // this way reads high and must not latch the counter.
    pub(super) fn test_bit(&mut self, addr: u16, bit: u8) -> bool {
        match addr {
            0..=3 => (self.flags | !self.irq_mask | 2) & (1 << (4 * addr + u16::from(bit))) != 0,
            4..=0x1f => true,
            _ => self.read(addr) & (1 << bit) != 0,
        }
    }

    pub(super) fn change_bit(&mut self, bus: &mut impl Bus, addr: u16, bit: u8, set: bool) {
        if addr < 4 {
            // Only single-bit writes are accepted. Request flags are clear-only.
            let mask = 1u16 << (4 * addr + u16::from(bit));
            if mask & self.irq_mask == 0 || (set && mask & 0x5556 != 0) {
                return;
            }
            if mask == 2 {
                self.sp = 63;
            }
            if set {
                self.flags |= mask;
            } else {
                self.flags &= !mask;
            }
        } else if addr >= 0x20 {
            let value = self.read(addr);
            self.write(
                bus,
                addr,
                if set {
                    value | (1 << bit)
                } else {
                    value & !(1 << bit)
                },
            );
        }
    }

    fn read_r(&self, bus: &impl Bus, port: u8) -> u8 {
        if self.directions >> (2 * port) & 1 == 0 {
            return 15;
        }
        let latch = self.r[usize::from(port)];
        let pins = bus.read_r(port);
        match port {
            3 => (pins & latch) | self.pmr,
            4..=9 => pins & latch,
            10 => pins & 3,
            _ => (pins | latch) & 15,
        }
    }

    pub(super) fn write_r(&mut self, bus: &mut impl Bus, port: u8, value: u8) {
        if self.directions >> (2 * port) & 2 != 0 {
            self.r[usize::from(port)] = value;
            bus.write_r(
                self.now,
                port,
                if port == 3 { value | self.pmr } else { value },
            );
        }
    }

    fn test_d(&mut self, bus: &impl Bus, bit: u8) {
        let pins = bus.read_d();
        self.st = (((pins & self.d) & 15) | ((pins | self.d) & !15)) & (1 << bit) != 0;
    }
    fn set_d(&mut self, bus: &mut impl Bus, bit: u8, set: bool) {
        if set {
            self.d |= 1 << bit;
        } else {
            self.d &= !(1 << bit);
        }
        bus.write_d(self.now, self.d);
    }

    fn exchange(&mut self, i: u8) {
        if i & 1 != 0 {
            std::mem::swap(&mut self.x, &mut self.spx);
        }
        if i & 2 != 0 {
            std::mem::swap(&mut self.y, &mut self.spy);
        }
    }
    fn increment_y(&mut self) {
        self.y = (self.y + 1) & 15;
        self.st = self.y != 0;
    }
    fn decrement_y(&mut self) {
        self.y = self.y.wrapping_sub(1) & 15;
        self.st = self.y != 15;
    }
    fn add(&mut self, value: u8) {
        let n = self.a + value;
        self.a = n & 15;
        self.st = n > 15;
    }
    fn table(&self, page: u8) -> u16 {
        u16::from(page) << 8 | u16::from(self.b) << 4 | u16::from(self.a)
    }

    fn pattern(&mut self, bus: &mut impl Bus, page: u8) {
        self.cycle();
        let word = self.rom[usize::from(self.table(page))];
        let (lo, hi) = (word as u8 & 15, (word >> 4) as u8 & 15);
        if word & 0x100 != 0 {
            self.a = lo;
            self.b = hi;
        }
        if word & 0x200 != 0 {
            self.write_r(bus, 1, lo);
            self.write_r(bus, 2, hi);
        }
    }
    /// Execute through the next instruction boundary. Return the cycles it took, or stop
    /// on a reserved instruction or unsupported peripheral operation.
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(crate) fn step(&mut self, bus: &mut impl Bus) -> Result<u32, Halt> {
        let start = self.now;
        if self.stopped {
            self.now += 1;
            return Ok(1);
        }
        self.interrupts();
        if self.standby {
            self.cycle();
            return Ok(1);
        }
        let op = self.fetch();
        let i = op as u8 & 15;
        let addr = match op {
            0x100..=0x13f | 0x150..=0x1af => self.fetch(),
            _ => u16::from(self.w) << 8 | u16::from(self.x) << 4 | u16::from(self.y),
        };
        match op {
            0x000..=0x003 => self.exchange(i),
            0x004 | 0x104 => self.st = self.a != self.read(addr),
            0x008 | 0x108 | 0x018 | 0x118 => {
                let with_carry = op & 16 != 0;
                let rhs = self.read(addr) + u8::from(with_carry && self.carry);
                self.add(rhs);
                if with_carry {
                    self.carry = self.st;
                }
            }
            0x00c | 0x10c => {
                self.a |= self.read(addr);
                self.st = self.a != 0;
            }
            0x010 | 0x011 => self.ret(op == 0x011),
            0x014 | 0x114 => self.st = self.a <= self.read(addr),
            0x01c | 0x11c => {
                self.a ^= self.read(addr);
                self.st = self.a != 0;
            }
            0x020..=0x02f | 0x120..=0x12f => self.st = i != self.read(addr),
            0x030..=0x03f | 0x130..=0x13f => self.st = i <= self.read(addr),
            0x040..=0x043 => {
                self.b = self.read(addr);
                self.exchange(i);
            }
            0x044 => self.st = self.b != self.read(addr),
            0x048 => self.a = self.b,
            0x04c => {
                self.b = (self.b + 1) & 15;
                self.st = self.b != 0;
            }
            0x050 | 0x051 | 0x0d0 | 0x0d1 => {
                self.write(bus, addr, self.a);
                self.exchange(i);
                if op & 0x80 == 0 {
                    self.increment_y();
                } else {
                    self.decrement_y();
                }
            }
            0x054 => {
                self.y += self.a;
                self.st = self.y > 15;
                self.y &= 15;
            }
            0x058 => self.a = self.spy,
            0x05c => self.increment_y(),
            0x060 => self.a = self.a.wrapping_neg() & 15,
            0x064 => self.set_d(bus, self.y, false),
            0x068 => self.a = self.spx,
            0x06f => self.st = self.carry,
            0x070..=0x07f => self.st = self.y != i,
            0x080..=0x083 | 0x180 => {
                let old = self.a;
                self.a = self.read(addr);
                self.write(bus, addr, old);
                self.exchange(i);
            }
            0x084..=0x08b | 0x184..=0x18b => self.change_bit(bus, addr, i & 3, i < 8),
            0x08c..=0x08f | 0x18c..=0x18f => self.st = self.test_bit(addr, i & 3),
            0x090..=0x093 | 0x190 => {
                self.a = self.read(addr);
                self.exchange(i);
            }
            0x094..=0x097 | 0x194 => {
                self.write(bus, addr, self.a);
                self.exchange(i);
            }
            0x098 | 0x198 => {
                let rhs = self.a + u8::from(!self.carry);
                let lhs = self.read(addr);
                self.a = lhs.wrapping_sub(rhs) & 15;
                self.carry = lhs >= rhs;
                self.st = self.carry;
            }
            0x09c | 0x19c => {
                self.a &= self.read(addr);
                self.st = self.a != 0;
            }
            0x0a0 => {
                let a = self.a;
                self.a = (a >> 1) | (u8::from(self.carry) << 3);
                self.carry = a & 1 != 0;
            }
            0x0a1 => {
                let a = self.a;
                self.a = ((a << 1) & 15) | u8::from(self.carry);
                self.carry = a & 8 != 0;
            }
            0x0a6 => {
                if self.carry || self.a > 9 {
                    self.a = (self.a + 6) & 15;
                    self.carry = true;
                }
            }
            0x0aa => {
                if !self.carry || self.a > 9 {
                    self.a = (self.a + 10) & 15;
                    self.carry = false;
                }
            }
            0x0af => self.a = self.y,
            0x0b0..=0x0bf => self.pc = self.table(i),
            0x0c0..=0x0c3 => {
                let old = self.b;
                self.b = self.read(addr);
                self.write(bus, addr, old);
                self.exchange(i);
            }
            0x0c4 => self.st = self.b <= self.read(addr),
            0x0c8 => self.b = self.a,
            0x0cf => {
                self.b = self.b.wrapping_sub(1) & 15;
                self.st = self.b != 15;
            }
            0x0d4 => {
                self.st = self.y >= self.a;
                self.y = self.y.wrapping_sub(self.a) & 15;
            }
            0x0d8 => self.y = self.a,
            0x0df => self.decrement_y(),
            0x0e0 => self.test_d(bus, self.y),
            0x0e4 => self.set_d(bus, self.y, true),
            0x0e8 => self.x = self.a,
            0x0ec => self.carry = false,
            0x0ef => self.carry = true,
            0x0f0..=0x0f3 => self.w = i,
            0x100 => self.a = self.w,
            0x110 => self.w = self.a & 3,
            0x140 => self.b ^= 15,
            0x144 => self.a |= self.b,
            0x14c => self.standby = true,
            0x14d => self.stopped = true,
            0x150..=0x17f => {
                if op < 0x160 || self.st {
                    if op & 0x3f0 == 0x160 {
                        self.push();
                    }
                    self.pc = u16::from(i) << 10 | addr;
                } else {
                    self.st = true;
                }
            }
            0x1a0..=0x1af => self.write(bus, addr, i),
            0x1b0..=0x1bf => self.pattern(bus, i),
            0x1c0..=0x1ff => {
                if self.st {
                    self.cycle();
                    self.push();
                    self.pc = op & 63;
                } else {
                    self.st = true;
                }
            }
            0x200..=0x20f => self.b = i,
            0x210..=0x21f => self.y = i,
            0x220..=0x22f => self.x = i,
            0x230..=0x23f => self.a = i,
            0x240..=0x24f => self.b = self.read_r(bus, i),
            0x250..=0x25f => self.a = self.read_r(bus, i),
            0x260..=0x26f => self.set_d(bus, i, false),
            0x270..=0x27f => self.a = self.ram[usize::from(i)],
            0x280..=0x28f => self.add(i),
            0x290..=0x29f => {
                self.write(bus, addr, i);
                self.increment_y();
            }
            0x2a0..=0x2af => self.test_d(bus, i),
            0x2b0..=0x2bf => self.st = self.a <= i,
            0x2c0..=0x2cf => self.write_r(bus, i, self.b),
            0x2d0..=0x2df => self.write_r(bus, i, self.a),
            0x2e0..=0x2ef => self.set_d(bus, i, true),
            0x2f0..=0x2ff => std::mem::swap(&mut self.a, &mut self.ram[usize::from(i)]),
            0x300..=0x3ff => {
                if self.st {
                    self.pc = (self.pc & 0x3f00) | (op & 255);
                } else {
                    self.st = true;
                }
            }
            _ => return Err(Halt::Crashed),
        }
        Ok((self.now - start) as u32)
    }
}
