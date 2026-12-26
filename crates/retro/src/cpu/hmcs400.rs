//! Hitachi HMCS404 and HMCS414, following MAME's devices/cpu/hmcs400
//! (BSD-3-Clause, copyright hap). The PC counts linearly, one cycle per
//! eight oscillator clocks. INT0 and INT1 are tied high on these boards.
//! Serial transfers are unsupported. Clones share only the program ROM.
use super::hmcs40::{ROM_WORDS, rom_image};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Hd614042,
    Hd614140,
}

/// Pin levels and the cycle at which the CPU drives them.
pub trait Bus {
    fn read_d(&self) -> u16;
    fn read_r(&self, port: u8) -> u8;
    fn write_d(&mut self, now: u64, pins: u16);
    fn write_r(&mut self, now: u64, port: u8, pins: u8);
}

#[derive(Clone, Debug)]
struct Timers {
    phase: u16,
    div: [u16; 2],
    count: [u8; 2],
    reload: bool,
    load: u8,
    low: u8,
}

impl Timers {
    fn mode(&mut self, timer: usize, value: u8) {
        const DIV: [[u16; 8]; 2] = [
            [1024, 512, 256, 64, 16, 4, 2, 1],
            [1024, 256, 64, 16, 4, 2, 1, 0],
        ];
        self.div[timer] = DIV[timer][usize::from(value & 7)];
        if timer == 1 {
            self.reload = value & 8 != 0;
        }
    }

    #[inline]
    fn tick(&mut self, flags: &mut u16) {
        let prev = self.phase;
        self.phase = (prev + 1) & 0x7ff;
        let rising = self.phase & !prev;
        if rising & (self.div[0] | self.div[1]) == 0 {
            return;
        }
        for i in 0..2 {
            if rising & self.div[i] != 0 {
                self.count[i] = self.count[i].wrapping_add(1);
                if self.count[i] == 0 {
                    *flags |= 1 << (6 + 2 * i);
                    if i == 1 && self.reload {
                        self.count[1] = self.load;
                    }
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Cpu {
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
    pub fn new(part: Part, image: &[u8], bus: &mut impl Bus) -> Option<Self> {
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

    pub fn cycles(&self) -> u64 {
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

    // Interrupt controls accept bit accesses only. Testing a timer register
    // this way reads high and must not latch the counter.
    fn test_bit(&mut self, addr: u16, bit: u8) -> bool {
        match addr {
            0..=3 => (self.flags | !self.irq_mask | 2) & (1 << (4 * addr + u16::from(bit))) != 0,
            4..=0x1f => true,
            _ => self.read(addr) & (1 << bit) != 0,
        }
    }

    fn change_bit(&mut self, bus: &mut impl Bus, addr: u16, bit: u8, set: bool) {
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

    fn write_r(&mut self, bus: &mut impl Bus, port: u8, value: u8) {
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
    /// Execute through the next instruction boundary. Return the opcode
    /// on a reserved instruction or unsupported peripheral operation.
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub fn step(&mut self, bus: &mut impl Bus) -> Result<(), u16> {
        if self.stopped {
            self.now += 1;
            return Ok(());
        }
        self.interrupts();
        if self.standby {
            self.cycle();
            return Ok(());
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
            _ => return Err(op),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;

    #[derive(Default)]
    struct Pins {
        r: [u8; 11],
        d: u16,
    }
    impl Bus for Pins {
        fn read_r(&self, port: u8) -> u8 {
            if port >= 3 { 15 } else { 0 }
        }
        fn read_d(&self) -> u16 {
            15
        }
        fn write_r(&mut self, _: u64, port: u8, pins: u8) {
            self.r[usize::from(port)] = pins;
        }
        fn write_d(&mut self, _: u64, pins: u16) {
            self.d = pins;
        }
    }

    fn program(part: Part, words: &[u16]) -> (Cpu, Pins) {
        let mut bus = Pins::default();
        let mut image: Vec<_> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        image.resize(ROM_WORDS * 2, 0);
        let cpu = Cpu::new(part, &image, &mut bus).expect("4K words");
        (cpu, bus)
    }
    fn run(cpu: &mut Cpu, bus: &mut Pins, n: usize) {
        for _ in 0..n {
            cpu.step(bus).expect("valid instruction");
        }
    }

    #[test]
    fn direct_and_indirect_nibbles_and_decimal_carry() {
        // X=2, Y=15, store 9 and increment Y, skip the branch on wrap.
        let (mut c, mut pins) = program(
            Part::Hd614042,
            &[
                0x222, 0x21f, 0x299, 0x3ff, 0x231, 0x108, 0x2f, 0x0a6, 0x198, 0x2f, 0x0aa,
            ],
        );
        run(&mut c, &mut pins, 4);
        assert_eq!((c.pc, c.y, c.read(0x2f), c.st), (4, 0, 9, true));
        run(&mut c, &mut pins, 3);
        assert_eq!((c.a, c.carry, c.cycles()), (0, true, 8));
        run(&mut c, &mut pins, 2);
        assert_eq!((c.a, c.carry, c.cycles()), (9, true, 11));
    }

    #[test]
    fn parts_have_different_ram_ports_and_timers() {
        for (part, ram, port, div) in [(Part::Hd614042, 7, 5, 1), (Part::Hd614140, 15, 0, 1024)] {
            let (mut c, mut pins) = program(part, &[0x1a7, 0x80, 0x235, 0x2d5, 0x1a7, 8]);
            run(&mut c, &mut pins, 4);
            assert_eq!((c.read(0x80), pins.r[5], c.timers.div[0]), (ram, port, div));
            assert_eq!(c.read(0xe0), 15);
        }
    }

    #[test]
    fn pattern_can_drive_both_registers_and_ports() {
        let (mut c, mut pins) = program(Part::Hd614140, &[0x233, 0x1b0, 0x14d, 0x3ba]);
        run(&mut c, &mut pins, 2);
        assert_eq!(
            (c.a, c.b, pins.r[1], pins.r[2], c.cycles()),
            (10, 11, 10, 11, 3)
        );
        run(&mut c, &mut pins, 3);
        assert_eq!((c.pc, c.timers.phase, c.cycles()), (3, 4, 6));
    }

    #[test]
    fn short_call_returns_across_a_page_and_stack_wraps() {
        let (mut c, mut pins) = program(Part::Hd614042, &[0x150, 0xff, 0x010]);
        Arc::make_mut(&mut c.rom)[0xff] = 0x1c2;
        c.sp = 1;
        run(&mut c, &mut pins, 2);
        assert_eq!((c.pc, c.sp, c.cycles()), (2, 61, 4));
        assert_eq!(c.read(0x3c1), 15);
        run(&mut c, &mut pins, 1);
        assert_eq!((c.pc, c.sp, c.cycles()), (0x100, 1, 7));
    }

    #[test]
    fn standby_wakes_on_overflow_and_rtni_restores_flags() {
        // B vector at word 8. Clear carry, acknowledge B then return.
        let (mut c, mut pins) = program(
            Part::Hd614140,
            &[0x14c, 0x231, 0, 0, 0, 0, 0, 0, 0x0ec, 0x188, 2, 0x011],
        );
        c.st = false;
        c.carry = true;
        c.change_bit(&mut pins, 0, 0, true);
        c.change_bit(&mut pins, 2, 1, false);
        c.change_bit(&mut pins, 2, 0, true);
        assert!(!c.test_bit(2, 0), "request is clear-only");
        c.write(&mut pins, 9, 14);
        c.write(&mut pins, 10, 14);
        c.write(&mut pins, 11, 15);
        run(&mut c, &mut pins, 3);
        assert!(c.standby && c.test_bit(2, 0));
        assert_eq!((c.pc, c.timers.count[1]), (1, 0xfe));
        c.write(&mut pins, 9, 7); // external counter, no further ticks
        run(&mut c, &mut pins, 1);
        assert_eq!((c.pc, c.sp, c.carry, c.flags & 1), (9, 59, false, 0));
        run(&mut c, &mut pins, 2);
        assert_eq!(
            (c.pc, c.sp, c.carry, c.st, c.flags & 0x101),
            (1, 63, true, false, 1)
        );
        assert_eq!(c.cycles(), 11);
    }

    #[test]
    fn timer_low_is_latched_only_by_a_full_high_read() {
        let (mut c, mut pins) = program(Part::Hd614042, &[]);
        c.write(&mut pins, 9, 6);
        c.write(&mut pins, 10, 15);
        c.write(&mut pins, 11, 3);
        assert!(c.test_bit(11, 3));
        assert_eq!(c.read(10), 0);
        assert_eq!(c.read(11), 3);
        c.cycle();
        assert_eq!(c.read(10), 15);
        assert_eq!((c.read(11), c.read(10)), (4, 0));
    }
}
