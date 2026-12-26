//! The instructions, by opcode.

use super::{Bus, C, Cpu, ENTRY, H, I, INHIBIT, N, NZVC, Run, V, VECTOR_SWI, VECTOR_TRAP, Z};

/// Cycles of each opcode on the HD6301 (MAME's `cycles_63701`). The undefined opcodes count 4,
/// and their TRAP 12 more.
#[rustfmt::skip]
pub(super) const CYCLES: [u8; 256] = [
    // 0  1  2  3  4  5  6  7  8  9  A  B  C  D  E  F
    4, 1, 4, 4, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 0
    1, 1, 4, 4, 4, 4, 1, 1, 2, 2, 4, 1, 4, 4, 4, 4, // 1
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, // 2
    1, 1, 3, 3, 1, 1, 4, 4, 4, 5, 1, 10, 5, 7, 9, 12, // 3
    1, 4, 4, 1, 1, 4, 1, 1, 1, 1, 1, 4, 1, 1, 4, 1, // 4
    1, 4, 4, 1, 1, 4, 1, 1, 1, 1, 1, 4, 1, 1, 4, 1, // 5
    6, 7, 7, 6, 6, 7, 6, 6, 6, 6, 6, 5, 6, 4, 3, 5, // 6
    6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 4, 6, 4, 3, 5, // 7
    2, 2, 2, 3, 2, 2, 2, 4, 2, 2, 2, 2, 3, 5, 3, 4, // 8
    3, 3, 3, 4, 3, 3, 3, 3, 3, 3, 3, 3, 4, 5, 4, 4, // 9
    4, 4, 4, 5, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, // A
    4, 4, 4, 5, 4, 4, 4, 4, 4, 4, 4, 4, 5, 6, 5, 5, // B
    2, 2, 2, 3, 2, 2, 2, 4, 2, 2, 2, 2, 3, 4, 3, 4, // C
    3, 3, 3, 4, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, // D
    4, 4, 4, 5, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, // E
    4, 4, 4, 5, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, // F
];

// Addressing modes, for the operand helpers.
const IMM: u8 = 0;
const DIR: u8 = 1;
const IDX: u8 = 2;
pub(super) const EXT: u8 = 3;

/// Whether a branch (0x20 to 0x2F) is taken: bit `op & 0xF` of the entry of N, Z, V and C (the
/// condition codes' low four bits), a load and a shift instead of a choice among conditions.
const BRANCHES: [u16; 16] = {
    let mut table = [0; 16];
    let mut cc = 0;
    while cc < 16 {
        let (n, z, v, c) = (cc & N != 0, cc & Z != 0, cc & V != 0, cc & C != 0);
        let mut op = 0;
        while op < 16 {
            let condition = match (op >> 1) & 7 {
                0 => true,
                1 => !(c || z),
                2 => !c,
                3 => !z,
                4 => !v,
                5 => !n,
                6 => n == v,
                _ => !z && n == v,
            };
            if condition != (op & 1 != 0) {
                table[cc as usize] |= 1 << op;
            }
            op += 1;
        }
        cc += 1;
    }
    table
};

/// N and Z of an 8-bit result.
#[inline(always)]
fn nz8(r: u8) -> u8 {
    ((r & 0x80) >> 4) | if r == 0 { Z } else { 0 }
}

/// N and Z of a 16-bit result.
#[inline(always)]
fn nz16(r: u16) -> u8 {
    (((r >> 12) as u8) & N) | if r == 0 { Z } else { 0 }
}

/// N, Z, V and C of a 16-bit addition or subtraction `r` of `a` and `b` (MAME's `SET_FLAGS16`).
#[inline(always)]
fn flags16(a: u16, b: u16, r: u32) -> u8 {
    let x = u32::from(a) ^ u32::from(b) ^ r ^ (r >> 1);
    nz16(r as u16) | (((x & 0x8000) >> 14) as u8) | (((r >> 16) as u8) & C)
}

impl Cpu {
    #[inline(always)]
    fn fetch<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let value = self.read(bus, self.pc);
        self.pc = self.pc.wrapping_add(1);
        value
    }

    #[inline(always)]
    fn fetch16<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let high = self.fetch(bus);
        let low = self.fetch(bus);
        u16::from_be_bytes([high, low])
    }

    /// The effective address of a direct, indexed or extended operand.
    #[inline(always)]
    fn ea<const M: u8>(&mut self, bus: &mut impl Bus) -> u16 {
        match M {
            DIR => u16::from(self.fetch(bus)),
            IDX => {
                let offset = self.fetch(bus);
                self.x.wrapping_add(u16::from(offset))
            }
            _ => self.fetch16(bus),
        }
    }

    /// Gives an 8-bit operand to `f`.
    #[inline(always)]
    fn op8<const M: u8>(&mut self, bus: &mut impl Bus, f: impl FnOnce(&mut Self, u8)) {
        let m = if M == IMM {
            self.fetch(bus)
        } else {
            let ea = self.ea::<M>(bus);
            self.read_operand::<M, _>(bus, ea)
        };
        f(self, m);
    }

    /// Gives a 16-bit operand to `f`.
    #[inline(always)]
    fn op16<const M: u8>(&mut self, bus: &mut impl Bus, f: impl FnOnce(&mut Self, u16)) {
        let m = if M == IMM {
            self.fetch16(bus)
        } else {
            let ea = self.ea::<M>(bus);
            self.read16_operand::<M, _>(bus, ea)
        };
        f(self, m);
    }

    /// Stores an 8-bit register: N, Z, V cleared.
    #[inline(always)]
    fn store8<const M: u8>(&mut self, bus: &mut impl Bus, value: u8) {
        self.cc = (self.cc & !(N | Z | V)) | nz8(value);
        let ea = self.ea::<M>(bus);
        self.write_operand::<M, _>(bus, ea, value);
    }

    /// Stores a 16-bit register: N, Z, V cleared.
    #[inline(always)]
    fn store16<const M: u8>(&mut self, bus: &mut impl Bus, value: u16) {
        self.cc = (self.cc & !(N | Z | V)) | nz16(value);
        let ea = self.ea::<M>(bus);
        self.write16_operand::<M, _>(bus, ea, value);
    }

    /// Reads, changes and writes back a memory operand.
    #[inline(always)]
    fn modify<const M: u8>(&mut self, bus: &mut impl Bus, f: impl FnOnce(&mut Self, u8) -> u8) {
        let ea = self.ea::<M>(bus);
        let m = self.read_operand::<M, _>(bus, ea);
        let r = f(self, m);
        self.write_operand::<M, _>(bus, ea, r);
    }

    /// AIM, OIM, EIM (and TIM, which does not write): an immediate mask and a memory operand.
    #[inline(always)]
    fn immediate_modify<const M: u8>(
        &mut self,
        bus: &mut impl Bus,
        f: impl FnOnce(u8, u8) -> u8,
        write: bool,
    ) {
        let mask = self.fetch(bus);
        let ea = self.ea::<M>(bus);
        let r = f(self.read_operand::<M, _>(bus, ea), mask);
        self.cc = (self.cc & !(N | Z | V)) | nz8(r);
        if write {
            self.write_operand::<M, _>(bus, ea, r);
        }
    }

    #[inline(always)]
    pub(super) fn clear<const M: u8>(&mut self, bus: &mut impl Bus) {
        let ea = self.ea::<M>(bus);
        self.read_operand::<M, _>(bus, ea);
        self.write_operand::<M, _>(bus, ea, 0);
        self.cc = (self.cc & !NZVC) | Z;
    }

    #[inline(always)]
    fn jsr<const M: u8>(&mut self, bus: &mut impl Bus) {
        let ea = self.ea::<M>(bus);
        self.push16(bus, self.pc);
        self.pc = ea;
    }

    pub(super) fn push<B: Bus>(&mut self, bus: &mut B, value: u8) {
        self.write_ram(bus, self.sp, value);
        self.sp = self.sp.wrapping_sub(1);
    }

    pub(super) fn push16<B: Bus>(&mut self, bus: &mut B, value: u16) {
        self.push(bus, value as u8);
        self.push(bus, (value >> 8) as u8);
    }

    fn pull<B: Bus>(&mut self, bus: &mut B) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        self.read_ram(bus, self.sp)
    }

    fn pull16<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let high = self.pull(bus);
        let low = self.pull(bus);
        u16::from_be_bytes([high, low])
    }

    pub(super) fn d(&self) -> u16 {
        u16::from_be_bytes([self.a, self.b])
    }

    pub(super) fn set_d(&mut self, d: u16) {
        [self.a, self.b] = d.to_be_bytes();
    }

    fn add8(&mut self, a: u8, b: u8, carry: u8) -> u8 {
        let r = u16::from(a) + u16::from(b) + u16::from(carry);
        let x = u16::from(a) ^ u16::from(b) ^ r;
        self.cc = (self.cc & !(H | NZVC))
            | (((x & 0x10) << 1) as u8)
            | nz8(r as u8)
            | ((((x ^ (r >> 1)) & 0x80) >> 6) as u8)
            | (((r >> 8) as u8) & C);
        r as u8
    }

    pub(super) fn sub8(&mut self, a: u8, b: u8, borrow: u8) -> u8 {
        let r = u16::from(a)
            .wrapping_sub(u16::from(b))
            .wrapping_sub(u16::from(borrow));
        let x = u16::from(a) ^ u16::from(b) ^ r;
        self.cc = (self.cc & !NZVC)
            | nz8(r as u8)
            | ((((x ^ (r >> 1)) & 0x80) >> 6) as u8)
            | (((r >> 8) as u8) & C);
        r as u8
    }

    fn add16(&mut self, a: u16, b: u16) -> u16 {
        let r = u32::from(a) + u32::from(b);
        self.cc = (self.cc & !NZVC) | flags16(a, b, r);
        r as u16
    }

    fn sub16(&mut self, a: u16, b: u16) -> u16 {
        let r = u32::from(a).wrapping_sub(u32::from(b));
        self.cc = (self.cc & !NZVC) | flags16(a, b, r);
        r as u16
    }

    fn addd(&mut self, m: u16) {
        let r = self.add16(self.d(), m);
        self.set_d(r);
    }

    fn subd(&mut self, m: u16) {
        let r = self.sub16(self.d(), m);
        self.set_d(r);
    }

    fn ldd(&mut self, m: u16) {
        let r = self.load16(m);
        self.set_d(r);
    }

    /// Sets N and Z, clears V: loads and logical operations.
    pub(super) fn logic(&mut self, r: u8) -> u8 {
        self.cc = (self.cc & !(N | Z | V)) | nz8(r);
        r
    }

    fn load16(&mut self, r: u16) -> u16 {
        self.cc = (self.cc & !(N | Z | V)) | nz16(r);
        r
    }

    /// N, Z, C from a shift's result and carry; V = N xor C.
    fn shifted(&mut self, r: u8, carry: u8) -> u8 {
        let n = r >> 7;
        self.cc = (self.cc & !NZVC) | nz8(r) | carry | if n == carry { 0 } else { V };
        r
    }

    fn neg(&mut self, m: u8) -> u8 {
        self.sub8(0, m, 0)
    }

    fn com(&mut self, m: u8) -> u8 {
        let r = !m;
        self.cc = (self.cc & !NZVC) | nz8(r) | C;
        r
    }

    fn lsr(&mut self, m: u8) -> u8 {
        self.shifted(m >> 1, m & 1)
    }

    fn ror(&mut self, m: u8) -> u8 {
        self.shifted((m >> 1) | ((self.cc & C) << 7), m & 1)
    }

    fn asr(&mut self, m: u8) -> u8 {
        self.shifted((m >> 1) | (m & 0x80), m & 1)
    }

    fn asl(&mut self, m: u8) -> u8 {
        self.shifted(m << 1, m >> 7)
    }

    fn rol(&mut self, m: u8) -> u8 {
        self.shifted((m << 1) | (self.cc & C), m >> 7)
    }

    fn dec(&mut self, m: u8) -> u8 {
        let r = m.wrapping_sub(1);
        self.cc = (self.cc & !(N | Z | V)) | nz8(r) | if r == 0x7f { V } else { 0 };
        r
    }

    fn inc(&mut self, m: u8) -> u8 {
        let r = m.wrapping_add(1);
        self.cc = (self.cc & !(N | Z | V)) | nz8(r) | if r == 0x80 { V } else { 0 };
        r
    }

    fn tst(&mut self, m: u8) {
        self.cc = (self.cc & !NZVC) | nz8(m);
    }

    fn daa(&mut self) {
        let (msn, lsn) = (self.a & 0xf0, self.a & 0x0f);
        let mut correction = 0u16;
        if lsn > 0x09 || self.cc & H != 0 {
            correction |= 0x06;
        }
        if (msn > 0x80 && lsn > 0x09) || msn > 0x90 || self.cc & C != 0 {
            correction |= 0x60;
        }
        let r = correction + u16::from(self.a);
        // The carry stays set if it was.
        self.cc = (self.cc & !(N | Z | V)) | nz8(r as u8) | (((r >> 8) as u8) & C);
        self.a = r as u8;
    }

    #[inline(always)]
    pub(super) fn branch_taken(&self, op: u8) -> bool {
        BRANCHES[usize::from(self.cc & NZVC)] >> (op & 0xf) & 1 != 0
    }

    /// The TRAP of an undefined opcode: the stacked address is the opcode's.
    fn trap<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.pc = self.pc.wrapping_sub(1);
        self.push_all(bus);
        self.cc |= I;
        self.pc = self.read16(bus, VECTOR_TRAP);
        ENTRY
    }

    /// Runs the instruction at PC; returns its cycles. The opcodes are matched by exact values,
    /// not ranges: values compile to one jump table, ranges to chains of comparisons.
    #[inline(always)]
    #[expect(clippy::manual_range_patterns, reason = "each opcode by its name")]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn execute<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let op = self.fetch(bus);
        let mut cycles = u32::from(CYCLES[usize::from(op)]);
        match op {
            0x01 => {}
            0x04 => {
                let d = self.d();
                let r = d >> 1;
                self.set_d(r);
                let c = (d & 1) as u8;
                self.cc = (self.cc & !NZVC) | nz16(r) | if c != 0 { V | C } else { 0 };
            }
            0x05 => {
                let d = self.d();
                let r = u32::from(d) << 1;
                self.set_d(r as u16);
                self.cc = (self.cc & !NZVC) | flags16(d, d, r);
            }
            0x06 => {
                self.cc = self.a | 0xc0;
                self.pending |= INHIBIT;
            }
            0x07 => self.a = self.cc,
            0x08 => {
                self.x = self.x.wrapping_add(1);
                self.cc = (self.cc & !Z) | if self.x == 0 { Z } else { 0 };
            }
            0x09 => {
                self.x = self.x.wrapping_sub(1);
                self.cc = (self.cc & !Z) | if self.x == 0 { Z } else { 0 };
            }
            0x0a => self.cc &= !V,
            0x0b => self.cc |= V,
            0x0c => self.cc &= !C,
            0x0d => self.cc |= C,
            0x0e => {
                // An interrupt waits for the next instruction.
                if self.cc & I != 0 {
                    self.pending |= INHIBIT;
                }
                self.cc &= !I;
            }
            0x0f => self.cc |= I,
            0x10 => self.a = self.sub8(self.a, self.b, 0),
            0x11 => {
                self.sub8(self.a, self.b, 0);
            }
            0x12 | 0x13 => {
                // Undocumented: X += the byte above the stack.
                let m = self.read(bus, self.sp.wrapping_add(1));
                self.x = self.x.wrapping_add(u16::from(m));
            }
            0x16 => self.b = self.logic(self.a),
            0x17 => self.a = self.logic(self.b),
            0x18 => {
                let d = self.d();
                self.set_d(self.x);
                self.x = d;
            }
            0x19 => self.daa(),
            0x1a => self.run = Run::Sleeping,
            0x1b => self.a = self.add8(self.a, self.b, 0),
            0x20 | 0x21 | 0x22 | 0x23 | 0x24 | 0x25 | 0x26 | 0x27 | 0x28 | 0x29 | 0x2a | 0x2b
            | 0x2c | 0x2d | 0x2e | 0x2f => {
                let offset = self.fetch(bus) as i8;
                if self.branch_taken(op) {
                    self.pc = self.pc.wrapping_add(offset as u16);
                }
            }
            0x30 => self.x = self.sp.wrapping_add(1),
            0x31 => self.sp = self.sp.wrapping_add(1),
            0x32 => self.a = self.pull(bus),
            0x33 => self.b = self.pull(bus),
            0x34 => self.sp = self.sp.wrapping_sub(1),
            0x35 => self.sp = self.x.wrapping_sub(1),
            0x36 => self.push(bus, self.a),
            0x37 => self.push(bus, self.b),
            0x38 => self.x = self.pull16(bus),
            0x39 => self.pc = self.pull16(bus),
            0x3a => self.x = self.x.wrapping_add(u16::from(self.b)),
            0x3b => {
                self.cc = self.pull(bus) | 0xc0;
                self.b = self.pull(bus);
                self.a = self.pull(bus);
                self.x = self.pull16(bus);
                self.pc = self.pull16(bus);
            }
            0x3c => self.push16(bus, self.x),
            0x3d => {
                let r = u16::from(self.a) * u16::from(self.b);
                self.set_d(r);
                self.cc = (self.cc & !C) | if r & 0x80 != 0 { C } else { 0 };
            }
            0x3e => {
                self.push_all(bus);
                self.run = Run::Waiting;
            }
            0x3f => {
                self.push_all(bus);
                self.cc |= I;
                self.pc = self.read16(bus, VECTOR_SWI);
            }
            0x40 => self.a = self.neg(self.a),
            0x43 => self.a = self.com(self.a),
            0x44 => self.a = self.lsr(self.a),
            0x46 => self.a = self.ror(self.a),
            0x47 => self.a = self.asr(self.a),
            0x48 => self.a = self.asl(self.a),
            0x49 => self.a = self.rol(self.a),
            0x4a => self.a = self.dec(self.a),
            0x4c => self.a = self.inc(self.a),
            0x4d => self.tst(self.a),
            0x4f => {
                self.a = 0;
                self.cc = (self.cc & !NZVC) | Z;
            }
            0x50 => self.b = self.neg(self.b),
            0x53 => self.b = self.com(self.b),
            0x54 => self.b = self.lsr(self.b),
            0x56 => self.b = self.ror(self.b),
            0x57 => self.b = self.asr(self.b),
            0x58 => self.b = self.asl(self.b),
            0x59 => self.b = self.rol(self.b),
            0x5a => self.b = self.dec(self.b),
            0x5c => self.b = self.inc(self.b),
            0x5d => self.tst(self.b),
            0x5f => {
                self.b = 0;
                self.cc = (self.cc & !NZVC) | Z;
            }
            0x60 => self.modify::<IDX>(bus, Self::neg),
            0x61 => self.immediate_modify::<IDX>(bus, |m, i| m & i, true),
            0x62 => self.immediate_modify::<IDX>(bus, |m, i| m | i, true),
            0x63 => self.modify::<IDX>(bus, Self::com),
            0x64 => self.modify::<IDX>(bus, Self::lsr),
            0x65 => self.immediate_modify::<IDX>(bus, |m, i| m ^ i, true),
            0x66 => self.modify::<IDX>(bus, Self::ror),
            0x67 => self.modify::<IDX>(bus, Self::asr),
            0x68 => self.modify::<IDX>(bus, Self::asl),
            0x69 => self.modify::<IDX>(bus, Self::rol),
            0x6a => self.modify::<IDX>(bus, Self::dec),
            0x6b => self.immediate_modify::<IDX>(bus, |m, i| m & i, false),
            0x6c => self.modify::<IDX>(bus, Self::inc),
            0x6d => self.op8::<IDX>(bus, Self::tst),
            0x6e => self.pc = self.ea::<IDX>(bus),
            0x6f => self.clear::<IDX>(bus),
            0x70 => self.modify::<EXT>(bus, Self::neg),
            0x71 => self.immediate_modify::<DIR>(bus, |m, i| m & i, true),
            0x72 => self.immediate_modify::<DIR>(bus, |m, i| m | i, true),
            0x73 => self.modify::<EXT>(bus, Self::com),
            0x74 => self.modify::<EXT>(bus, Self::lsr),
            0x75 => self.immediate_modify::<DIR>(bus, |m, i| m ^ i, true),
            0x76 => self.modify::<EXT>(bus, Self::ror),
            0x77 => self.modify::<EXT>(bus, Self::asr),
            0x78 => self.modify::<EXT>(bus, Self::asl),
            0x79 => self.modify::<EXT>(bus, Self::rol),
            0x7a => self.modify::<EXT>(bus, Self::dec),
            0x7b => self.immediate_modify::<DIR>(bus, |m, i| m & i, false),
            0x7c => self.modify::<EXT>(bus, Self::inc),
            0x7d => self.op8::<EXT>(bus, Self::tst),
            0x7e => self.pc = self.ea::<EXT>(bus),
            0x7f => self.clear::<EXT>(bus),

            // SUBA, CMPA, SBCA, SUBD, ANDA, BITA, LDAA, STAA, EORA, ADCA, ORAA, ADDA, CPX,
            // BSR/JSR, LDS, STS.
            0x80 => self.op8::<IMM>(bus, |s, m| s.a = s.sub8(s.a, m, 0)),
            0x90 => self.op8::<DIR>(bus, |s, m| s.a = s.sub8(s.a, m, 0)),
            0xa0 => self.op8::<IDX>(bus, |s, m| s.a = s.sub8(s.a, m, 0)),
            0xb0 => self.op8::<EXT>(bus, |s, m| s.a = s.sub8(s.a, m, 0)),
            0x81 => self.op8::<IMM>(bus, |s, m| _ = s.sub8(s.a, m, 0)),
            0x91 => self.op8::<DIR>(bus, |s, m| _ = s.sub8(s.a, m, 0)),
            0xa1 => self.op8::<IDX>(bus, |s, m| _ = s.sub8(s.a, m, 0)),
            0xb1 => self.op8::<EXT>(bus, |s, m| _ = s.sub8(s.a, m, 0)),
            0x82 => self.op8::<IMM>(bus, |s, m| s.a = s.sub8(s.a, m, s.cc & C)),
            0x92 => self.op8::<DIR>(bus, |s, m| s.a = s.sub8(s.a, m, s.cc & C)),
            0xa2 => self.op8::<IDX>(bus, |s, m| s.a = s.sub8(s.a, m, s.cc & C)),
            0xb2 => self.op8::<EXT>(bus, |s, m| s.a = s.sub8(s.a, m, s.cc & C)),
            0x83 => self.op16::<IMM>(bus, Self::subd),
            0x93 => self.op16::<DIR>(bus, Self::subd),
            0xa3 => self.op16::<IDX>(bus, Self::subd),
            0xb3 => self.op16::<EXT>(bus, Self::subd),
            0x84 => self.op8::<IMM>(bus, |s, m| s.a = s.logic(s.a & m)),
            0x94 => self.op8::<DIR>(bus, |s, m| s.a = s.logic(s.a & m)),
            0xa4 => self.op8::<IDX>(bus, |s, m| s.a = s.logic(s.a & m)),
            0xb4 => self.op8::<EXT>(bus, |s, m| s.a = s.logic(s.a & m)),
            0x85 => self.op8::<IMM>(bus, |s, m| _ = s.logic(s.a & m)),
            0x95 => self.op8::<DIR>(bus, |s, m| _ = s.logic(s.a & m)),
            0xa5 => self.op8::<IDX>(bus, |s, m| _ = s.logic(s.a & m)),
            0xb5 => self.op8::<EXT>(bus, |s, m| _ = s.logic(s.a & m)),
            0x86 => self.op8::<IMM>(bus, |s, m| s.a = s.logic(m)),
            0x96 => self.op8::<DIR>(bus, |s, m| s.a = s.logic(m)),
            0xa6 => self.op8::<IDX>(bus, |s, m| s.a = s.logic(m)),
            0xb6 => self.op8::<EXT>(bus, |s, m| s.a = s.logic(m)),
            0x97 => self.store8::<DIR>(bus, self.a),
            0xa7 => self.store8::<IDX>(bus, self.a),
            0xb7 => self.store8::<EXT>(bus, self.a),
            0x88 => self.op8::<IMM>(bus, |s, m| s.a = s.logic(s.a ^ m)),
            0x98 => self.op8::<DIR>(bus, |s, m| s.a = s.logic(s.a ^ m)),
            0xa8 => self.op8::<IDX>(bus, |s, m| s.a = s.logic(s.a ^ m)),
            0xb8 => self.op8::<EXT>(bus, |s, m| s.a = s.logic(s.a ^ m)),
            0x89 => self.op8::<IMM>(bus, |s, m| s.a = s.add8(s.a, m, s.cc & C)),
            0x99 => self.op8::<DIR>(bus, |s, m| s.a = s.add8(s.a, m, s.cc & C)),
            0xa9 => self.op8::<IDX>(bus, |s, m| s.a = s.add8(s.a, m, s.cc & C)),
            0xb9 => self.op8::<EXT>(bus, |s, m| s.a = s.add8(s.a, m, s.cc & C)),
            0x8a => self.op8::<IMM>(bus, |s, m| s.a = s.logic(s.a | m)),
            0x9a => self.op8::<DIR>(bus, |s, m| s.a = s.logic(s.a | m)),
            0xaa => self.op8::<IDX>(bus, |s, m| s.a = s.logic(s.a | m)),
            0xba => self.op8::<EXT>(bus, |s, m| s.a = s.logic(s.a | m)),
            0x8b => self.op8::<IMM>(bus, |s, m| s.a = s.add8(s.a, m, 0)),
            0x9b => self.op8::<DIR>(bus, |s, m| s.a = s.add8(s.a, m, 0)),
            0xab => self.op8::<IDX>(bus, |s, m| s.a = s.add8(s.a, m, 0)),
            0xbb => self.op8::<EXT>(bus, |s, m| s.a = s.add8(s.a, m, 0)),
            0x8c => self.op16::<IMM>(bus, |s, m| _ = s.sub16(s.x, m)),
            0x9c => self.op16::<DIR>(bus, |s, m| _ = s.sub16(s.x, m)),
            0xac => self.op16::<IDX>(bus, |s, m| _ = s.sub16(s.x, m)),
            0xbc => self.op16::<EXT>(bus, |s, m| _ = s.sub16(s.x, m)),
            0x8d => {
                let offset = self.fetch(bus) as i8;
                self.push16(bus, self.pc);
                self.pc = self.pc.wrapping_add(offset as u16);
            }
            0x9d => self.jsr::<DIR>(bus),
            0xad => self.jsr::<IDX>(bus),
            0xbd => self.jsr::<EXT>(bus),
            0x8e => self.op16::<IMM>(bus, |s, m| s.sp = s.load16(m)),
            0x9e => self.op16::<DIR>(bus, |s, m| s.sp = s.load16(m)),
            0xae => self.op16::<IDX>(bus, |s, m| s.sp = s.load16(m)),
            0xbe => self.op16::<EXT>(bus, |s, m| s.sp = s.load16(m)),
            0x9f => self.store16::<DIR>(bus, self.sp),
            0xaf => self.store16::<IDX>(bus, self.sp),
            0xbf => self.store16::<EXT>(bus, self.sp),

            // SUBB, CMPB, SBCB, ADDD, ANDB, BITB, LDAB, STAB, EORB, ADCB, ORAB, ADDB, LDD, STD,
            // LDX, STX.
            0xc0 => self.op8::<IMM>(bus, |s, m| s.b = s.sub8(s.b, m, 0)),
            0xd0 => self.op8::<DIR>(bus, |s, m| s.b = s.sub8(s.b, m, 0)),
            0xe0 => self.op8::<IDX>(bus, |s, m| s.b = s.sub8(s.b, m, 0)),
            0xf0 => self.op8::<EXT>(bus, |s, m| s.b = s.sub8(s.b, m, 0)),
            0xc1 => self.op8::<IMM>(bus, |s, m| _ = s.sub8(s.b, m, 0)),
            0xd1 => self.op8::<DIR>(bus, |s, m| _ = s.sub8(s.b, m, 0)),
            0xe1 => self.op8::<IDX>(bus, |s, m| _ = s.sub8(s.b, m, 0)),
            0xf1 => self.op8::<EXT>(bus, |s, m| _ = s.sub8(s.b, m, 0)),
            0xc2 => self.op8::<IMM>(bus, |s, m| s.b = s.sub8(s.b, m, s.cc & C)),
            0xd2 => self.op8::<DIR>(bus, |s, m| s.b = s.sub8(s.b, m, s.cc & C)),
            0xe2 => self.op8::<IDX>(bus, |s, m| s.b = s.sub8(s.b, m, s.cc & C)),
            0xf2 => self.op8::<EXT>(bus, |s, m| s.b = s.sub8(s.b, m, s.cc & C)),
            0xc3 => self.op16::<IMM>(bus, Self::addd),
            0xd3 => self.op16::<DIR>(bus, Self::addd),
            0xe3 => self.op16::<IDX>(bus, Self::addd),
            0xf3 => self.op16::<EXT>(bus, Self::addd),
            0xc4 => self.op8::<IMM>(bus, |s, m| s.b = s.logic(s.b & m)),
            0xd4 => self.op8::<DIR>(bus, |s, m| s.b = s.logic(s.b & m)),
            0xe4 => self.op8::<IDX>(bus, |s, m| s.b = s.logic(s.b & m)),
            0xf4 => self.op8::<EXT>(bus, |s, m| s.b = s.logic(s.b & m)),
            0xc5 => self.op8::<IMM>(bus, |s, m| _ = s.logic(s.b & m)),
            0xd5 => self.op8::<DIR>(bus, |s, m| _ = s.logic(s.b & m)),
            0xe5 => self.op8::<IDX>(bus, |s, m| _ = s.logic(s.b & m)),
            0xf5 => self.op8::<EXT>(bus, |s, m| _ = s.logic(s.b & m)),
            0xc6 => self.op8::<IMM>(bus, |s, m| s.b = s.logic(m)),
            0xd6 => self.op8::<DIR>(bus, |s, m| s.b = s.logic(m)),
            0xe6 => self.op8::<IDX>(bus, |s, m| s.b = s.logic(m)),
            0xf6 => self.op8::<EXT>(bus, |s, m| s.b = s.logic(m)),
            0xd7 => self.store8::<DIR>(bus, self.b),
            0xe7 => self.store8::<IDX>(bus, self.b),
            0xf7 => self.store8::<EXT>(bus, self.b),
            0xc8 => self.op8::<IMM>(bus, |s, m| s.b = s.logic(s.b ^ m)),
            0xd8 => self.op8::<DIR>(bus, |s, m| s.b = s.logic(s.b ^ m)),
            0xe8 => self.op8::<IDX>(bus, |s, m| s.b = s.logic(s.b ^ m)),
            0xf8 => self.op8::<EXT>(bus, |s, m| s.b = s.logic(s.b ^ m)),
            0xc9 => self.op8::<IMM>(bus, |s, m| s.b = s.add8(s.b, m, s.cc & C)),
            0xd9 => self.op8::<DIR>(bus, |s, m| s.b = s.add8(s.b, m, s.cc & C)),
            0xe9 => self.op8::<IDX>(bus, |s, m| s.b = s.add8(s.b, m, s.cc & C)),
            0xf9 => self.op8::<EXT>(bus, |s, m| s.b = s.add8(s.b, m, s.cc & C)),
            0xca => self.op8::<IMM>(bus, |s, m| s.b = s.logic(s.b | m)),
            0xda => self.op8::<DIR>(bus, |s, m| s.b = s.logic(s.b | m)),
            0xea => self.op8::<IDX>(bus, |s, m| s.b = s.logic(s.b | m)),
            0xfa => self.op8::<EXT>(bus, |s, m| s.b = s.logic(s.b | m)),
            0xcb => self.op8::<IMM>(bus, |s, m| s.b = s.add8(s.b, m, 0)),
            0xdb => self.op8::<DIR>(bus, |s, m| s.b = s.add8(s.b, m, 0)),
            0xeb => self.op8::<IDX>(bus, |s, m| s.b = s.add8(s.b, m, 0)),
            0xfb => self.op8::<EXT>(bus, |s, m| s.b = s.add8(s.b, m, 0)),
            0xcc => self.op16::<IMM>(bus, Self::ldd),
            0xdc => self.op16::<DIR>(bus, Self::ldd),
            0xec => self.op16::<IDX>(bus, Self::ldd),
            0xfc => self.op16::<EXT>(bus, Self::ldd),
            0xdd => self.store16::<DIR>(bus, self.d()),
            0xed => self.store16::<IDX>(bus, self.d()),
            0xfd => self.store16::<EXT>(bus, self.d()),
            0xce => self.op16::<IMM>(bus, |s, m| s.x = s.load16(m)),
            0xde => self.op16::<DIR>(bus, |s, m| s.x = s.load16(m)),
            0xee => self.op16::<IDX>(bus, |s, m| s.x = s.load16(m)),
            0xfe => self.op16::<EXT>(bus, |s, m| s.x = s.load16(m)),
            0xdf => self.store16::<DIR>(bus, self.x),
            0xef => self.store16::<IDX>(bus, self.x),
            0xff => self.store16::<EXT>(bus, self.x),

            // Undefined: 0x00, 0x02, 0x03, 0x14, 0x15, 0x1c–0x1f, 0x41, 0x42, 0x45, 0x4b, 0x4e,
            // 0x51, 0x52, 0x55, 0x5b, 0x5e, and the immediate stores 0x87, 0x8f, 0xc7, 0xcd,
            // 0xcf.
            _ => cycles += self.trap(bus),
        }
        cycles
    }
}
