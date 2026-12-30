use super::super::super::{BP, DI, DX, ES, SI};
use super::address::segment_slot;
use super::{
    A, AF, AX, B, Builder, Byte, CF, CX, D, DS, E, Emitter, Flow, GPR, Halt, LEFT, Location, Long,
    NEXT, NZ, OF, PF, Size, T, Test, U, Wide, Word, Z,
};
use super::{FRAME, frame};
use Flow::{FallThrough, Next, Transferred};
use Location::{Memory, Register};

impl Builder {
    // Keep Z and S in a sign-extended result, V in bit 31 and A in bit
    // four. Only JP/JNP and the return to Rust ever need actual parity.
    fn flags(&mut self, size: Size) {
        self.signed(NZ, D, size);
        self.mov(PF, D);
    }

    fn arithmetic(&mut self, k: u8, size: Size, keep_carry: bool) -> Result<(), Halt> {
        let sub = matches!(k, 3 | 5 | 7);
        match k {
            0 => self.add(D, A, B),
            1 => self.or(D, A, B),
            2 => {
                self.add(D, A, B);
                self.add(D, D, CF);
            }
            3 => {
                self.sub(D, A, B);
                self.sub(D, D, CF);
            }
            4 => self.and(D, A, B),
            5 | 7 => self.sub(D, A, B),
            6 => self.xor(D, A, B),
            _ => return Err(Halt::Refused),
        }
        self.narrow(D, D, size);
        self.flags(size);
        if matches!(k, 1 | 4 | 6) {
            self.mov(CF, Z);
            self.mov(OF, Z);
            self.mov(AF, Z);
        } else {
            self.xor(AF, A, B);
            self.xor(T, A, D);
            if sub {
                self.and(OF, T, AF);
            } else {
                self.andn(OF, T, AF);
            }
            self.xor(AF, AF, D);
            if size != Long {
                self.slli(OF, OF, 32 - size.bytes() * 8);
            }
            if !keep_carry {
                let (lhs, rhs) = if sub { (A, B) } else { (D, A) };
                if matches!(k, 2 | 3) {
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
        }
        Ok(())
    }

    fn binary(&mut self, k: u8, size: Size, dst: Location) -> Result<(), Halt> {
        self.read(A, dst, size);
        self.arithmetic(k, size, false)?;
        if k != 7 {
            self.write(dst, size, D);
        }
        Ok(())
    }

    fn inc_dec(&mut self, dec: bool, size: Size, dst: Location) -> Result<(), Halt> {
        self.read(A, dst, size);
        self.li(B, 1);
        self.arithmetic(if dec { 5 } else { 0 }, size, true)?;
        self.write(dst, size, D);
        Ok(())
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
            4 => (Test::Lt, NZ),
            5 => {
                self.andi(T, PF, 255);
                for n in [4, 2, 1] {
                    self.srli(U, T, n);
                    self.xor(T, T, U);
                }
                self.andi(T, T, 1);
                (Test::Eq, T)
            }
            6 => {
                self.xor(T, NZ, OF);
                (Test::Lt, T)
            }
            _ => {
                self.xor(T, NZ, OF);
                self.srai(T, T, 31);
                self.seqz(U, NZ);
                self.or(T, T, U);
                (Test::Ne, T)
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
            0xf6 | 0xf7 => k >= 2,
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
                self.li(B, value);
                self.binary(k, size, rm)?;
            }
            0x84 | 0x85 => {
                self.read(A, rm, size);
                self.read(B, reg, size);
                self.arithmetic(4, size, false)?;
            }
            0x86 | 0x87 => {
                self.read(A, rm, size);
                self.read(B, reg, size);
                self.write(rm, size, B);
                self.write(reg, size, A);
            }
            0x88..=0x8b => {
                let (src, dst) = if op & 2 == 0 { (reg, rm) } else { (rm, reg) };
                self.read(A, src, size);
                self.write(dst, size, A);
            }
            0xc6 | 0xc7 => {
                self.li(A, pc.fetch(size)?);
                self.write(rm, size, A);
            }
            0xfe | 0xff if k <= 1 => self.inc_dec(k == 1, size, rm)?,
            0xff if matches!(k, 2 | 4) => {
                self.read(B, rm, size);
                if k == 2 {
                    self.li(A, pc.ip);
                    self.push_value(pc, A);
                }
                self.mov(NEXT, B);
                self.addi(LEFT, LEFT, -1);
                self.jump_to(self.exit);
                return Ok(Transferred);
            }
            0xff if k == 6 => {
                self.read(A, rm, size);
                self.push_value(pc, A);
            }
            0xf6 | 0xf7 if k <= 1 => {
                self.read(A, rm, size);
                self.li(B, pc.fetch(size)?);
                self.arithmetic(4, size, false)?;
            }
            0xf6 | 0xf7 if k == 2 => {
                self.read(A, rm, size);
                self.not(D, A);
                self.write(rm, size, D);
            }
            0xf6 | 0xf7 if k == 3 => {
                self.read(B, rm, size);
                self.mov(A, Z);
                self.arithmetic(5, size, false)?;
                self.write(rm, size, D);
            }
            _ => return Err(Halt::Refused),
        }
        Ok(Next)
    }

    fn segment(&mut self, pc: &mut Wide, op: u8) -> Result<(), Halt> {
        if pc.width() != Word {
            return Err(Halt::Refused);
        }
        let m = pc.byte()?;
        let slot = segment_slot(usize::from(m >> 3 & 7)).ok_or(Halt::Refused)?;
        let operand = self.operand(pc, m, Word, op == 0x8c)?;
        if op == 0x8c {
            self.lw(A, FRAME, slot);
            self.srli(A, A, 4);
            self.write(operand, Word, A);
        } else {
            self.read(A, operand, Word);
            self.slli(A, A, 4);
            self.sw(A, FRAME, slot);
        }
        Ok(())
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
        self.signed(A, A, size);
        self.signed(B, B, size);
        self.mul(D, A, B);
        // The signed product fits if all discarded bits match its sign.
        if size == Long {
            self.mulh(T, A, B);
            self.srai(U, D, 31);
            self.xor(T, T, U);
        } else {
            self.sext_h(T, D);
            self.xor(T, T, D);
        }
        self.snez(CF, T);
        self.slli(OF, CF, 31);
        self.write(dst, size, D);
        Ok(())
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
        self.flags(size);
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
        self.flags(size);
        self.write(rm, size, D);
        self.code.branch_here(skip, Test::Eq, B, Z);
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
            0xaf => self.multiply(pc, op)?,
            0xa3 | 0xab | 0xb3 | 0xba | 0xbb => self.bit_test(pc, op)?,
            0xbc | 0xbd => self.scan(pc, op)?,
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
        let dst = if op & 4 != 0 {
            self.li(B, pc.fetch(size)?);
            Register(AX)
        } else {
            let m = pc.byte()?;
            let rm = self.operand(pc, m, size, op & 2 == 0 && k != 7)?;
            let reg = Register(usize::from(m >> 3 & 7));
            let (from, to) = if op & 2 == 0 { (reg, rm) } else { (rm, reg) };
            self.read(B, from, size);
            to
        };
        self.binary(k, size, dst)
    }

    pub(super) fn translate(&mut self, pc: &mut Wide, op: u8) -> Result<Flow, Halt> {
        let d = pc.p.data;
        let s = if op & 1 == 0 { Byte } else { d };
        let i = usize::from(op & 7);
        match op {
            0x00..=0x3d if i < 6 => self.alu_operand(pc, op, s)?,
            0x06 | 0x07 | 0x0e | 0x16 | 0x17 | 0x1e | 0x1f => self.segment_stack(pc, op)?,
            0x0f => return self.extended(pc),
            0x40..=0x4f => self.inc_dec(op & 8 != 0, d, Register(i))?,
            0x50..=0x57 => self.push_value(pc, GPR[i]),
            0x58..=0x5f => {
                self.pop_value(pc, A, 0);
                self.write(Register(i), d, A);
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
            0xa0..=0xa3 => self.absolute(pc, op, s)?,
            0xa4..=0xa7 | 0xaa..=0xaf => return self.string(pc, op, s),
            0xa8 | 0xa9 => {
                self.li(B, pc.fetch(s)?);
                self.read(A, Register(AX), s);
                self.arithmetic(4, s, false)?;
            }
            0xb0..=0xbf => {
                let size = if op & 8 == 0 { Byte } else { d };
                self.li(A, pc.fetch(size)?);
                self.write(Register(i), size, A);
            }
            0xc0 | 0xc1 | 0xd0..=0xd3 => self.shift(pc, op, s)?,
            0xc2 | 0xc3 => {
                let extra = if op == 0xc2 { pc.fetch(Word)? } else { 0 };
                self.pop_value(pc, NEXT, extra);
                self.addi(LEFT, LEFT, -1);
                self.jump_to(self.exit);
                return Ok(Transferred);
            }
            0xc4 | 0xc5 => self.far_load(pc, op)?,
            0xc9 => {
                self.pop_from(pc, A, 0, BP);
                self.write(Register(BP), d, A);
            }
            0xe2 | 0xe3 | 0xe8 | 0xe9 | 0xeb => return self.jump(pc, op),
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
        self.li(E, off);
        self.linear(pc, pc.p.segment.unwrap_or(DS));
        let loc = if size == Byte {
            Memory
        } else {
            Location::Packed
        };
        self.checked_pointer(size, op & 2 != 0, loc);
        let (src, dst) = if op & 2 == 0 {
            (loc, Register(AX))
        } else {
            (Register(AX), loc)
        };
        self.read(A, src, size);
        self.write(dst, size, A);
        Ok(())
    }

    // One iteration per guest step. Even an overlapping copy can be
    // interrupted at a timer boundary or observed by a DOS driver.
    fn string(&mut self, pc: &Wide, op: u8, size: Size) -> Result<Flow, Halt> {
        let a = pc.p.address;
        if pc.p.repeat.is_some() {
            self.read(A, Register(CX), a);
            self.require(Test::Ne, A, Z);
        }
        let source = matches!(op, 0xa4..=0xa7 | 0xac | 0xad);
        let destination = !matches!(op, 0xac | 0xad);
        let compare = matches!(op, 0xa6 | 0xa7 | 0xae | 0xaf);
        if source {
            self.read(E, Register(SI), a);
            self.linear(pc, pc.p.segment.unwrap_or(DS));
            self.pointer(size, false);
            self.read(A, Memory, size);
        } else {
            self.read(A, Register(AX), size);
        }
        if destination {
            self.read(E, Register(DI), a);
            self.linear(pc, ES);
            self.pointer(size, !compare);
            if compare {
                self.read(B, Memory, size);
                self.arithmetic(7, size, false)?;
            } else {
                self.write(Memory, size, A);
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
        if let Some(rep) = pc.p.repeat {
            self.addi(A, GPR[CX], -1);
            self.narrow(A, A, a);
            self.write(Register(CX), a, A);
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
            if op == 0xe2 {
                self.addi(A, A, -1);
                self.narrow(A, A, pc.p.address);
                self.write(Register(CX), pc.p.address, A);
            }
            self.conditional(Test::Eq.when(op == 0xe2), A, target);
            return Ok(FallThrough);
        }
        self.edge(target);
        Ok(Transferred)
    }
}
