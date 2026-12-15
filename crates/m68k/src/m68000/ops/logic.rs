//! Logical operations: AND, OR, EOR (register, memory and immediate forms) and NOT (PRM chapter 4).
//!
//! `class` is the class the handler is built for (`opcodes::class`): where the effective address of bits 5-0 is.

use crate::bus::Bus;
use crate::m68000::Timing;
use crate::m68000::cpu::{Cpu, Fault};
use crate::m68000::ea::{Loc, is_dn};
use crate::m68000::opcodes::{Logic, Sz, class};

#[inline(always)]
fn apply(logic: Logic, d: u32, s: u32) -> u32 {
    match logic {
        Logic::And => d & s,
        Logic::Or => d | s,
        Logic::Eor => d ^ s,
    }
}

impl<T: Timing> Cpu<T> {
    /// AND/OR `<ea>,Dn`.
    #[inline(always)]
    pub(crate) fn op_logic<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        logic: Logic,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        let src = self.ea_class(bus, op, sz, class)?;
        let s = self.read_loc(bus, src, sz)?;
        let dn = ((op >> 9) & 7) as usize;
        let v = apply(logic, self.d[dn], s) & sz.mask();
        self.d[dn] = (self.d[dn] & !sz.mask()) | v;
        self.set_logic_flags(v, sz);
        // A data register or an immediate (the source is never an address register).
        let reg_or_imm = match class {
            class::DN | class::IMM => true,
            class::ANY => {
                let (m, r) = ((op >> 3) & 7, op & 7);
                m == 0 || (m == 7 && r == 4)
            }
            _ => false,
        };
        let extra = match sz {
            Sz::L if reg_or_imm => 4,
            Sz::L => 2,
            _ => 0,
        };
        self.prefetch_then_idle(bus, extra)
    }

    /// AND/OR/EOR `Dn,<ea>`; EOR's destination may be a data register.
    #[inline(always)]
    pub(crate) fn op_logic_mem<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        logic: Logic,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        let dst = self.ea_class(bus, op, sz, class)?;
        let d = self.read_loc(bus, dst, sz)?;
        let v = apply(logic, d, self.d[((op >> 9) & 7) as usize]) & sz.mask();
        self.set_logic_flags(v, sz);
        self.prefetch_then_idle(
            bus,
            if is_dn(op, class) && sz == Sz::L {
                4
            } else {
                0
            },
        )?;
        self.write_loc_rmw(bus, dst, sz, v)
    }

    /// ANDI/ORI/EORI `#imm,<ea>`.
    #[inline(always)]
    pub(crate) fn op_logic_i<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        logic: Logic,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        let s = self.immediate(bus, sz)?;
        let dst = self.ea_class(bus, op, sz, class)?;
        let d = self.read_loc(bus, dst, sz)?;
        let v = apply(logic, d, s) & sz.mask();
        self.set_logic_flags(v, sz);
        self.prefetch_then_idle(
            bus,
            if matches!(dst, Loc::D(_)) && sz == Sz::L {
                4
            } else {
                0
            },
        )?;
        self.write_loc_rmw(bus, dst, sz, v)
    }

    #[inline(always)]
    pub(crate) fn op_not<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        sz: Sz,
        class: u8,
    ) -> Result<(), Fault> {
        let dst = self.ea_class(bus, op, sz, class)?;
        let v = !self.read_loc(bus, dst, sz)? & sz.mask();
        self.set_logic_flags(v, sz);
        self.prefetch_then_idle(
            bus,
            if is_dn(op, class) && sz == Sz::L {
                2
            } else {
                0
            },
        )?;
        self.write_loc_rmw(bus, dst, sz, v)
    }
}
