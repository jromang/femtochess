//! The block instructions: LDI, CPI, INI, OUTI and their kin, repeated or not.

use super::{
    A, B, Bus, C, CF, Cpu, F, HF, L, NF, PF, SF, XF, YF, YXF, ZF,
    alu::{SZ53, SZ53P},
};

/// The address step of a block instruction: up (1) for LDI and its kin (bit 3 clear), down for
/// LDD and its kin.
#[inline(always)]
pub(super) fn block_step(op: u8) -> u16 {
    if op & 0x08 == 0 { 1 } else { 0xffff }
}

impl Cpu {
    /// LDI (`step` 1) or LDD (0xffff).
    pub(super) fn block_load<B: Bus>(&mut self, bus: &mut B, step: u16) {
        let hl = self.hl();
        let de = self.de();
        let value = bus.read(hl);
        bus.write(de, value);
        self.set_hl(hl.wrapping_add(step));
        self.set_de(de.wrapping_add(step));
        let bc = self.bc().wrapping_sub(1);
        self.set_bc(bc);
        let n = self.regs[A].wrapping_add(value);
        let mut flags = (self.regs[F] & (SF | ZF | CF)) | (n & XF) | ((n << 4) & YF);
        if bc != 0 {
            flags |= PF;
        }
        self.set_flags(flags);
    }

    /// CPI or CPD: returns whether A matched.
    pub(super) fn block_compare<B: Bus>(&mut self, bus: &mut B, step: u16) -> bool {
        let hl = self.hl();
        let value = bus.read(hl);
        self.wz = self.wz.wrapping_add(step);
        self.set_hl(hl.wrapping_add(step));
        let bc = self.bc().wrapping_sub(1);
        self.set_bc(bc);
        let a = self.regs[A];
        let result = a.wrapping_sub(value);
        let half = (a ^ value ^ result) & HF;
        let n = if half != 0 {
            result.wrapping_sub(1)
        } else {
            result
        };
        let mut flags = (self.regs[F] & CF)
            | (SZ53[usize::from(result)] & (SF | ZF))
            | half
            | (n & XF)
            | ((n << 4) & YF)
            | NF;
        if bc != 0 {
            flags |= PF;
        }
        self.set_flags(flags);
        result == 0
    }

    /// The flags of INI, IND, OUTI and OUTD: `value` moved, `t` the sum of its quirk.
    fn block_io_flags(&mut self, value: u8, t: u32) {
        let b = self.regs[B];
        let mut flags = SZ53[usize::from(b)] | ((value >> 6) & NF);
        if t > 0xff {
            flags |= HF | CF;
        }
        flags |= SZ53P[usize::from((t as u8 & 7) ^ b)] & PF;
        self.set_flags(flags);
    }

    /// INI or IND: returns the byte moved.
    pub(super) fn block_in<B: Bus>(&mut self, bus: &mut B, step: u16) -> u8 {
        let bc = self.bc();
        let value = bus.input(bc);
        self.wz = bc.wrapping_add(step);
        self.regs[B] = self.regs[B].wrapping_sub(1);
        let hl = self.hl();
        bus.write(hl, value);
        self.set_hl(hl.wrapping_add(step));
        let c = self.regs[C].wrapping_add(step as u8);
        self.block_io_flags(value, u32::from(c) + u32::from(value));
        value
    }

    /// OUTI or OUTD: returns the byte moved.
    pub(super) fn block_out<B: Bus>(&mut self, bus: &mut B, step: u16) -> u8 {
        let hl = self.hl();
        let value = bus.read(hl);
        self.regs[B] = self.regs[B].wrapping_sub(1);
        let bc = self.bc();
        self.wz = bc.wrapping_add(step);
        bus.output(bc, value);
        self.set_hl(hl.wrapping_add(step));
        self.block_io_flags(value, u32::from(self.regs[L]) + u32::from(value));
        value
    }

    /// LDIR, LDDR, CPIR, CPDR going round again: back to the instruction, X and Y from its
    /// address's high byte.
    pub(super) fn block_repeat(&mut self) -> u32 {
        self.pc = self.pc.wrapping_sub(2);
        self.wz = self.pc.wrapping_add(1);
        self.regs[F] = (self.regs[F] & !YXF) | ((self.pc >> 8) as u8 & YXF);
        21
    }

    /// INIR, INDR, OTIR, OTDR going round again: their flags then differ.
    pub(super) fn block_io_repeat(&mut self, value: u8) -> u32 {
        self.pc = self.pc.wrapping_sub(2);
        let b = self.regs[B];
        let mut f = (self.regs[F] & !YXF) | ((self.pc >> 8) as u8 & YXF);
        let parity = f & PF;
        let bits = if f & CF != 0 {
            f &= !HF;
            if value & 0x80 != 0 {
                if b & 0x0f == 0 {
                    f |= HF;
                }
                b.wrapping_sub(1) & 7
            } else {
                if b & 0x0f == 0x0f {
                    f |= HF;
                }
                b.wrapping_add(1) & 7
            }
        } else {
            b & 7
        };
        let even = SZ53P[usize::from(bits)] & PF;
        self.regs[F] = (f & !PF) | (!(parity ^ even) & PF);
        21
    }
}
