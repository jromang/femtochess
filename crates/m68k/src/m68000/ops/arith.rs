//! Integer arithmetic: ADD, SUB in all their forms (register, memory, address, extended, immediate, quick), CMP,
//! CMPA, CMPM, CMPI, NEG, NEGX (PRM chapter 4; flags from PRM 3.4 / Table 3-18).
//!
//! Timing: the bus cycles fall out of the operand accesses; the internal clocks added here are the differences UM
//! Tables 8-4 to 8-7 give for long operations on registers and for address-register destinations.
//!
//! `class` is the class the handler is built for (`opcodes::class`): where the effective address of bits 5-0 is.

use crate::bus::{Bus, Size};
use crate::m68000::Timing;
use crate::m68000::cpu::{Cpu, Fault, FaultKind};
use crate::m68000::ea::{Loc, is_dn, is_reg_or_imm, sext16};
use crate::m68000::opcodes::{Alu, Sz};

const X: u16 = 0x10;

impl<T: Timing> Cpu<T> {
    #[inline(always)]
    fn x_flag(&self) -> u32 {
        ((self.sr() >> 4) & 1) as u32
    }

    /// `d + s (+ x)` at `sz`, setting the flags. `extend`: ADDX, where Z is only ever cleared.
    #[inline(always)]
    pub(crate) fn alu_add(&mut self, d: u32, s: u32, x: u32, sz: Sz, extend: bool) -> u32 {
        let (d, s) = (d & sz.mask(), s & sz.mask());
        // The carry out of the top bit: from the bit above it for a byte or a word, from the wrap-around for a long.
        let (r, carry) = if sz == Sz::L {
            let t = d.wrapping_add(s);
            let r = t.wrapping_add(x);
            (r, (t < d) as u32 | (r < t) as u32)
        } else {
            let full = d + s + x;
            (full & sz.mask(), full >> (sz.sign_bit() + 1))
        };
        let overflow = ((s ^ r) & (d ^ r)) >> sz.sign_bit() & 1;
        self.set_arith_flags(r, sz, carry as u16, overflow as u16, extend, true);
        r
    }

    /// `d - s (- x)` at `sz`, setting the flags. `extend`: SUBX/NEGX; `set_x`: false for CMP.
    #[inline(always)]
    pub(crate) fn alu_sub(
        &mut self,
        d: u32,
        s: u32,
        x: u32,
        sz: Sz,
        extend: bool,
        set_x: bool,
    ) -> u32 {
        let (d, s) = (d & sz.mask(), s & sz.mask());
        // The borrow into the top bit: the bit above it for a byte or a word, the wrap-around for a long.
        let (r, borrow) = if sz == Sz::L {
            let t = d.wrapping_sub(s);
            (t.wrapping_sub(x), (d < s) as u32 | (t < x) as u32)
        } else {
            let full = d.wrapping_sub(s).wrapping_sub(x);
            (full & sz.mask(), full >> (sz.sign_bit() + 1) & 1)
        };
        let overflow = ((s ^ d) & (r ^ d)) >> sz.sign_bit() & 1;
        self.set_arith_flags(r, sz, borrow as u16, overflow as u16, extend, set_x);
        r
    }

    /// The flags of an addition or subtraction: `r` the result at `sz`, `carry` and `overflow` 0 or 1.
    #[inline(always)]
    fn set_arith_flags(
        &mut self,
        r: u32,
        sz: Sz,
        carry: u16,
        overflow: u16,
        extend: bool,
        set_x: bool,
    ) {
        let old = self.sr();
        let x = if set_x { carry << 4 } else { old & X };
        let zero = (r == 0) as u16;
        let z = if extend { zero & (old >> 2) } else { zero };
        let n = (r >> sz.sign_bit()) as u16;
        self.set_ccr(x | n << 3 | z << 2 | overflow << 1 | carry);
    }

    #[inline(always)]
    fn alu(&mut self, alu: Alu, d: u32, s: u32, sz: Sz) -> u32 {
        match alu {
            Alu::Add => self.alu_add(d, s, 0, sz, false),
            Alu::Sub => self.alu_sub(d, s, 0, sz, false, true),
        }
    }

    /// ADD/SUB `<ea>,Dn`.
    #[inline(always)]
    pub(crate) fn op_arith<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        alu: Alu,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        let src = self.ea_class(bus, op, sz, class)?;
        let s = self.read_loc(bus, src, sz)?;
        let dn = ((op >> 9) & 7) as usize;
        let v = self.alu(alu, self.d[dn], s, sz);
        self.d[dn] = (self.d[dn] & !sz.mask()) | v;
        let extra = match sz {
            Sz::L if is_reg_or_imm(op, class) => 4,
            Sz::L => 2,
            _ => 0,
        };
        self.prefetch_then_idle(bus, extra)
    }

    /// ADD/SUB `Dn,<ea>` (memory destination).
    #[inline(always)]
    pub(crate) fn op_arith_mem<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        alu: Alu,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        let dst = self.ea_class(bus, op, sz, class)?;
        let d = self.read_loc(bus, dst, sz)?;
        let s = self.d[((op >> 9) & 7) as usize];
        let v = self.alu(alu, d, s, sz);
        self.prefetch_next(bus)?;
        self.write_loc_rmw(bus, dst, sz, v)
    }

    /// ADDA/SUBA: the source (a word sign-extended) on all 32 bits of An; no flags.
    #[inline(always)]
    pub(crate) fn op_arith_a<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        alu: Alu,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        let src = self.ea_class(bus, op, sz, class)?;
        let s = self.read_loc(bus, src, sz)?;
        let s = if sz == Sz::W { sext16(s) } else { s };
        let an = ((op >> 9) & 7) as usize;
        let v = match alu {
            Alu::Add => self.an(an).wrapping_add(s),
            Alu::Sub => self.an(an).wrapping_sub(s),
        };
        self.set_an(an, v);
        let extra = if sz == Sz::W || is_reg_or_imm(op, class) {
            4
        } else {
            2
        };
        self.prefetch_then_idle(bus, extra)
    }

    /// ADDX/SUBX `Dy,Dx` or `-(Ay),-(Ax)`.
    pub(crate) fn op_arith_x<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        alu: Alu,
        sz: Sz,
    ) -> Result<(), Fault> {
        let rx = ((op >> 9) & 7) as usize;
        let ry = (op & 7) as usize;
        let x = self.x_flag();
        if op & 8 == 0 {
            let (d, s) = (self.d[rx], self.d[ry]);
            let v = match alu {
                Alu::Add => self.alu_add(d, s, x, sz, true),
                Alu::Sub => self.alu_sub(d, s, x, sz, true, true),
            };
            self.d[rx] = (self.d[rx] & !sz.mask()) | v;
            self.prefetch_then_idle(bus, if sz == Sz::L { 4 } else { 0 })
        } else {
            // UM Table 8-11: 18 (byte, word) / 30 (long) clocks; the two predecrements share 2 internal clocks.
            self.idle(2);
            self.check_predec_long(ry, sz)?;
            let src = self.ea(bus, 4, ry as u16, sz, true)?;
            let s = self.read_loc_low_first(bus, src, sz)?;
            self.check_predec_long(rx, sz)?;
            let dst = self.ea(bus, 4, rx as u16, sz, true)?;
            let d = self.read_loc_low_first(bus, dst, sz)?;
            let v = match alu {
                Alu::Add => self.alu_add(d, s, x, sz, true),
                Alu::Sub => self.alu_sub(d, s, x, sz, true, true),
            };
            if let (Loc::Mem(a), Sz::L) = (dst, sz) {
                // A long goes out low word first, and the queue is refilled between the two writes.
                let fc = self.data_fc();
                self.bus_write(bus, a.wrapping_add(2), Size::Word, v & 0xFFFF, fc)?;
                self.prefetch_next(bus)?;
                return self.bus_write(bus, a, Size::Word, v >> 16, fc);
            }
            self.prefetch_next(bus)?;
            self.write_loc(bus, dst, sz, v)
        }
    }

    /// ADDX/SUBX `-(An)` on a long read the low word first: at an odd address the fault comes after An has moved
    /// by 2 only, at that word (SingleStepTests).
    fn check_predec_long(&mut self, r: usize, sz: Sz) -> Result<(), Fault> {
        let low = self.an(r).wrapping_sub(2);
        if sz == Sz::L && low & 1 != 0 {
            self.set_an(r, low);
            let fc = self.data_fc();
            return Err(self.fail(FaultKind::Address {
                addr: low,
                write: false,
                fc,
                instruction: false,
            }));
        }
        Ok(())
    }

    /// ADDI/SUBI `#imm,<ea>`.
    #[inline(always)]
    pub(crate) fn op_arith_i<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        alu: Alu,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        let s = self.immediate(bus, sz)?;
        let dst = self.ea_class(bus, op, sz, class)?;
        let d = self.read_loc(bus, dst, sz)?;
        let v = self.alu(alu, d, s, sz);
        if matches!(dst, Loc::D(_)) && sz == Sz::L {
            return self
                .prefetch_then_idle(bus, 4)
                .and_then(|_| self.write_loc_rmw(bus, dst, sz, v));
        }
        self.prefetch_next(bus)?;
        self.write_loc_rmw(bus, dst, sz, v)
    }

    /// ADDQ/SUBQ `#1-8,<ea>`; on an address register the whole 32 bits, without flags.
    #[inline(always)]
    pub(crate) fn op_arith_q<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        alu: Alu,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        // 1-8, 8 encoded as 0.
        let q = ((op as u32 >> 9).wrapping_sub(1) & 7) + 1;
        let dst = self.ea_class(bus, op, sz, class)?;
        if let Loc::A(r) = dst {
            let a = self.an(r);
            let v = match alu {
                Alu::Add => a.wrapping_add(q),
                Alu::Sub => a.wrapping_sub(q),
            };
            self.set_an(r, v);
            // 8 clocks for both sizes: UM Table 8-4, and a Neo Geo BIOS loop timed in FinalBurn Neo. SingleStepTests has 6
            // for .L (`tests/singlestep-expected.md`, "ADDQ.L and SUBQ.L to an address register").
            return self.prefetch_then_idle(bus, 4);
        }
        let d = self.read_loc(bus, dst, sz)?;
        let v = self.alu(alu, d, q, sz);
        if is_dn(op, class) && sz == Sz::L {
            return self
                .prefetch_then_idle(bus, 4)
                .and_then(|_| self.write_loc_rmw(bus, dst, sz, v));
        }
        self.prefetch_next(bus)?;
        self.write_loc_rmw(bus, dst, sz, v)
    }

    /// CMP `<ea>,Dn`.
    #[inline(always)]
    pub(crate) fn op_cmp<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        let src = self.ea_class(bus, op, sz, class)?;
        let s = self.read_loc(bus, src, sz)?;
        self.alu_sub(self.d[((op >> 9) & 7) as usize], s, 0, sz, false, false);
        self.prefetch_then_idle(bus, if sz == Sz::L { 2 } else { 0 })
    }

    /// CMPA: a word source is sign-extended and compared on 32 bits.
    #[inline(always)]
    pub(crate) fn op_cmpa<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        let src = self.ea_class(bus, op, sz, class)?;
        let s = self.read_loc(bus, src, sz)?;
        let s = if sz == Sz::W { sext16(s) } else { s };
        self.alu_sub(self.an(((op >> 9) & 7) as usize), s, 0, Sz::L, false, false);
        self.prefetch_then_idle(bus, 2)
    }

    /// CMPM `(Ay)+,(Ax)+`.
    pub(crate) fn op_cmpm<B: Bus>(&mut self, bus: &mut B, op: u16, sz: Sz) -> Result<(), Fault> {
        let src = self.ea(bus, 3, op & 7, sz, false)?;
        let s = self.read_loc(bus, src, sz)?;
        let dst = self.ea(bus, 3, (op >> 9) & 7, sz, false)?;
        let d = self.read_loc(bus, dst, sz)?;
        self.alu_sub(d, s, 0, sz, false, false);
        self.prefetch_next(bus)
    }

    /// CMPI `#imm,<ea>`.
    #[inline(always)]
    pub(crate) fn op_cmpi<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        let s = self.immediate(bus, sz)?;
        let dst = self.ea_class(bus, op, sz, class)?;
        let d = self.read_loc(bus, dst, sz)?;
        self.alu_sub(d, s, 0, sz, false, false);
        self.prefetch_then_idle(
            bus,
            if is_dn(op, class) && sz == Sz::L {
                2
            } else {
                0
            },
        )
    }

    /// NEG (`0 - d`) and NEGX (`0 - d - X`).
    #[inline(always)]
    pub(crate) fn op_neg<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        sz: Sz,
        extend: bool,
        class: u8,
    ) -> Result<(), Fault> {
        let dst = self.ea_class(bus, op, sz, class)?;
        let d = self.read_loc(bus, dst, sz)?;
        let x = if extend { self.x_flag() } else { 0 };
        let v = self.alu_sub(0, d, x, sz, extend, true);
        if is_dn(op, class) && sz == Sz::L {
            return self
                .prefetch_then_idle(bus, 2)
                .and_then(|_| self.write_loc_rmw(bus, dst, sz, v));
        }
        self.prefetch_next(bus)?;
        self.write_loc_rmw(bus, dst, sz, v)
    }
}
