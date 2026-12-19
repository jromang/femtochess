//! Hitachi H8/300, original 16-bit address space. Instruction encodings, timings and
//! peripheral maps follow MAME's H8 core (Olivier Galibert and hap, BSD-3-Clause).
//! Time here is in system clocks, after the crystal divider on the 325 family.
use crate::follow::Halt;
use std::sync::Arc;

#[cfg(feature = "h8-jit")]
mod jit;
mod peripherals;
#[cfg(feature = "h8-jit-check")]
pub use jit::check_opcodes;

#[derive(Clone, Copy, Debug)]
pub enum Part {
    H8323,
    H8325,
    H83256,
    H83212,
    H83214,
    H83216,
}

/// Pins and external memory. Input pins float high. Port numbers start at one.
pub trait Board {
    /// Plain external RAM visible at 0x8000 until the next board access.
    /// CPU internal RAM and peripherals still take priority.
    #[cfg(feature = "h8-jit")]
    fn ram_window(&mut self) -> Option<&mut [u8; 32768]> {
        None
    }
    fn read_port(&mut self, _now: u64, _port: u8) -> u8 {
        0xff
    }
    fn write_port(&mut self, _now: u64, _port: u8, _value: u8, _mask: u8) {}
    fn read(&mut self, _now: u64, _address: u16) -> u8 {
        0xff
    }
    fn write(&mut self, _now: u64, _address: u16, _value: u8) {}
}

#[derive(Clone, Debug)]
pub struct Core<B> {
    pub board: B,
    pub cpu: Cpu,
    clock: u32,
}

impl<B: Board> Core<B> {
    /// The board supplies an uncompressed program ROM, in big-endian byte order.
    pub fn new(part: Part, rom: &[u8], clock: u32, board: B) -> Self {
        Self {
            board,
            cpu: Cpu::new(part, rom),
            clock,
        }
    }
    pub fn cycles(&self) -> u64 {
        self.cpu.now()
    }
    pub fn seconds(&self) -> f64 {
        self.cycles() as f64 / self.clock as f64
    }
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.cpu
            .run(&mut self.board, (seconds * self.clock as f64) as u64, stop)
    }
    /// Drive an external IRQ input (active low on the pins).
    pub fn irq(&mut self, line: u8, active: bool) {
        self.cpu.irq(line, active)
    }
    pub fn ram_mut(&mut self) -> &mut [u8] {
        &mut self.cpu.ram
    }
    pub fn ram(&self) -> &[u8] {
        &self.cpu.ram
    }
}
const I: u8 = 128;
const H: u8 = 32;
const N: u8 = 8;
const Z: u8 = 4;
const V: u8 = 2;
const C: u8 = 1;

#[derive(Clone, Debug)]
pub struct Cpu {
    pub pc: u16,
    pub r: [u16; 8],
    pub ccr: u8,
    // Convert the mask ROM once so that each aligned instruction fetch
    // becomes a native halfword load. Byte data reads still use H8 byte order.
    rom: Arc<[u16]>,
    #[cfg(feature = "h8-jit")]
    native: jit::Cache,
    ram: Box<[u8]>,
    io: [u8; 128],
    newer: bool,
    base: u64,
    elapsed: u32,
    sleep: bool,
    pending: u64,
    lines: u8,
    last: u32,
    next: u32,
    defer: bool,
}

// LLVM lowers a sparse opcode match to a long sequence of range
// checks on RV32. Classify the first byte once at compile time.
#[derive(Clone, Copy)]
enum Op {
    Direct,
    Branch,
    Memory,
    ByteMove,
    ArithmeticImm,
    LogicImm,
    Nop,
    Sleep,
    Stc,
    Ccr,
    ArithmeticByte,
    ArithmeticWord,
    IncDec,
    AddsSubs,
    Logic,
    Unary,
    MoveWord,
    Decimal,
    Shift,
    Multiply,
    Divide,
    Return,
    Jump,
    TestBit,
    Bit,
    Eepmov,
    MemoryBit,
    Invalid,
}
const DECODE: [Op; 256] = {
    use Op::*;
    let mut table = [Invalid; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = match i as u8 {
            0x20..=0x3f => Direct,
            0x40..=0x4f => Branch,
            0x68 | 0x6e => ByteMove,
            0x69..=0x6d | 0x6f => Memory,
            0x80..=0xbf => ArithmeticImm,
            0xc0..=0xff => LogicImm,
            0 => Nop,
            1 => Sleep,
            2 => Stc,
            3..=7 => Ccr,
            0x08 | 0x0e | 0x18 | 0x1c | 0x1e => ArithmeticByte,
            0x09 | 0x19 | 0x1d => ArithmeticWord,
            0x0a | 0x1a => IncDec,
            0x0b | 0x1b => AddsSubs,
            0x0c | 0x14..=0x16 => Logic,
            0x17 => Unary,
            0x0d | 0x79 => MoveWord,
            0x0f | 0x1f => Decimal,
            0x10..=0x13 => Shift,
            0x50 => Multiply,
            0x51 => Divide,
            0x54 | 0x56 => Return,
            0x55 | 0x59..=0x5b | 0x5d..=0x5f => Jump,
            0x63 | 0x73 => TestBit,
            0x60..=0x62 | 0x67 | 0x70..=0x72 | 0x74..=0x77 => Bit,
            0x7b => Eepmov,
            0x7c..=0x7f => MemoryBit,
            _ => Invalid,
        };
        i += 1;
    }
    table
};

impl Cpu {
    fn new(part: Part, rom: &[u8]) -> Self {
        let size = match part {
            Part::H8323 | Part::H83212 => 512,
            Part::H8325 | Part::H83214 => 1024,
            _ => 2048,
        };
        let newer = matches!(part, Part::H83212 | Part::H83214 | Part::H83216);
        Self {
            pc: u16::from_be_bytes([rom[0], rom[1]]),
            r: [0; 8],
            #[cfg(feature = "h8-jit")]
            native: Default::default(),
            ccr: I,
            rom: rom
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&bytes| u16::from_be_bytes(bytes))
                .collect(),
            ram: vec![0; size].into_boxed_slice(),
            io: peripherals::reset(newer),
            newer,
            base: 0,
            elapsed: 0,
            sleep: false,
            pending: 0,
            lines: 0,
            last: 0,
            next: 0,
            defer: false,
        }
    }
    fn now(&self) -> u64 {
        self.base + u64::from(self.elapsed)
    }
    fn run(&mut self, b: &mut dyn Board, cycles: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // Keep the host's 64-bit clock outside the RV32 instruction loop.
        // Timers use the low 32 bits and wrap safely between updates.
        let end = self.now() + cycles;
        #[cfg(feature = "h8-jit")]
        let native = self.native.get(self);
        while self.now() < end {
            if stop() {
                return Err(Halt::Stopped);
            }

            self.base = self.now();
            self.elapsed = 0;
            let limit = (end - self.base).min(16384) as u32;
            while self.elapsed < limit {
                self.sync();
                self.next = self.next.min(limit);
                if !self.defer
                    && self.pending != 0
                    && (self.ccr & I == 0 || self.pending & (1 << 3) != 0)
                {
                    let vector = self.pending.trailing_zeros();
                    self.pending &= !(1 << vector);
                    self.level_irq();
                    self.sleep = false;
                    self.push(b, self.pc);
                    self.push(b, u16::from(self.ccr) * 257);
                    self.ccr |= I;
                    self.pc = self.word(b, vector as u16 * 2);
                    self.elapsed += 12;
                } else if self.sleep {
                    self.elapsed = self.next;
                } else {
                    // A change to CCR takes effect for interrupts after one more
                    // instruction. An I/O write can shorten this slice.
                    if self.defer {
                        self.defer = false;
                        self.next = self.elapsed + 1
                    }
                    // Keep the running count in a register across the decoder.
                    // Publish it after each step for timestamped peripheral accesses.
                    let mut elapsed = self.elapsed;
                    while elapsed < self.next {
                        #[cfg(feature = "h8-jit")]
                        if let Some(code) = native.as_deref()
                            && self.pc & 1 == 0
                            && usize::from(self.pc >> 1) < self.rom.len()
                            && self.io[0x44] & 1 != 0
                        {
                            jit::enter(self, code, b.ram_window());
                            elapsed = self.elapsed;
                            if elapsed >= self.next {
                                break;
                            }
                            // Stopped before an unsupported instruction, I/O,
                            // external memory, or an unlinked target.
                        }
                        elapsed += self.step(b)?;
                        self.elapsed = elapsed;
                    }
                }
            }
        }
        Ok(())
    }
    // RAM ends just below the register page. Lower addresses wrap to
    // large indices, so a single unsigned bounds check covers both ends.
    fn ram_index(&self, a: u16) -> usize {
        (usize::from(a) + self.ram.len()).wrapping_sub(0xff80)
    }
    #[inline(always)]
    fn read(&mut self, b: &mut dyn Board, a: u16) -> u8 {
        if let Some(&v) = self.rom.get(usize::from(a >> 1)) {
            return (v >> ((!a & 1) * 8)) as u8;
        }
        if a >= 0xff80 {
            return self.read_io(b, a as usize & 127);
        }
        let i = self.ram_index(a);
        if i < self.ram.len() && self.io[0x44] & 1 != 0 {
            return self.ram[i];
        }
        b.read(self.now(), a)
    }
    #[inline(always)]
    fn write(&mut self, b: &mut dyn Board, a: u16, v: u8) {
        if a >= 0xff80 {
            self.write_io(b, a as usize & 127, v);
            return;
        }
        let i = self.ram_index(a);
        if i < self.ram.len() && self.io[0x44] & 1 != 0 {
            self.ram[i] = v
        } else {
            b.write(self.now(), a, v)
        }
    }
    fn word(&mut self, b: &mut dyn Board, a: u16) -> u16 {
        if let Some(&v) = self.rom.get(usize::from(a >> 1)) {
            return v;
        }
        let i = self.ram_index(a);
        if let Some(v) = self.ram.as_chunks::<2>().0.get(i >> 1)
            && self.io[0x44] & 1 != 0
        {
            return u16::from_be_bytes(*v);
        }
        u16::from_be_bytes([self.read(b, a & !1), self.read(b, a | 1)])
    }
    fn store(&mut self, b: &mut dyn Board, a: u16, v: u16) {
        let i = self.ram_index(a);
        if let Some(bytes) = self.ram.as_chunks_mut::<2>().0.get_mut(i >> 1)
            && self.io[0x44] & 1 != 0
        {
            *bytes = v.to_be_bytes();
            return;
        }
        if a & !1 == 0xffaa && self.newer {
            self.watchdog_write(v);
            return;
        }
        self.write(b, a & !1, (v >> 8) as u8);
        self.write(b, a | 1, v as u8)
    }
    #[inline(always)]
    fn fetch(&mut self, b: &mut dyn Board) -> u16 {
        let a = self.pc & !1;
        self.pc = self.pc.wrapping_add(2);
        if let Some(&w) = self.rom.get(usize::from(a >> 1)) {
            w
        } else {
            self.word(b, a)
        }
    }
    fn push(&mut self, b: &mut dyn Board, value: u16) {
        self.r[7] = self.r[7].wrapping_sub(2);
        self.store(b, self.r[7], value)
    }
    fn pop(&mut self, b: &mut dyn Board) -> u16 {
        let a = self.r[7];
        self.r[7] = a.wrapping_add(2);
        self.word(b, a)
    }
    // 0..7 name the high halves of R0..R7 and 8..15 the low halves.
    fn byte(&self, n: u8) -> u8 {
        let r = self.r[(n & 7) as usize];
        if n & 8 == 0 { (r >> 8) as u8 } else { r as u8 }
    }
    fn put(&mut self, n: u8, x: u8) {
        let r = &mut self.r[(n & 7) as usize];
        *r = if n & 8 == 0 {
            *r & 255 | (x as u16) << 8
        } else {
            *r & 0xff00 | x as u16
        }
    }
    fn flag(&mut self, mask: u8, on: bool) {
        self.ccr = if on {
            self.ccr | mask
        } else {
            self.ccr & !mask
        }
    }
    fn nz(&mut self, x: u16, word: bool) {
        let negative = (x >> if word { 12 } else { 4 }) as u8 & N;
        self.ccr = self.ccr & !(N | Z | V) | negative | (u8::from(x == 0) << 2);
    }
    #[inline(always)]
    fn arithmetic(&mut self, x: u16, y: u16, word: bool, sub: bool, extend: bool) -> u16 {
        let sign = if word { 0x8000 } else { 0x80 };
        let carry = if extend { (self.ccr & C) as u32 } else { 0 };
        // In multi-byte addition or subtraction Z stays clear if any byte was nonzero.
        let sticky = extend && self.ccr & Z == 0;
        let rhs = y as u32 + carry;
        let raw = if sub {
            (x as u32).wrapping_sub(rhs)
        } else {
            x as u32 + rhs
        };
        let result = raw as u16 & (sign | (sign - 1));
        // Combine the flag bits once. The carry into bit 4 (byte) or
        // bit 12 (word) is the XOR of both operands and the result there.
        let shift = if word { 15 } else { 7 };
        let overflow = (x ^ result) & (if sub { x ^ y } else { !(x ^ y) });
        self.ccr = self.ccr & !(H | N | Z | V | C)
            | (((x ^ y ^ result) >> (shift - 3)) as u8 & 1) << 5
            | ((result >> (shift - 3)) as u8 & N)
            | (u8::from(result == 0 && !sticky) << 2)
            | ((overflow >> (shift - 1)) as u8 & V)
            | ((raw >> (shift + 1)) as u8 & C);
        result
    }
    fn condition(&self, op: u8) -> bool {
        // For each combination NZVC, one bit per branch opcode. On RV32
        // the variable bit test is a single Zbs BEXT.
        const TAKEN: [u16; 16] = {
            let mut table = [0; 16];
            let mut f = 0u8;
            while f < 16 {
                let lt = (f & N != 0) ^ (f & V != 0);
                let even = 1
                    | (((f & (C | Z) == 0) as u16) << 2)
                    | (((f & C == 0) as u16) << 4)
                    | (((f & Z == 0) as u16) << 6)
                    | (((f & V == 0) as u16) << 8)
                    | (((f & N == 0) as u16) << 10)
                    | ((!lt as u16) << 12)
                    | (((!lt && f & Z == 0) as u16) << 14);
                // Each odd opcode tests the opposite condition.
                table[f as usize] = even | ((even << 1) ^ 0xaaaa);
                f += 1;
            }
            table
        };
        TAKEN[(self.ccr & 15) as usize] & (1 << (op & 15)) != 0
    }
    fn bit(&mut self, op: u8, h: u8, x: u8) -> u8 {
        let mask = 1 << ((if op <= 0x63 { self.byte(h) } else { h }) & 7);
        let bit = (x & mask != 0) ^ (h & 8 != 0);
        let carry = self.ccr & C != 0;
        match op {
            0x60 | 0x70 => return x | mask,
            0x61 | 0x71 => return x ^ mask,
            0x62 | 0x72 => return x & !mask,
            0x63 | 0x73 => self.flag(Z, x & mask == 0),
            0x67 => {
                return if carry ^ (h & 8 != 0) {
                    x | mask
                } else {
                    x & !mask
                };
            }
            0x74 => self.flag(C, carry | bit),
            0x75 => self.flag(C, carry ^ bit),
            0x76 => self.flag(C, carry & bit),
            0x77 => self.flag(C, bit),
            _ => {}
        }
        x
    }
    fn step(&mut self, b: &mut dyn Board) -> Result<u32, Halt> {
        let instruction = self.fetch(b);
        let op = (instruction >> 8) as u8;
        let n = instruction as u8;
        let h = n >> 4;
        let l = n & 15;
        let d = (l & 7) as usize;
        let s = (h & 7) as usize;
        let mut ticks = 2;
        use Op::*;
        match DECODE[op as usize] {
            Direct => {
                let a = 0xff00 | n as u16;
                let v = if op < 0x30 {
                    let v = self.read(b, a);
                    self.put(op, v);
                    v
                } else {
                    let v = self.byte(op);
                    self.write(b, a, v);
                    v
                };
                self.nz(v.into(), false);
                return Ok(4);
            }
            Branch => {
                if self.condition(op) {
                    self.pc = self.pc.wrapping_add_signed(n as i8 as i16)
                }
                return Ok(4);
            }
            // Register indirect MOV.B, with or without displacement, is
            // common in board scans. No predecrement or postincrement here.
            ByteMove => {
                let a = if op == 0x68 {
                    self.r[s]
                } else {
                    self.r[s].wrapping_add(self.fetch(b))
                };
                let v = if n & 128 == 0 {
                    let v = self.read(b, a);
                    self.put(l, v);
                    v
                } else {
                    let v = self.byte(l);
                    self.write(b, a, v);
                    v
                };
                self.nz(v.into(), false);
                return Ok(if op == 0x68 { 4 } else { 6 });
            }
            Memory => {
                let word = op & 1 != 0;
                let store = n & 128 != 0;
                let source = self.r[d];
                let x = self.byte(l);
                ticks = 4;
                let a = match op & 6 {
                    0 => self.r[s],
                    2 => {
                        ticks += 2;
                        self.fetch(b)
                    }
                    4 => {
                        ticks += 2;
                        let a = self.r[s];
                        let size = 1 + u16::from(word);
                        if store {
                            self.r[s] = a.wrapping_sub(size);
                            self.r[s]
                        } else {
                            self.r[s] = a.wrapping_add(size);
                            a
                        }
                    }
                    _ => {
                        ticks += 2;
                        self.r[s].wrapping_add(self.fetch(b))
                    }
                };
                let v = if store {
                    if word {
                        self.store(b, a, source);
                        source
                    } else {
                        self.write(b, a, x);
                        x.into()
                    }
                } else if word {
                    self.r[d] = self.word(b, a);
                    self.r[d]
                } else {
                    let v = self.read(b, a);
                    self.put(l, v);
                    v.into()
                };
                self.nz(v, word);
            }
            // ADD, ADDX, CMP, SUBX encode the destination in the opcode.
            ArithmeticImm => {
                let x = self.byte(op);
                let v = self.arithmetic(x.into(), n.into(), false, op & 32 != 0, op & 16 != 0);
                if op >> 4 != 10 {
                    self.put(op, v as u8);
                }
            }
            LogicImm => {
                let v = match op >> 4 {
                    12 => self.byte(op) | n,
                    13 => self.byte(op) ^ n,
                    14 => self.byte(op) & n,
                    _ => n,
                };
                self.nz(v.into(), false);
                self.put(op, v);
            }
            Nop => {
                if n != 0 {
                    return Err(Halt::Crashed);
                }
            }
            Sleep => {
                if n != 0x80 {
                    return Err(Halt::Crashed);
                }
                self.sleep = true;
                self.next = 0
            }
            Stc => self.put(l, self.ccr),
            Ccr => {
                self.ccr = match op {
                    3 => self.byte(l),
                    4 => self.ccr | n,
                    5 => self.ccr ^ n,
                    6 => self.ccr & n,
                    _ => n,
                };
                self.defer = true;
                self.next = 0
            }
            ArithmeticByte => {
                let v = self.arithmetic(
                    self.byte(l).into(),
                    self.byte(h).into(),
                    false,
                    op & 16 != 0,
                    op & 15 == 14,
                );
                if op != 0x1c {
                    self.put(l, v as u8)
                }
            }
            ArithmeticWord => {
                let v = self.arithmetic(self.r[d], self.r[s], true, op != 9, false);
                if op != 0x1d {
                    self.r[d] = v
                }
            }
            IncDec => {
                let v = self.byte(l).wrapping_add(if op == 0xa { 1 } else { 255 });
                self.nz(v.into(), false);
                self.flag(V, v == if op == 0xa { 128 } else { 127 });
                self.put(l, v)
            }
            AddsSubs => {
                let delta = 1 + (n >> 7) as u16;
                self.r[d] = if op == 0xb {
                    self.r[d].wrapping_add(delta)
                } else {
                    self.r[d].wrapping_sub(delta)
                }
            }
            Logic => {
                let v = match op {
                    0xc => self.byte(h),
                    0x14 => self.byte(l) | self.byte(h),
                    0x15 => self.byte(l) ^ self.byte(h),
                    _ => self.byte(l) & self.byte(h),
                };
                self.nz(v.into(), false);
                self.put(l, v)
            }
            Unary => {
                let v = if h == 0 {
                    let v = !self.byte(l);
                    self.nz(v.into(), false);
                    u16::from(v)
                } else {
                    self.arithmetic(0, self.byte(l).into(), false, true, false)
                };
                self.put(l, v as u8)
            }
            MoveWord => {
                let v = if op == 0xd {
                    self.r[s]
                } else {
                    ticks = 4;
                    self.fetch(b)
                };
                self.nz(v, true);
                self.r[d] = v
            }
            Decimal => {
                let x = self.byte(l);
                let sub = op == 31;
                let lo = self.ccr & H != 0 || (!sub && x & 15 > 9);
                let hi = self.ccr & C != 0 || (!sub && x > 0x99);
                let adjust = 6 * u8::from(lo) + 96 * u8::from(hi);
                let v = self.arithmetic(
                    x.into(),
                    if sub { adjust.wrapping_neg() } else { adjust }.into(),
                    false,
                    false,
                    false,
                );
                self.put(l, v as u8)
            }
            Shift => {
                let x = self.byte(l);
                let c = self.ccr & C;
                let v = match (op, h != 0) {
                    (0x10, _) => x << 1,
                    (0x11, false) => x >> 1,
                    (0x11, true) => ((x as i8) >> 1) as u8,
                    (0x12, true) => x.rotate_left(1),
                    (0x12, false) => x << 1 | c,
                    (_, true) => x.rotate_right(1),
                    _ => x >> 1 | c << 7,
                };
                self.nz(v.into(), false);
                self.flag(C, x & if op & 1 == 0 { 128 } else { 1 } != 0);
                self.flag(V, op == 0x10 && h != 0 && (v ^ x) & 128 != 0);
                self.put(l, v)
            }
            Multiply => {
                self.r[d] = (self.r[d] & 255) * self.byte(h) as u16;
                ticks = 14
            }
            Divide => {
                let y = self.byte(h);
                self.flag(N, y & 128 != 0);
                self.flag(Z, y == 0);
                if y != 0 {
                    let a = self.r[d];
                    self.r[d] = (a % y as u16) << 8 | (a / y as u16) & 255
                }
                ticks = 14
            }
            Return => {
                if n != 0x70 {
                    return Err(Halt::Crashed);
                }
                ticks = 8;
                if op == 0x56 {
                    self.ccr = (self.pop(b) >> 8) as u8;
                    self.next = 0;
                    ticks += 2
                }
                self.pc = self.pop(b)
            }
            Jump => {
                ticks = 4;
                let a = match op {
                    0x55 => self.pc.wrapping_add_signed(n as i8 as i16),
                    0x59 | 0x5d => self.r[s],
                    0x5a | 0x5e => {
                        ticks += 2;
                        self.fetch(b)
                    }
                    _ => {
                        ticks += 4;
                        self.word(b, n.into())
                    }
                };
                if op & 4 != 0 {
                    self.push(b, self.pc);
                    ticks += 2
                }
                self.pc = a
            }
            TestBit => {
                let index = if op == 0x63 { self.byte(h) } else { h };
                self.flag(Z, self.byte(l) & (1 << (index & 7)) == 0);
            }
            Bit => {
                let v = self.bit(op, h, self.byte(l));
                self.put(l, v)
            }
            Eepmov => {
                if n != 0x5c || self.fetch(b) != 0x598f {
                    return Err(Halt::Crashed);
                }
                ticks = 4;
                while self.r[4] & 255 != 0 {
                    let v = self.read(b, self.r[5]);
                    self.write(b, self.r[6], v);
                    self.r[4] -= 1;
                    self.r[5] = self.r[5].wrapping_add(1);
                    self.r[6] = self.r[6].wrapping_add(1);
                    ticks += 4;
                }
            }
            MemoryBit => {
                let a = if op & 2 != 0 {
                    0xff00 | n as u16
                } else {
                    self.r[s]
                };
                let [kind, arg] = self.fetch(b).to_be_bytes();
                let data = self.read(b, a);
                let v = self.bit(kind, arg >> 4, data);
                ticks = 6;
                if op & 1 != 0 {
                    self.write(b, a, v);
                    ticks += 2
                }
            }
            Invalid => return Err(Halt::Crashed),
        }
        Ok(ticks)
    }
}

#[cfg(test)]
mod tests;
