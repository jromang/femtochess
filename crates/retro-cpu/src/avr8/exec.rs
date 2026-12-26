//! The AVR's instructions.

use super::{
    Bus, C, Cpu, FLASH_WORDS, H, I, N, PC_MASK, RAMPZ, S, SLEEPING, SMCR, T, V, Z,
    decode::{Decoded, Op},
};

/// The register Rd of a 5-bit field at bit 4.
#[inline(always)]
pub(super) fn rd5(op: u16) -> usize {
    usize::from((op >> 4) & 0x1f)
}

/// The register Rr of a 5-bit field split at bits 9 and 0–3.
#[inline(always)]
pub(super) fn rr5(op: u16) -> usize {
    usize::from(((op >> 5) & 0x10) | (op & 0x0f))
}

/// The register R16–R31 of a 4-bit field at bit 4.
#[inline(always)]
pub(super) fn rd4(op: u16) -> usize {
    16 + usize::from((op >> 4) & 0x0f)
}

/// The 8-bit constant K split at bits 8–11 and 0–3.
#[inline(always)]
pub(super) fn k8(op: u16) -> u8 {
    (((op >> 4) & 0xf0) | (op & 0x0f)) as u8
}

/// The displacement q of LDD and STD.
#[inline(always)]
pub(super) fn q6(op: u16) -> u16 {
    ((op >> 8) & 0x20) | ((op >> 7) & 0x18) | (op & 0x07)
}

/// The skipped instruction is two words long (LDS, STS, JMP, CALL).
#[inline(always)]
pub(super) fn is_long(op: u16) -> bool {
    (op & 0xfc0f) == 0x9000 || (op & 0xfe0c) == 0x940c
}

/// N, S (with V clear) and Z of a result.
#[inline(always)]
fn nsz(res: u8) -> u8 {
    RESULT[usize::from(res)]
}

// N, S and Z from the low byte, C from the carry or borrow in bit 8.
// Overflow flips S and sets V, both encoded by the same XOR below.
const RESULT: [u8; 512] = {
    let mut table = [0; 512];
    let mut i = 0;
    while i < 512 {
        let low = i as u8;
        table[i] = if low == 0 {
            Z
        } else if low >= 128 {
            N | S
        } else {
            0
        } | (i >> 8) as u8;
        i += 1;
    }
    table
};

/// `rd - rr - carry`, wrapped in 32 bits: bit 8 is the borrow.
#[inline(always)]
pub(super) fn sub(rd: u8, rr: u8, carry: u8) -> u32 {
    u32::from(rd)
        .wrapping_sub(u32::from(rr))
        .wrapping_sub(u32::from(carry))
}

/// A 12-bit relative jump, sign-extended.
#[inline(always)]
pub(super) fn sext12(op: u16) -> u32 {
    (((op << 4) as i16) >> 4) as u32
}

/// The pointer register of an indirect load or store: 30 (Z), 28 (Y) or 26 (X).
#[inline(always)]
pub(super) fn pointer(op: u16) -> usize {
    match op & 0x0c {
        0x00 => 30,
        0x08 => 28,
        _ => 26,
    }
}

impl Cpu {
    /// Skips the next instruction: the cycles it takes (1, or 2 over a two-word one).
    #[inline(always)]
    pub(super) fn skip(&mut self) -> u32 {
        let next = self.flash[self.pc as usize & (FLASH_WORDS - 1)].op;
        let words = if is_long(next) { 2 } else { 1 };
        self.pc = (self.pc + words) & PC_MASK;
        words
    }

    // ---- Flags ----

    #[inline(always)]
    fn set_flags(&mut self, mask: u8, flags: u8) {
        self.sreg = (self.sreg & !mask) | flags;
    }

    /// H, V, N, S, Z, C of an addition of `rd` and `rr` (and the carry): `sum`, its 9 bits.
    #[inline(always)]
    pub(super) fn add_flags(&mut self, rd: u8, rr: u8, sum: u32) {
        let (rd, rr) = (u32::from(rd), u32::from(rr));
        // Bit 4: the carry from bit 3; bit 7: the overflow.
        let carries = rd ^ rr ^ sum;
        let overflow = !(rd ^ rr) & (rd ^ sum);
        let mut f = RESULT[(sum & 511) as usize] ^ (((overflow >> 7) & 1) as u8 * (S | V));
        f |= (carries as u8).wrapping_shl(1) & H;
        self.set_flags(H | V | N | S | Z | C, f);
    }

    /// H, V, N, S, Z, C of a subtraction of `rr` (and the carry) from `rd`: `diff`, wrapped in
    /// 32 bits (bit 8 the borrow). With `keep_z`, Z stays set only if it was (SBC, SBCI, CPC).
    #[inline(always)]
    pub(super) fn sub_flags(&mut self, rd: u8, rr: u8, diff: u32, keep_z: bool) {
        let (rd, rr) = (u32::from(rd), u32::from(rr));
        // Bit 4: the borrow from bit 3; bit 8: the borrow out; bit 7: the overflow.
        let borrows = rd ^ rr ^ diff;
        let overflow = (rd ^ rr) & (rd ^ diff);
        let mut f = RESULT[(diff & 511) as usize] ^ (((overflow >> 7) & 1) as u8 * (S | V));
        f |= (borrows as u8).wrapping_shl(1) & H;
        if keep_z {
            f &= self.sreg | !Z;
        }
        self.set_flags(H | V | N | S | Z | C, f);
    }

    /// The flags of AND, OR, EOR: V clear, N, S, Z.
    #[inline(always)]
    fn logic_flags(&mut self, res: u8) {
        self.set_flags(V | N | S | Z, nsz(res));
    }

    /// The flags of ASR, LSR, ROR: C from the operand's bit 0, N from the result's bit 7.
    #[inline(always)]
    fn shift_flags(&mut self, rd: u8, res: u8) {
        let c = rd & 1;
        let n = res >> 7;
        let v = n ^ c;
        let mut f = c | n << 2 | v << 3 | (n ^ v) << 4;
        if res == 0 {
            f |= Z;
        }
        self.set_flags(V | N | S | Z | C, f);
    }

    /// The flags of the multiplications: C from bit 15 of `carry_from`, Z from the result.
    #[inline(always)]
    fn mul_flags(&mut self, product: u16, carry_from: u16) {
        let mut f = (carry_from >> 15) as u8;
        if product == 0 {
            f |= Z;
        }
        self.set_flags(Z | C, f);
    }

    // ---- Instructions ----

    /// Runs the instruction at the PC: its cycles. Dispatch on the decoded operation.
    #[inline(always)]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn execute<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let Decoded { op, kind, arg } = self.flash[self.pc as usize & (FLASH_WORDS - 1)];
        self.pc = (self.pc + 1) & PC_MASK;
        match kind {
            // NOP
            Op::Nop => 1,
            // MOVW
            Op::Movw => {
                let d = usize::from((op >> 4) & 0x0f) * 2;
                let r = usize::from(op & 0x0f) * 2;
                let value = self.pair(r);
                self.set_pair(d, value);
                1
            }
            // MULS (R16–R31)
            Op::Muls => {
                let rd = self.mem[rd4(op)] as i8;
                let rr = self.mem[16 + usize::from(op & 0x0f)] as i8;
                let product = (i16::from(rd) * i16::from(rr)) as u16;
                self.set_pair(0, product);
                self.mul_flags(product, product);
                2
            }
            // MULSU, FMUL, FMULS, FMULSU (R16–R23)
            Op::Fractional => {
                let a = self.mem[16 + usize::from((op >> 4) & 7)];
                let b = self.mem[16 + usize::from(op & 7)];
                let kind = ((op >> 6) & 2) | ((op >> 3) & 1);
                let raw = match kind {
                    1 => i32::from(a) * i32::from(b),
                    2 => i32::from(a as i8) * i32::from(b as i8),
                    _ => i32::from(a as i8) * i32::from(b),
                } as u16;
                let product = if kind != 0 { raw << 1 } else { raw };
                self.set_pair(0, product);
                self.mul_flags(product, raw);
                2
            }
            // CPC
            Op::Cpc => {
                let (rd, rr) = (self.mem[rd5(op)], self.mem[usize::from(arg & 31)]);
                let diff = sub(rd, rr, self.sreg & C);
                self.sub_flags(rd, rr, diff, true);
                1
            }
            // SBC
            Op::Sbc => {
                let d = rd5(op);
                let (rd, rr) = (self.mem[d], self.mem[usize::from(arg & 31)]);
                let diff = sub(rd, rr, self.sreg & C);
                self.mem[d] = diff as u8;
                self.sub_flags(rd, rr, diff, true);
                1
            }
            // ADD
            Op::Add => {
                let d = rd5(op);
                let (rd, rr) = (self.mem[d], self.mem[usize::from(arg & 31)]);
                let sum = u32::from(rd) + u32::from(rr);
                self.mem[d] = sum as u8;
                self.add_flags(rd, rr, sum);
                1
            }
            // CPSE
            Op::Cpse => {
                if self.mem[rd5(op)] == self.mem[usize::from(arg & 31)] {
                    1 + self.skip()
                } else {
                    1
                }
            }
            // CP
            Op::Cp => {
                let (rd, rr) = (self.mem[rd5(op)], self.mem[usize::from(arg & 31)]);
                self.sub_flags(rd, rr, sub(rd, rr, 0), false);
                1
            }
            // SUB
            Op::Sub => {
                let d = rd5(op);
                let (rd, rr) = (self.mem[d], self.mem[usize::from(arg & 31)]);
                let diff = sub(rd, rr, 0);
                self.mem[d] = diff as u8;
                self.sub_flags(rd, rr, diff, false);
                1
            }
            // ADC
            Op::Adc => {
                let d = rd5(op);
                let (rd, rr) = (self.mem[d], self.mem[usize::from(arg & 31)]);
                let sum = u32::from(rd) + u32::from(rr) + u32::from(self.sreg & C);
                self.mem[d] = sum as u8;
                self.add_flags(rd, rr, sum);
                1
            }
            // AND
            Op::And => {
                let d = rd5(op);
                let res = self.mem[d] & self.mem[usize::from(arg & 31)];
                self.mem[d] = res;
                self.logic_flags(res);
                1
            }
            // EOR
            Op::Eor => {
                let d = rd5(op);
                let res = self.mem[d] ^ self.mem[usize::from(arg & 31)];
                self.mem[d] = res;
                self.logic_flags(res);
                1
            }
            // OR
            Op::Or => {
                let d = rd5(op);
                let res = self.mem[d] | self.mem[usize::from(arg & 31)];
                self.mem[d] = res;
                self.logic_flags(res);
                1
            }
            // MOV
            Op::Mov => {
                self.mem[rd5(op)] = self.mem[usize::from(arg & 31)];
                1
            }
            // CPI
            Op::Cpi => {
                let (rd, k) = (self.mem[rd4(op)], arg);
                self.sub_flags(rd, k, sub(rd, k, 0), false);
                1
            }
            // SBCI
            Op::Sbci => {
                let d = rd4(op);
                let (rd, k) = (self.mem[d], arg);
                let diff = sub(rd, k, self.sreg & C);
                self.mem[d] = diff as u8;
                self.sub_flags(rd, k, diff, true);
                1
            }
            // SUBI
            Op::Subi => {
                let d = rd4(op);
                let (rd, k) = (self.mem[d], arg);
                let diff = sub(rd, k, 0);
                self.mem[d] = diff as u8;
                self.sub_flags(rd, k, diff, false);
                1
            }
            // ORI
            Op::Ori => {
                let d = rd4(op);
                let res = self.mem[d] | arg;
                self.mem[d] = res;
                self.logic_flags(res);
                1
            }
            // ANDI
            Op::Andi => {
                let d = rd4(op);
                let res = self.mem[d] & arg;
                self.mem[d] = res;
                self.logic_flags(res);
                1
            }
            // LDD Rd,Z+q and LDD Rd,Y+q (LD Rd,Z and LD Rd,Y with q = 0)
            Op::Ldd => {
                let address = self.displaced(op);
                self.mem[rd5(op)] = self.read(bus, address);
                2
            }
            // STD Z+q,Rr and STD Y+q,Rr
            Op::Std => {
                let address = self.displaced(op);
                let value = self.mem[rd5(op)];
                self.write(bus, address, value);
                2
            }
            Op::Load => self.load(bus, op),
            Op::Store => self.store(bus, op),
            Op::Unary => self.op_94(bus, op),
            // ADIW
            Op::Adiw => {
                let low = 24 + usize::from((op >> 4) & 3) * 2;
                let value = self.pair(low);
                let res = value.wrapping_add(((op >> 2) & 0x30) | (op & 0x0f));
                let (r15, h7) = ((res >> 15) as u8, (value >> 15) as u8);
                let v = !h7 & r15 & 1;
                let c = h7 & !r15 & 1;
                self.set_pair(low, res);
                self.word_flags(res, c | v << 3 | r15 << 2 | (r15 ^ v) << 4);
                2
            }
            // SBIW
            Op::Sbiw => {
                let low = 24 + usize::from((op >> 4) & 3) * 2;
                let value = self.pair(low);
                let res = value.wrapping_sub(((op >> 2) & 0x30) | (op & 0x0f));
                let (r15, h7) = ((res >> 15) as u8, (value >> 15) as u8);
                let v = h7 & !r15 & 1;
                let c = r15 & !h7 & 1;
                self.set_pair(low, res);
                self.word_flags(res, c | v << 3 | r15 << 2 | (r15 ^ v) << 4);
                2
            }
            // CBI
            Op::Cbi => {
                let address = 0x20 + ((op >> 3) & 0x1f);
                let value = self.read_io(bus, address) & !(1 << (op & 7));
                self.write_io(bus, address, value);
                2
            }
            // SBIC
            Op::Sbic => {
                let address = 0x20 + ((op >> 3) & 0x1f);
                if self.read_io(bus, address) & (1 << (op & 7)) == 0 {
                    1 + self.skip()
                } else {
                    1
                }
            }
            // SBI
            Op::Sbi => {
                let address = 0x20 + ((op >> 3) & 0x1f);
                let value = self.read_io(bus, address) | 1 << (op & 7);
                self.write_io(bus, address, value);
                2
            }
            // SBIS
            Op::Sbis => {
                let address = 0x20 + ((op >> 3) & 0x1f);
                if self.read_io(bus, address) & (1 << (op & 7)) != 0 {
                    1 + self.skip()
                } else {
                    1
                }
            }
            // MUL
            Op::Mul => {
                let product =
                    u16::from(self.mem[rd5(op)]) * u16::from(self.mem[usize::from(arg & 31)]);
                self.set_pair(0, product);
                self.mul_flags(product, product);
                2
            }
            // IN
            Op::In => {
                let address = 0x20 + (((op >> 5) & 0x30) | (op & 0x0f));
                self.mem[rd5(op)] = self.read_io(bus, address);
                1
            }
            // OUT
            Op::Out => {
                let address = 0x20 + (((op >> 5) & 0x30) | (op & 0x0f));
                let value = self.mem[rd5(op)];
                self.write_io(bus, address, value);
                1
            }
            // RJMP
            Op::Rjmp => {
                self.pc = self.pc.wrapping_add(sext12(op)) & PC_MASK;
                2
            }
            // RCALL
            Op::Rcall => {
                let pc = self.pc;
                self.push_pc(bus, pc);
                self.pc = pc.wrapping_add(sext12(op)) & PC_MASK;
                3
            }
            // LDI
            Op::Ldi => {
                self.mem[rd4(op)] = arg;
                1
            }
            // BRBS
            Op::Brbs => {
                if self.sreg & (1 << (op & 7)) != 0 {
                    self.branch(op)
                } else {
                    1
                }
            }
            // BRBC
            Op::Brbc => {
                if self.sreg & (1 << (op & 7)) == 0 {
                    self.branch(op)
                } else {
                    1
                }
            }
            // BLD
            Op::Bld => {
                let d = rd5(op);
                let bit = 1u8 << (op & 7);
                if self.sreg & T != 0 {
                    self.mem[d] |= bit;
                } else {
                    self.mem[d] &= !bit;
                }
                1
            }
            // BST
            Op::Bst => {
                let set = self.mem[rd5(op)] >> (op & 7) & 1;
                self.set_flags(T, set << 6);
                1
            }
            // SBRC
            Op::Sbrc => {
                if self.mem[rd5(op)] & (1 << (op & 7)) == 0 {
                    1 + self.skip()
                } else {
                    1
                }
            }
            // SBRS
            Op::Sbrs => {
                if self.mem[rd5(op)] & (1 << (op & 7)) != 0 {
                    1 + self.skip()
                } else {
                    1
                }
            }
        }
    }

    /// The address of LDD and STD: Y or Z (bit 3) plus the displacement.
    #[inline(always)]
    fn displaced(&self, op: u16) -> u16 {
        let base = 30 - usize::from((op >> 2) & 2);
        self.pair(base).wrapping_add(q6(op))
    }

    /// A branch taken: its offset added, two cycles.
    #[inline(always)]
    fn branch(&mut self, op: u16) -> u32 {
        let k = ((op >> 3) & 0x7f) as u8;
        let k = ((k << 1) as i8 >> 1) as u32;
        self.pc = self.pc.wrapping_add(k) & PC_MASK;
        2
    }

    /// ADIW's and SBIW's flags, Z from the word.
    #[inline(always)]
    fn word_flags(&mut self, res: u16, f: u8) {
        let z = if res == 0 { Z } else { 0 };
        self.set_flags(V | N | S | Z | C, f | z);
    }

    /// `$90xx`–`$91xx`: LDS, LD through X, Y or Z, LPM, ELPM, POP.
    #[inline(always)]
    fn load<B: Bus>(&mut self, bus: &mut B, op: u16) -> u32 {
        let d = rd5(op);
        match op & 0x0f {
            // LDS
            0x0 => {
                let address = self.fetch();
                self.mem[d] = self.read(bus, address);
                2
            }
            // LD Rd,Z+ and LD Rd,Y+, LD Rd,X+
            0x1 | 0x9 | 0xd => {
                let base = pointer(op);
                let address = self.pair(base);
                self.mem[d] = self.read(bus, address);
                self.set_pair(base, address.wrapping_add(1));
                2
            }
            // LD Rd,-Z, LD Rd,-Y, LD Rd,-X
            0x2 | 0xa | 0xe => {
                let base = pointer(op);
                let address = self.pair(base).wrapping_sub(1);
                self.mem[d] = self.read(bus, address);
                self.set_pair(base, address);
                2
            }
            // LD Rd,X
            0xc => {
                let address = self.pair(26);
                self.mem[d] = self.read(bus, address);
                2
            }
            // LPM Rd,Z and LPM Rd,Z+
            0x4 | 0x5 => {
                let z = self.pair(30);
                self.mem[d] = self.flash_byte(u32::from(z));
                if op & 1 != 0 {
                    self.set_pair(30, z.wrapping_add(1));
                }
                3
            }
            // ELPM Rd,Z and ELPM Rd,Z+ (RAMPZ:Z)
            0x6 | 0x7 => {
                let rampz = self.mem[usize::from(RAMPZ)];
                let address = u32::from(rampz) << 16 | u32::from(self.pair(30));
                self.mem[d] = self.flash_byte(address);
                if op & 1 != 0 {
                    let next = address.wrapping_add(1);
                    self.set_pair(30, next as u16);
                    self.mem[usize::from(RAMPZ)] = (next >> 16) as u8;
                }
                3
            }
            // POP
            0xf => {
                self.mem[d] = self.pop(bus);
                2
            }
            _ => 1,
        }
    }

    /// `$92xx`–`$93xx`: STS, ST through X, Y or Z, PUSH.
    #[inline(always)]
    pub(super) fn store<B: Bus>(&mut self, bus: &mut B, op: u16) -> u32 {
        let value = self.mem[rd5(op)];
        match op & 0x0f {
            // STS
            0x0 => {
                let address = self.fetch();
                self.write(bus, address, value);
                2
            }
            // ST Z+,Rr, ST Y+,Rr, ST X+,Rr
            0x1 | 0x9 | 0xd => {
                let base = pointer(op);
                let address = self.pair(base);
                self.write(bus, address, value);
                self.set_pair(base, address.wrapping_add(1));
                2
            }
            // ST -Z,Rr, ST -Y,Rr, ST -X,Rr
            0x2 | 0xa | 0xe => {
                let base = pointer(op);
                let address = self.pair(base).wrapping_sub(1);
                self.write(bus, address, value);
                self.set_pair(base, address);
                2
            }
            // ST X,Rr: one cycle in MAME
            0xc => {
                let address = self.pair(26);
                self.write(bus, address, value);
                1
            }
            // PUSH
            0xf => {
                self.push(bus, value);
                2
            }
            _ => 1,
        }
    }

    /// `$94xx`–`$95xx`: one-operand instructions, the flag settings, jumps and returns.
    #[inline(always)]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn op_94<B: Bus>(&mut self, bus: &mut B, op: u16) -> u32 {
        let d = rd5(op);
        let rd = self.mem[d];
        match op & 0x0f {
            // COM
            0x0 => {
                let res = !rd;
                self.mem[d] = res;
                self.set_flags(V | N | S | Z | C, nsz(res) | C);
                1
            }
            // NEG
            0x1 => {
                let diff = sub(0, rd, 0);
                self.mem[d] = diff as u8;
                self.sub_flags(0, rd, diff, false);
                1
            }
            // SWAP
            0x2 => {
                self.mem[d] = rd.rotate_left(4);
                1
            }
            // INC
            0x3 => {
                let res = rd.wrapping_add(1);
                self.mem[d] = res;
                let f = if res == 0x80 { N | V } else { nsz(res) };
                self.set_flags(V | N | S | Z, f);
                1
            }
            // ASR
            0x5 => {
                let res = (rd & 0x80) | (rd >> 1);
                self.mem[d] = res;
                self.shift_flags(rd, res);
                1
            }
            // LSR
            0x6 => {
                let res = rd >> 1;
                self.mem[d] = res;
                self.shift_flags(rd, res);
                1
            }
            // ROR
            0x7 => {
                let res = (rd >> 1) | (self.sreg & C) << 7;
                self.mem[d] = res;
                self.shift_flags(rd, res);
                1
            }
            0x8 => {
                if op & 0x0100 == 0 {
                    // BSET, BCLR: SEC … SEI, CLC … CLI
                    let bit = 1u8 << ((op >> 4) & 7);
                    if op & 0x80 == 0 {
                        self.sreg |= bit;
                    } else {
                        self.sreg &= !bit;
                    }
                    return 1;
                }
                match op {
                    // RET
                    0x9508 => {
                        self.pc = self.pop_pc(bus);
                        4
                    }
                    // RETI
                    0x9518 => {
                        self.pc = self.pop_pc(bus);
                        self.sreg |= I;
                        4
                    }
                    // SLEEP
                    0x9588 => {
                        if self.mem[usize::from(SMCR)] & 1 != 0 {
                            self.attention |= SLEEPING;
                        }
                        1
                    }
                    // LPM (R0)
                    0x95c8 => {
                        let z = self.pair(30);
                        self.mem[0] = self.flash_byte(u32::from(z));
                        3
                    }
                    // WDR, BREAK, ELPM, SPM, the others
                    _ => 1,
                }
            }
            0x9 => match op {
                // IJMP
                0x9409 => {
                    self.pc = u32::from(self.pair(30)) & PC_MASK;
                    2
                }
                // ICALL
                0x9509 => {
                    let pc = self.pc;
                    self.push_pc(bus, pc);
                    self.pc = u32::from(self.pair(30)) & PC_MASK;
                    3
                }
                // EIJMP, EICALL: not on this chip
                _ => 1,
            },
            // DEC
            0xa => {
                let res = rd.wrapping_sub(1);
                self.mem[d] = res;
                let f = if res == 0x7f { V | S } else { nsz(res) };
                self.set_flags(V | N | S | Z, f);
                1
            }
            // JMP
            0xc | 0xd => {
                self.pc = u32::from(self.fetch()) & PC_MASK;
                3
            }
            // CALL
            0xe | 0xf => {
                let target = self.fetch();
                let pc = self.pc;
                self.push_pc(bus, pc);
                self.pc = u32::from(target) & PC_MASK;
                4
            }
            _ => 1,
        }
    }
}
