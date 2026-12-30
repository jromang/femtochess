use super::{
    A, B, Builder, Byte, CF, CX, D, E, Emitter, GPR, Halt, Location, Long, NZ, OF, Size, T, Test,
    Wide, Z,
};
use Location::{Packed, Register};

impl Builder {
    pub(super) fn rotate(
        &mut self,
        pc: &mut Wide,
        op: u8,
        k: u8,
        rm: Location,
        size: Size,
    ) -> Result<(), Halt> {
        let bits = size.bytes() * 8;
        let count = match op {
            0xc0 | 0xc1 => Some(u32::from(pc.byte()? & 31)),
            0xd0 | 0xd1 => Some(1),
            _ => None,
        };
        if count == Some(0) {
            return Ok(());
        }
        let skip = if count.is_none() {
            self.andi(B, GPR[CX], 31);
            Some(self.code.hole())
        } else {
            None
        };
        self.read(A, rm, size);
        match k {
            0 | 1 => {
                // Repeat the lane across the whole RV32 word. A masked
                // count of 16 on a word still refreshes CF and OF.
                self.mov(D, A);
                if size == Byte {
                    self.slli(T, D, 8);
                    self.or(D, D, T);
                }
                if size != Long {
                    self.slli(T, D, 16);
                    self.or(D, D, T);
                }
                if let Some(n) = count {
                    self.li(B, if k == 0 { 32 - n } else { n });
                } else if k == 0 {
                    self.sub(B, Z, B);
                }
                self.ror(D, D, B);
                self.bexti(CF, D, if k == 0 { 0 } else { bits - 1 });
            }
            2 if count == Some(1) => {
                self.sh1add(D, A, CF);
                self.bexti(CF, A, bits - 1);
            }
            3 if count == Some(1) => {
                self.slli(T, CF, bits - 1);
                self.srli(D, A, 1);
                self.or(D, D, T);
                self.andi(CF, A, 1);
            }
            _ => return Err(Halt::Refused),
        }
        self.xor(OF, D, A);
        if size != Long {
            self.slli(OF, OF, 32 - bits);
        }
        self.write(rm, size, D);
        if let Some(skip) = skip {
            self.code.branch_here(skip, Test::Eq, B, Z);
        }
        Ok(())
    }

    pub(super) fn scan(&mut self, pc: &mut Wide, op: u8) -> Result<(), Halt> {
        let m = pc.byte()?;
        let size = pc.p.data;
        let rm = self.operand(pc, m, size, false)?;
        self.read(A, rm, size);
        // Zero preserves the destination and SF. Only the combination
        // SF=ZF=1 needs an interpreter exit.
        let scan = self.code.hole();
        self.require(Test::Ge, NZ, Z);
        self.mov(NZ, Z);
        let done = self.code.hole();
        self.code.branch_here(scan, Test::Ne, A, Z);
        if op == 0xbc {
            self.sub(T, Z, A);
            self.and(A, A, T);
        }
        self.clz(T, A);
        self.xori(D, T, 31);
        self.ori(NZ, NZ, 1);
        self.write_narrowed(Register(usize::from(m >> 3 & 7)), size, D);
        self.code.jump_here(done);
        Ok(())
    }

    pub(super) fn bit_test(&mut self, pc: &mut Wide, op: u8) -> Result<(), Halt> {
        let m = pc.byte()?;
        let size = pc.p.data;
        let k = if op == 0xba { m } else { op } >> 3 & 3;
        let bits = size.bytes() * 8;
        let dst = if m < 192 {
            let seg = self.offset(pc, m)?;
            self.linear(pc, seg);
            Packed
        } else {
            Register(usize::from(m & 7))
        };
        if op == 0xba {
            self.li(B, u32::from(pc.byte()?) % bits);
        } else {
            self.signed(B, GPR[usize::from(m >> 3 & 7)], size);
            if m < 192 {
                // The signed index selects a word relative to the already
                // segmented address, including words before the base.
                self.srai(T, B, 3);
                self.andi(T, T, -(size.bytes() as i32));
                self.add(E, E, T);
            }
            if size != Long {
                self.andi(B, B, bits - 1);
            }
        }
        if m < 192 {
            self.checked_pointer(size, k != 0, Packed);
        }
        self.read(A, dst, size);
        self.bext(CF, A, B);
        match k {
            1 => self.bset(D, A, B),
            2 => self.bclr(D, A, B),
            3 => self.binv(D, A, B),
            _ => return Ok(()),
        }
        self.write(dst, size, D);
        Ok(())
    }
}
