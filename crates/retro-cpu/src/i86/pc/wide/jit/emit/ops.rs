use super::super::super::{BP, BX, DI, DX, ES, SI};
use super::address::segment_slot;
use super::{
    A, AF, AX, B, Builder, Byte, CF, CX, D, DS, E, Emitter, Flow, GPR, Halt, LEFT, Location, Long,
    NEXT, NZ, OF, Reg, SIGN_PARITY, SP, Size, T, Test, U, Wide, Word, Z,
};
use super::{FRAME, frame};
use Flow::{FallThrough, Next, Transferred};
use Location::{Memory, Register};

impl Builder {
    // Bit scans and keyboard polls can change ZF without changing SF.
    // Sign extension puts SF in bit 31 while leaving the parity byte
    // intact. Only JP/JNP, LAHF and the return to Rust need actual parity.
    fn flags(&mut self, size: Size, value: Reg) {
        self.signed(NZ, value, size);
        self.mov(self.sign_parity(), NZ);
    }

    fn logical_flags(&mut self) {
        self.mov(CF, Z);
        self.mov(OF, Z);
        self.mov(AF, Z);
    }

    // TEST r,r and CMP r,0 both leave the operand intact and set the
    // sign, zero and parity flags from its low bits.
    fn test_value(&mut self, src: Location, size: Size) {
        if self.whole_register(Word)
            && let Register(i) = src
            && (size == Word || i < 4)
        {
            self.signed(NZ, GPR[i], size);
        } else {
            self.read(NZ, src, size);
            self.signed(self.sign_parity(), NZ, size);
        }
        self.logical_flags();
    }

    fn arithmetic(&mut self, k: u8, size: Size) -> Result<Reg, Halt> {
        self.combine(k, size, A, B)
    }

    fn combine(&mut self, k: u8, size: Size, left: Reg, right: Reg) -> Result<Reg, Halt> {
        // A dword result is already the full zero and sign test. Narrower
        // results need a separate signed copy for the flags.
        let out = if size == Long { NZ } else { D };
        let sub = matches!(k, 3 | 5 | 7);
        match k {
            0 => self.add(out, left, right),
            1 => self.or(out, left, right),
            2 => {
                self.add(out, left, right);
                self.add(out, out, CF);
            }
            3 => {
                self.sub(out, left, right);
                self.sub(out, out, CF);
            }
            4 => self.and(out, left, right),
            5 | 7 => self.sub(out, left, right),
            6 => self.xor(out, left, right),
            _ => return Err(Halt::Refused),
        }
        // Logical operands are zero-extended. CMP discards its result.
        // Word regions keep the extra bit until the flags are ready.
        let wide_result = size == Word && self.whole_register(size);
        if !wide_result && matches!(k, 0 | 2 | 3 | 5) {
            self.narrow(out, out, size);
        }
        self.flags(size, out);
        if matches!(k, 1 | 4 | 6) {
            self.logical_flags();
        } else {
            self.xor(AF, left, right);
            self.xor(T, left, out);
            if sub {
                self.and(OF, T, AF);
            } else {
                self.andn(OF, T, AF);
            }
            self.xor(AF, AF, out);
            if size != Long {
                self.slli(OF, OF, 32 - size.bytes() * 8);
            }
            let (lhs, rhs) = if sub { (left, right) } else { (out, left) };
            if wide_result {
                // Zero-extended inputs put the carry or borrow in bit 16,
                // including the incoming carry for ADC and SBB.
                self.bexti(CF, out, u16::BITS);
            } else if matches!(k, 2 | 3) {
                // The incoming carry breaks ties for ADC and SBB.
                self.xor(T, lhs, rhs);
                self.seqz(T, T);
                self.and(CF, CF, T);
                self.sltu(T, lhs, rhs);
                self.or(CF, CF, T);
            } else {
                self.sltu(CF, lhs, rhs);
            }
        }
        Ok(out)
    }

    // Narrow the sum only at writeback so ZEXT.H can target the
    // destination register and a word store can simply drop the carry.
    fn write_result(&mut self, dst: Location, size: Size, value: Reg) {
        if size == Word && self.whole_register(size) {
            self.write(dst, size, value);
        } else {
            self.write_narrowed(dst, size, value);
        }
    }

    // Arithmetic computes the flags before writeback. Even when
    // both operands alias, a full register stays live through the last use.
    fn source(&mut self, scratch: Reg, loc: Location, size: Size) -> Reg {
        if self.whole_register(size)
            && let Register(i) = loc
        {
            GPR[i]
        } else {
            self.read(scratch, loc, size);
            scratch
        }
    }

    fn binary(&mut self, k: u8, size: Size, dst: Location, right: Reg) -> Result<(), Halt> {
        let left = self.source(A, dst, size);
        let out = self.combine(k, size, left, right)?;
        if matches!(k, 0 | 2 | 3 | 5) {
            self.write_result(dst, size, out);
        } else if k != 7 {
            self.write_narrowed(dst, size, out);
        }
        Ok(())
    }

    fn inc_dec(&mut self, dec: bool, size: Size, dst: Location) {
        let src = self.source(A, dst, size);
        let out = if size == Long { NZ } else { D };
        self.addi(out, src, if dec { -1 } else { 1 });
        if !self.whole_register(size) {
            self.narrow(out, out, size);
        }
        self.flags(size, out);
        // Adding or subtracting one leaves CF alone. OF is the sign
        // change in the direction opposite to the unit step.
        self.xor(AF, src, out);
        if dec {
            self.andn(OF, src, out);
        } else {
            self.andn(OF, out, src);
        }
        if size != Long {
            self.slli(OF, OF, 32 - size.bytes() * 8);
        }
        self.write_result(dst, size, out);
    }

    fn odd_parity(&mut self) {
        self.andi(T, self.sign_parity(), 255);
        for n in [4, 2, 1] {
            self.srli(U, T, n);
            self.xor(T, T, U);
        }
        self.andi(T, T, 1);
    }

    fn condition(&mut self, cc: u8) -> (Test, femtochess_rv32::Reg) {
        let (test, r) = match (cc >> 1) & 7 {
            0 => (Test::Lt, OF),
            1 => (Test::Ne, CF),
            2 => (Test::Eq, NZ),
            3 => {
                self.seqz(T, NZ);
                self.or(T, T, CF);
                (Test::Ne, T)
            }
            4 => (Test::Lt, self.sign_parity()),
            5 => {
                self.odd_parity();
                (Test::Eq, T)
            }
            6 => {
                self.xor(T, self.sign_parity(), OF);
                (Test::Lt, T)
            }
            _ => {
                self.xor(T, self.sign_parity(), OF);
                self.srai(T, T, 31);
                // T < NZ only if SF equals OF and ZF is clear. A sign
                // mismatch sets T to the largest unsigned value.
                self.sltu(T, T, NZ);
                (Test::Eq, T)
            }
        };
        (test.when(cc & 1 == 0), r)
    }

    fn branch(&mut self, pc: &Wide, cc: u8, disp: u32) {
        let (test, r) = self.condition(cc);
        self.addi(LEFT, LEFT, -1);
        self.conditional(
            test.inverse(),
            r,
            pc.ip.wrapping_add(disp) & pc.width().mask(),
        );
    }

    fn group(&mut self, pc: &mut Wide, op: u8, size: Size) -> Result<Flow, Halt> {
        let m = pc.byte()?;
        let k = m >> 3 & 7;
        let reg = Register(usize::from(k));
        if op == 0x8d {
            if m >= 192 {
                return Err(Halt::Crashed);
            }
            self.offset(pc, m)?;
            self.write(reg, size, E);
            return Ok(Next);
        }
        let write = match op {
            0x80..=0x83 => k != 7,
            0x86..=0x89 | 0xc6 | 0xc7 => true,
            0xfe | 0xff => k <= 1,
            0xf6 | 0xf7 => matches!(k, 2 | 3),
            _ => false,
        };
        let rm = self.operand(pc, m, size, write)?;
        match op {
            0x80..=0x83 => {
                let value = if op == 0x83 {
                    pc.byte()? as i8 as u32 & size.mask()
                } else {
                    pc.fetch(size)?
                };
                if k == 7 && value == 0 {
                    self.test_value(rm, size);
                } else {
                    self.li(B, value);
                    self.binary(k, size, rm, B)?;
                }
            }
            0x84 | 0x85 if rm == reg => self.test_value(reg, size),
            0x84 | 0x85 => {
                self.read(A, rm, size);
                self.read(B, reg, size);
                self.arithmetic(4, size)?;
            }
            0x86 | 0x87 => {
                self.read(A, rm, size);
                self.read(B, reg, size);
                self.write(rm, size, B);
                self.write(reg, size, A);
            }
            0x88..=0x8b => {
                let (src, dst) = if op & 2 == 0 { (reg, rm) } else { (rm, reg) };
                self.transfer(dst, size, src);
            }
            0xc6 | 0xc7 => {
                self.li(A, pc.fetch(size)?);
                self.write_narrowed(rm, size, A);
            }
            0xfe | 0xff if k <= 1 => self.inc_dec(k == 1, size, rm),
            0xff if matches!(k, 2 | 4) => {
                self.read(B, rm, size);
                if k == 2 {
                    self.li(A, pc.ip);
                    self.push_value(pc, A);
                }
                self.mov(NEXT, B);
                self.addi(LEFT, LEFT, -1);
                self.jump_to(self.indirect);
                return Ok(Transferred);
            }
            0xff if k == 6 => {
                self.read(A, rm, size);
                self.push_value(pc, A);
            }
            0xf6 | 0xf7 if k <= 1 => {
                self.read(A, rm, size);
                self.li(B, pc.fetch(size)?);
                self.arithmetic(4, size)?;
            }
            0xf6 | 0xf7 if k == 2 => {
                self.read(A, rm, size);
                self.not(D, A);
                self.write(rm, size, D);
            }
            0xf6 | 0xf7 if k == 3 => {
                self.read(B, rm, size);
                self.mov(A, Z);
                let out = self.arithmetic(5, size)?;
                self.write_result(rm, size, out);
            }
            0xf6 | 0xf7 if k >= 6 => self.divide(size, rm, k == 7),
            0xf6 | 0xf7 => self.accumulator_product(size, rm, k == 5),
            _ => return Err(Halt::Refused),
        }
        Ok(Next)
    }

    fn segment(&mut self, pc: &mut Wide, op: u8) -> Result<(), Halt> {
        let m = pc.byte()?;
        let slot = segment_slot(usize::from(m >> 3 & 7)).ok_or(Halt::Refused)?;
        let operand = self.operand(pc, m, Word, op == 0x8c)?;
        if op == 0x8c {
            self.read_segment(pc, slot);
            self.write(operand, Word, A);
        } else {
            self.read(A, operand, Word);
            self.write_segment(pc, slot)?;
        }
        Ok(())
    }

    // The interpreter handles divide faults and dividends wider than
    // RV32. Complete all checks before touching either result register.
    fn divide(&mut self, size: Size, src: Location, signed: bool) {
        self.read(B, src, size);
        self.require(Test::Ne, B, Z);
        match size {
            Byte if signed => self.sext_h(A, GPR[AX]),
            Byte => self.zext_h(A, GPR[AX]),
            Word => {
                self.zext_h(A, GPR[AX]);
                self.slli(T, GPR[DX], 16);
                self.or(A, A, T);
            }
            Long => {
                self.mov(A, GPR[AX]);
                if signed {
                    self.srai(T, A, 31);
                    self.require(Test::Eq, GPR[DX], T);
                    // RV32 wraps MIN / -1. Leave MIN to the interpreter.
                    self.li(T, i32::MIN);
                    self.require(Test::Ne, A, T);
                } else {
                    self.require(Test::Eq, GPR[DX], Z);
                }
            }
        }
        if signed {
            self.signed(B, B, size);
            self.div(D, A, B);
            self.signed(T, D, size);
        } else {
            self.divu(D, A, B);
            self.narrow(T, D, size);
        }
        if size != Long {
            self.require(Test::Eq, D, T);
        }
        // A - quotient * divisor gives the remainder with the dividend's
        // sign and avoids a second division.
        self.mul(T, D, B);
        self.sub(B, A, T);
        self.write(Register(AX), size, D);
        self.write(Register(if size == Byte { 4 } else { DX }), size, B);
    }

    fn multiply(&mut self, pc: &mut Wide, op: u8) -> Result<(), Halt> {
        let size = pc.p.data;
        let m = pc.byte()?;
        let dst = Register(usize::from(m >> 3 & 7));
        let rm = self.operand(pc, m, size, false)?;
        self.read(A, rm, size);
        if op == 0xaf {
            self.read(B, dst, size);
        } else {
            self.li(B, pc.immediate(op == 0x6b)?);
        }
        self.product(size, true);
        self.write(dst, size, D);
        Ok(())
    }

    fn accumulator_product(&mut self, size: Size, src: Location, signed: bool) {
        self.read(A, Register(AX), size);
        self.read(B, src, size);
        self.product(size, signed);
        if size == Byte {
            self.write(Register(AX), Word, D);
        } else {
            if size == Word {
                self.srli(B, D, 16);
            }
            self.write(Register(AX), size, D);
            self.write_narrowed(Register(DX), size, B);
        }
    }

    // The full byte or word product fits in D. Dword products also
    // need the high half in B. Overflow tests the discarded bits
    // against the sign extension or zero extension of the low half.
    fn product(&mut self, size: Size, signed: bool) {
        if signed {
            self.signed(A, A, size);
            self.signed(B, B, size);
        }
        self.mul(D, A, B);
        match (size, signed) {
            (Long, true) => {
                self.mulh(B, A, B);
                self.srai(T, D, 31);
                self.xor(T, T, B);
            }
            (Long, false) => {
                self.mulhu(B, A, B);
                self.mov(T, B);
            }
            (_, true) => {
                self.signed(T, D, size);
                self.xor(T, T, D);
            }
            (_, false) => self.srli(T, D, 8 * size.bytes()),
        }
        self.snez(CF, T);
        self.slli(OF, CF, 31);
    }

    fn shift(&mut self, pc: &mut Wide, op: u8, size: Size) -> Result<(), Halt> {
        let m = pc.byte()?;
        let k = m >> 3 & 7;
        let rm = self.operand(pc, m, size, true)?;
        if k < 4 {
            return self.rotate(pc, op, k, rm, size);
        }
        if op >= 0xd2 {
            self.variable_shift(k, rm, size);
            return Ok(());
        }
        let n = if op < 0xd0 {
            u32::from(pc.byte()? & 31)
        } else {
            1
        };
        let bits = size.bytes() * 8;
        if n == 0 || n >= bits {
            return Err(Halt::Refused);
        }
        self.read(A, rm, size);
        if k & 1 == 0 {
            self.bexti(CF, A, bits - n);
            self.slli(D, A, n);
        } else {
            self.bexti(CF, A, n - 1);
            if k == 7 {
                self.signed(T, A, size);
                self.srai(D, T, n);
            } else {
                self.srli(D, A, n);
            }
        }
        self.xor(OF, D, A);
        if size != Long {
            self.slli(OF, OF, 32 - bits);
        }
        self.flags(size, D);
        self.write(rm, size, D);
        Ok(())
    }

    fn variable_shift(&mut self, k: u8, rm: Location, size: Size) {
        let bits = size.bytes() * 8;
        self.andi(B, GPR[CX], 31);
        let skip = self.code.hole();
        if size != Long {
            self.li(T, bits);
            self.require(Test::Ltu, B, T);
        }
        self.read(A, rm, size);
        if k & 1 == 0 {
            self.li(T, bits);
            self.sub(T, T, B);
            self.sll(D, A, B);
        } else {
            self.addi(T, B, -1);
            if k == 7 {
                self.signed(U, A, size);
                self.sra(D, U, B);
            } else {
                self.srl(D, A, B);
            }
        }
        self.bext(CF, A, T);
        self.xor(OF, D, A);
        if size != Long {
            self.slli(OF, OF, 32 - bits);
        }
        self.flags(size, D);
        self.write(rm, size, D);
        self.code.branch_here(skip, Test::Eq, B, Z);
    }

    // SHLD and SHRD take the incoming bits from the opposite end of
    // the source register. Only the shifted-out destination sets CF.
    fn double_shift(&mut self, pc: &mut Wide, op: u8) -> Result<(), Halt> {
        let m = pc.byte()?;
        let size = pc.p.data;
        let bits = size.bytes() * 8;
        let dst = self.operand(pc, m, size, true)?;
        self.read(A, dst, size);
        self.read(B, Register(usize::from(m >> 3 & 7)), size);
        if op & 1 == 0 {
            self.li(T, u32::from(pc.byte()? & 31));
        } else {
            self.andi(T, GPR[CX], 31);
        }
        let skip = self.code.hole();
        if size == Word {
            self.li(U, bits + 1);
            self.require(Test::Ltu, T, U);
        }
        self.li(U, bits);
        self.sub(U, U, T);
        if op & 8 == 0 {
            self.bext(CF, A, U);
            self.sll(D, A, T);
            self.srl(B, B, U);
        } else {
            self.srl(D, A, T);
            self.addi(T, T, -1);
            self.bext(CF, A, T);
            self.sll(B, B, U);
        }
        self.or(D, D, B);
        self.flags(size, D);
        self.write(dst, size, D);
        self.code.branch_here(skip, Test::Eq, T, Z);
        Ok(())
    }

    // SETcc tests the same lazy flags as Jcc without changing any of them.
    fn set_condition(&mut self, pc: &mut Wide, op: u8) -> Result<(), Halt> {
        let m = pc.byte()?;
        let dst = self.operand(pc, m, Byte, true)?;
        let (test, value) = self.condition(op);
        match test {
            Test::Eq => self.seqz(A, value),
            Test::Ne => self.snez(A, value),
            Test::Lt => self.srli(A, value, 31),
            Test::Ge => {
                self.srli(A, value, 31);
                self.xori(A, A, 1);
            }
            Test::Ltu => self.mov(A, Z),
            Test::Geu => self.li(A, 1),
        }
        self.write_narrowed(dst, Byte, A);
        Ok(())
    }

    fn extended(&mut self, pc: &mut Wide) -> Result<Flow, Halt> {
        let op = pc.byte()?;
        let d = pc.p.data;
        match op {
            0x80..=0x8f => {
                let off = pc.fetch(d)?;
                self.branch(pc, op, off);
                return Ok(FallThrough);
            }
            0x90..=0x9f => self.set_condition(pc, op)?,
            0xaf => self.multiply(pc, op)?,
            0xa4 | 0xa5 | 0xac | 0xad => self.double_shift(pc, op)?,
            0xa3 | 0xab | 0xb3 | 0xba | 0xbb => self.bit_test(pc, op)?,
            0xbc | 0xbd if self.registers == super::Registers::Full => self.scan(pc, op)?,
            0xb6 | 0xb7 | 0xbe | 0xbf => {
                let s = if op & 1 == 0 { Byte } else { Word };
                let m = pc.byte()?;
                let rm = self.operand(pc, m, s, false)?;
                self.read(A, rm, s);
                if op & 8 != 0 {
                    self.signed(A, A, s);
                }
                self.write(Register(usize::from(m >> 3 & 7)), d, A);
            }
            _ => return Err(Halt::Refused),
        }
        Ok(Next)
    }

    fn alu_operand(&mut self, pc: &mut Wide, op: u8, size: Size) -> Result<(), Halt> {
        let k = op >> 3;
        let (dst, right) = if op & 4 != 0 {
            self.li(B, pc.fetch(size)?);
            (Register(AX), B)
        } else {
            let m = pc.byte()?;
            let rm = self.operand(pc, m, size, op & 2 == 0 && k != 7)?;
            let reg = Register(usize::from(m >> 3 & 7));
            if rm == reg {
                match k {
                    1 | 4 => {
                        self.test_value(reg, size);
                        return Ok(());
                    }
                    5..=7 => {
                        self.mov(NZ, Z);
                        if self.registers == super::Registers::Full {
                            self.mov(SIGN_PARITY, Z);
                        }
                        self.logical_flags();
                        if k != 7 {
                            self.write_narrowed(reg, size, Z);
                        }
                        return Ok(());
                    }
                    _ => {}
                }
            }
            let (from, to) = if op & 2 == 0 { (reg, rm) } else { (rm, reg) };
            (to, self.source(B, from, size))
        };
        self.binary(k, size, dst, right)
    }

    fn low_flags(&mut self) {
        self.odd_parity();
        self.xori(A, T, 1);
        self.slli(A, A, 2);
        self.ori(A, A, 2);
        self.or(A, A, CF);
        self.andi(T, AF, 16);
        self.or(A, A, T);
        self.seqz(T, NZ);
        self.slli(T, T, 6);
        self.or(A, A, T);
        self.srli(T, self.sign_parity(), 31);
        self.slli(T, T, 7);
        self.or(A, A, T);
    }

    fn flags_to_ah(&mut self) {
        self.low_flags();
        self.write(Register(4), Byte, A);
    }

    // The video BIOS ignores cursor and character output. INT and the
    // BIOS return still take two steps and leave a frame below SP.
    fn video_interrupt(&mut self, pc: &Wide) {
        use super::super::super::{
            BIOS, CS, DIRECTION, OVERFLOW, SET_CURSOR, VIDEO, WRITE_CHARACTER, addr,
        };
        let vector = u32::from(VIDEO);
        self.li(T, 1);
        self.require(Test::Ne, LEFT, T);
        self.li(
            T,
            addr(BIOS, u16::from(VIDEO)).wrapping_sub(pc.linear(CS, 0)),
        );
        self.lw(U, FRAME, frame::offset(frame::GOAL));
        self.require(Test::Ne, U, T);
        self.read(A, Register(4), Byte);
        self.xori(T, A, u32::from(SET_CURSOR));
        self.xori(U, A, u32::from(WRITE_CHARACTER));
        self.seqz(T, T);
        self.seqz(U, U);
        self.or(T, T, U);
        self.require(Test::Ne, T, Z);
        // The guest may hook the vector, even between two calls.
        // A compiled page guarantees at least PAGE bytes of RAM.
        self.lw(T, super::RAM, vector * 4);
        self.li(U, (u32::from(BIOS) << 16) | vector);
        self.require(Test::Eq, T, U);

        // Wrapped, unaligned and vector-aliasing pushes need the
        // interpreter's exact sequence of stores and vector reads.
        const BYTES: u32 = 6;
        self.zext_h(E, GPR[SP]);
        self.li(T, BYTES);
        self.require(Test::Geu, E, T);
        self.addi(E, E, -(BYTES as i32));
        self.linear(pc, super::SS);
        self.li(T, vector * 4 + 4);
        self.require(Test::Geu, E, T);
        self.andi(T, E, 1);
        self.require(Test::Eq, T, Z);
        self.checked_bytes(BYTES, true, Location::Packed);

        self.low_flags();
        self.lw(T, FRAME, frame::offset(frame::IP));
        self.or(A, A, T);
        self.lw(T, FRAME, frame::offset(frame::DIRECTION));
        self.andi(T, T, u32::from(DIRECTION));
        self.or(A, A, T);
        self.srli(T, OF, 31);
        self.slli(T, T, OVERFLOW.trailing_zeros());
        self.or(A, A, T);
        self.sh(A, E, 4);
        self.li(A, u32::from(pc.seg[CS]));
        self.sh(A, E, 2);
        self.li(A, pc.ip);
        self.sh(A, E, 0);
        self.addi(LEFT, LEFT, -1);
    }

    fn flags_from_ah(&mut self) {
        self.read(A, Register(4), Byte);
        self.andi(CF, A, 1);
        self.bexti(SIGN_PARITY, A, 2);
        self.xori(SIGN_PARITY, SIGN_PARITY, 1);
        self.slli(T, A, 24);
        self.or(SIGN_PARITY, SIGN_PARITY, T);
        self.andi(AF, A, 16);
        self.bexti(T, A, 6);
        self.xori(NZ, T, 1);
    }

    fn enter_frame(&mut self, pc: &mut Wide) -> Result<(), Halt> {
        let bytes = pc.fetch(Word)?;
        if pc.byte()? & 31 != 0 {
            return Err(Halt::Refused);
        }
        self.push_value(pc, GPR[BP]);
        self.write(Register(BP), pc.p.data, GPR[SP]);
        self.mov(D, GPR[SP]);
        self.plus(D, bytes.wrapping_neg());
        self.write(Register(SP), pc.width(), D);
        Ok(())
    }

    fn table_byte(&mut self, pc: &Wide) {
        self.andi(A, GPR[AX], 255);
        self.add(E, GPR[BX], A);
        self.narrow(E, E, pc.p.address);
        self.linear(pc, pc.p.segment.unwrap_or(DS));
        self.pointer(Byte, false);
        self.read(A, Memory, Byte);
        self.write(Register(AX), Byte, A);
    }

    fn time_of_day(&mut self) {
        // Flat DOS handles INT 21h directly. Any other service must
        // resume at the interrupt with the original registers and flags.
        self.read(A, Register(4), Byte);
        self.addi(T, A, -0x2c);
        self.require(Test::Eq, T, Z);
        self.lw(A, FRAME, frame::offset(frame::IP));
        self.bclri(A, A, frame::KEY_PENDING);
        self.srli(GPR[CX], A, 16);
        self.zext_h(GPR[DX], A);
        self.mov(CF, Z);
    }

    fn flat_interrupt(&mut self, vector: u8) -> Result<(), Halt> {
        match vector {
            0x21 => self.time_of_day(),
            0x16 => {
                // Only an empty, non-consuming poll (AH=01h or 11h)
                // leaves AX and the key queue unchanged.
                self.srli(A, GPR[AX], 8);
                self.andi(A, A, 0xef);
                self.addi(T, A, -1);
                self.require(Test::Eq, T, Z);
                self.lw(T, FRAME, frame::offset(frame::IP));
                self.require(Test::Ge, T, Z);
                self.mov(CF, Z);
                self.mov(NZ, Z);
            }
            _ => return Err(Halt::Refused),
        }
        Ok(())
    }

    pub(super) fn translate(&mut self, pc: &mut Wide, op: u8) -> Result<Flow, Halt> {
        let d = pc.p.data;
        let s = if op & 1 == 0 { Byte } else { d };
        let i = usize::from(op & 7);
        match op {
            0x00..=0x3d if i < 6 => self.alu_operand(pc, op, s)?,
            0x06 | 0x07 | 0x0e | 0x16 | 0x17 | 0x1e | 0x1f => self.segment_stack(pc, op)?,
            0x0f => return self.extended(pc),
            0x40..=0x4f => self.inc_dec(op & 8 != 0, d, Register(i)),
            0x50..=0x57 => self.push_value(pc, GPR[i]),
            0x58..=0x5f => {
                self.pop_value(pc, A, 0);
                self.write_narrowed(Register(i), d, A);
            }
            0x68 | 0x6a => {
                let n = if op == 0x68 {
                    pc.fetch(d)?
                } else {
                    pc.byte()? as i8 as u32
                };
                self.li(A, n);
                self.push_value(pc, A);
            }
            0x69 | 0x6b => self.multiply(pc, op)?,
            0x70..=0x7f => {
                let disp = pc.byte()? as i8 as u32;
                self.branch(pc, op, disp);
                return Ok(FallThrough);
            }
            0x8c | 0x8e => self.segment(pc, op)?,
            0x80..=0x8b | 0x8d | 0xc6 | 0xc7 | 0xfe | 0xff | 0xf6 | 0xf7 => {
                return self.group(pc, op, s);
            }
            // DOS Memory has no output port devices. OUT DX consumes a step.
            0x90 | 0x9b | 0xee | 0xef => {}
            0x91..=0x97 => {
                self.read(A, Register(AX), d);
                self.read(B, Register(i), d);
                self.write(Register(AX), d, B);
                self.write(Register(i), d, A);
            }
            0x98 => {
                self.signed(D, GPR[AX], if d == Long { Word } else { Byte });
                self.write(Register(AX), d, D);
            }
            0x99 => {
                self.signed(A, GPR[AX], d);
                self.srai(D, A, 31);
                self.write(Register(DX), d, D);
            }
            0x9a | 0xca | 0xcb => return self.far_transfer(pc, op),
            0x9e if self.registers == super::Registers::Full => self.flags_from_ah(),
            0x9f => self.flags_to_ah(),
            0xa0..=0xa3 => self.absolute(pc, op, s)?,
            0xa4..=0xa7 | 0xaa..=0xaf => return self.string(pc, op, s),
            0xa8 | 0xa9 => {
                self.li(B, pc.fetch(s)?);
                self.read(A, Register(AX), s);
                self.arithmetic(4, s)?;
            }
            0xb0..=0xbf => {
                let size = if op & 8 == 0 { Byte } else { d };
                let value = pc.fetch(size)?;
                if self.whole_register(size) {
                    self.li(GPR[i], value);
                } else {
                    self.li(A, value);
                    self.write_narrowed(Register(i), size, A);
                }
            }
            0xc0 | 0xc1 | 0xd0..=0xd3 => self.shift(pc, op, s)?,
            0xc2 | 0xc3 => {
                let extra = if op == 0xc2 { pc.fetch(Word)? } else { 0 };
                self.pop_value(pc, NEXT, extra);
                self.addi(LEFT, LEFT, -1);
                self.jump_to(self.indirect);
                return Ok(Transferred);
            }
            0xc4 | 0xc5 => self.far_load(pc, op)?,
            0xc8 => self.enter_frame(pc)?,
            0xc9 => {
                self.pop_from(pc, A, 0, BP);
                self.write(Register(BP), d, A);
            }
            0xcd if pc.width() == Long => self.flat_interrupt(pc.byte()?)?,
            0xcd if pc.byte()? == super::super::super::VIDEO => self.video_interrupt(pc),
            0xd7 => self.table_byte(pc),
            0xe0..=0xe3 | 0xe8 | 0xe9 | 0xeb => return self.jump(pc, op),
            0xf8 | 0xf9 => self.li(CF, u32::from(op & 1)),
            0xfc | 0xfd => {
                self.li(T, if op == 0xfc { 1 } else { u32::MAX });
                self.sw(T, FRAME, frame::offset(frame::DIRECTION));
            }
            _ => return Err(Halt::Refused),
        }
        Ok(Next)
    }

    fn absolute(&mut self, pc: &mut Wide, op: u8, size: Size) -> Result<(), Halt> {
        let off = pc.fetch(pc.p.address)?;
        let loc = self.direct(pc, pc.p.segment.unwrap_or(DS), off, size, op & 2 != 0);
        let (src, dst) = if op & 2 == 0 {
            (loc, Register(AX))
        } else {
            (Register(AX), loc)
        };
        self.transfer(dst, size, src);
        Ok(())
    }

    // One iteration per guest step. Even an overlapping copy can be
    // interrupted at a timer boundary or observed by a DOS driver.
    fn string(&mut self, pc: &Wide, op: u8, size: Size) -> Result<Flow, Halt> {
        let a = pc.p.address;
        let repeat = pc.p.repeat.map(|rep| {
            self.read(A, Register(CX), a);
            (rep, self.code.hole())
        });
        let loc = if size == Byte {
            Memory
        } else {
            Location::Packed
        };
        let source = matches!(op, 0xa4..=0xa7 | 0xac | 0xad);
        let destination = !matches!(op, 0xac | 0xad);
        let compare = matches!(op, 0xa6 | 0xa7 | 0xae | 0xaf);
        if source {
            self.read(E, Register(SI), a);
            self.linear(pc, pc.p.segment.unwrap_or(DS));
            self.checked_pointer(size, false, loc);
            self.read(A, loc, size);
        } else {
            self.read(A, Register(AX), size);
        }
        if destination {
            self.read(E, Register(DI), a);
            self.linear(pc, ES);
            self.checked_pointer(size, !compare, loc);
            if compare {
                self.read(B, loc, size);
                self.arithmetic(7, size)?;
            } else {
                self.write(loc, size, A);
            }
        } else {
            self.write(Register(AX), size, A);
        }
        self.lw(B, FRAME, frame::offset(frame::DIRECTION));
        self.slli(B, B, size.bytes().trailing_zeros());
        for (reg, used) in [(SI, source), (DI, destination)] {
            if used {
                self.add(A, GPR[reg], B);
                self.write(Register(reg), a, A);
            }
        }
        if let Some((rep, empty)) = repeat {
            self.addi(A, GPR[CX], -1);
            self.narrow(A, A, a);
            self.write(Register(CX), a, A);
            // A zero initial count also costs one step. A stays zero
            // on this path, so neither branch can repeat the string.
            self.code.branch_here(empty, Test::Eq, A, Z);
            self.addi(LEFT, LEFT, -1);
            if compare {
                self.conditional(Test::Eq.when(rep == 0xf3), NZ, pc.ip);
            }
            self.conditional(Test::Eq, A, self.start);
            return Ok(FallThrough);
        }
        Ok(Next)
    }

    fn jump(&mut self, pc: &mut Wide, op: u8) -> Result<Flow, Halt> {
        let off = if matches!(op, 0xe8 | 0xe9) {
            pc.fetch(pc.p.data)?
        } else {
            pc.byte()? as i8 as u32
        };
        let target = pc.ip.wrapping_add(off) & pc.width().mask();
        if op == 0xe8 {
            self.li(A, pc.ip);
            self.push_value(pc, A);
        }
        self.addi(LEFT, LEFT, -1);
        if op <= 0xe3 {
            self.read(A, Register(CX), pc.p.address);
            if op != 0xe3 {
                self.addi(A, A, -1);
                self.narrow(A, A, pc.p.address);
                self.write_narrowed(Register(CX), pc.p.address, A);
            }
            // LOOP(E/NE) consumes the count even when ZF prevents the jump.
            if op < 0xe2 {
                self.snez(A, A);
                if op == 0xe0 {
                    self.snez(T, NZ);
                } else {
                    self.seqz(T, NZ);
                }
                self.and(A, A, T);
            }
            self.conditional(Test::Eq.when(op != 0xe3), A, target);
            return Ok(FallThrough);
        }
        self.edge(target);
        Ok(Transferred)
    }
}
