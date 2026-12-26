//! Which instructions are translated, and by what. The first arm that fits decides.
use super::{A, Builder, CV, D, Emitter, NZ, Reg, V, X, ZERO};
use crate::jit68k::region::classic;

/// An instruction's first word, and what its fields are in most of them.
#[derive(Clone, Copy)]
pub(super) struct Opcode {
    pub(super) op: u32,
    /// The effective address, of the lowest six bits.
    pub(super) ea: u32,
    /// 0 for a byte, 1 for a word, 2 for a long.
    pub(super) size: u32,
    /// The highest four bits.
    pub(super) group: u32,
    /// Of bits 9 to 11, 1 to 8.
    pub(super) count: u32,
    /// The data register and the address register of the lowest three bits.
    pub(super) r: Reg,
    pub(super) ar: Reg,
    /// Those of bits 9 to 11.
    pub(super) dn: Reg,
    pub(super) an: Reg,
}

impl Opcode {
    fn new(op: u32) -> Self {
        Self {
            op,
            ea: op & 63,
            size: (op >> 6) & 3,
            group: op >> 12,
            count: ((op >> 9).wrapping_sub(1) & 7) + 1,
            r: D.at(op),
            ar: A.at(op),
            dn: D.at(op >> 9),
            an: A.at(op >> 9),
        }
    }
}

impl Builder<'_> {
    /// Translates one instruction. `None` leaves it to the interpreter.
    pub(super) fn lower(&mut self) -> Option<()> {
        let i = Opcode::new(self.fetch()?);
        let Opcode { op, ea, size, .. } = i;
        if self.classic.is_some() {
            self.cost += classic::internal(op)?;
            if (32..40).contains(&ea)
                && (matches!(i.group, 0 | 5)
                    || op >> 8 == 0x42
                    || matches!(i.group, 8 | 9 | 11 | 12 | 13) && size != 3 && op & 256 != 0)
            {
                self.cost += 2;
            }
        }
        match op {
            // These pay for themselves, and what follows is not in line with them.
            0x4e75 | 0x4e90..=0x4e97 | 0x4ed0..=0x4ed7 | 0x4efb => return self.indirect_jump(i),
            0x6000..=0x6fff => return self.conditional_branch(i),
            0x51c8..=0x51cf | 0x57c8..=0x57cf => return self.loop_branch(i),
            _ if self.end == 0x4000
                && op & 0xf1f8 == 0x20d8
                && i.ar != i.an
                && self.peek(self.next) == Some(op) =>
            {
                self.repeated_moves(i);
                return Some(());
            }
            0x4e71 => {}
            0x44fc if self.classic.is_some() => self.move_to_flags()?,
            0x48e7 | 0x4cdf => self.movem(op)?,
            0x48e8..=0x48ef | 0x4ce8..=0x4cef if self.classic.is_some() => self.movem(op)?,
            0x48c0..=0x48c7 => {
                self.sx(i.r, i.r, 1);
                self.nz(i.r, 2);
            }
            0x0839 if self.classic.is_some() && self.reads_status() => self.test_status()?,
            0x5ac0..=0x5ac7 => self.set_if_plus(i.r),
            0x50c0..=0x50ff if ea < 8 || (16..=57).contains(&ea) => self.set_true(i)?,
            0x4ac0..=0x4ac7 => {
                self.nz(i.r, 0);
                self.ori(i.r, i.r, 0x80);
            }
            0x4ad0..=0x4ad7 => self.test_and_set(ea)?,
            0x487a => self.push_relative()?,
            0x4840..=0x4847 => {
                self.rori(i.r, i.r, 16);
                self.nz(i.r, 2);
            }
            0x4880..=0x4887 => {
                self.sx(V, i.r, 0);
                self.merge(i.r, V, 1);
                self.nz(V, 1);
            }
            0x7000..=0x7fff if op & 0x100 == 0 => self.move_quick(i),
            0x1000..=0x3fff => self.move_data(i)?,
            0x4000..=0x4fff => self.lower_unary(i)?,
            0xe000..=0xefff => self.lower_shift(i)?,
            _ => self.lower_operation(i)?,
        }
        self.charge();
        self.straight = true;
        Some(())
    }

    /// LEA, TST, CLR, NEG and NOT.
    fn lower_unary(&mut self, i: Opcode) -> Option<()> {
        let Opcode {
            op, ea, size, r, ..
        } = i;
        if op & 0xf1c0 == 0x41c0 && matches!(ea, 16..=23 | 40..=59) {
            self.addr(ea, 2)?;
            self.mov(i.an, super::EA);
            return Some(());
        }
        if size == 3 {
            return None;
        }
        match op >> 8 {
            0x4a => self.test(i),
            0x42 => self.clear(i),
            0x44 | 0x46 if ea < 8 && (size < 2 || self.classic.is_none()) => {
                if op & 0x200 == 0 {
                    self.math(ZERO, r, size, true, false);
                } else {
                    self.not(V, r);
                    self.nz(V, size);
                }
                self.merge(r, V, size);
                Some(())
            }
            _ => None,
        }
    }

    fn lower_shift(&mut self, i: Opcode) -> Option<()> {
        let Opcode { op, size, r, .. } = i;
        match op {
            _ if op & 0xfff8 == 0xe210 => self.rotate_extended(r),
            _ if op & 0xfff8 == 0xe340 => {
                self.math(r, r, 1, false, false);
                self.merge(r, V, 1);
            }
            _ if matches!(op & 0xf1f8, 0xe198 | 0xe158 | 0xe058) => self.rotate(i),
            _ if self.classic.is_none() && op & 0xf138 == 0xe028 && size < 2 => {
                self.shift_by_register(i);
            }
            _ if op & 0xf1f8 == 0xe040 || op & 0xf038 == 0xe008 && size < 3 => self.shift(i),
            _ => return None,
        }
        Some(())
    }

    /// The operations on two operands.
    fn lower_operation(&mut self, i: Opcode) -> Option<()> {
        let Opcode {
            op,
            ea,
            size,
            group,
            ..
        } = i;
        let is_binary = matches!(group, 8 | 9 | 11 | 12 | 13);
        match op {
            _ if matches!(op & 0xf138, 0xd100 | 0x9100) && size < 2 => {
                self.extended(i.dn, i.r, size, group == 9);
            }
            _ if op & 0xf1f8 == 0xc188 => self.exchange(i.ar, i.dn),
            _ if group == 11 && size == 3 => {
                let size = if op & 256 == 0 { 1 } else { 2 };
                self.read(ea, size)?;
                self.advance(ea, size);
                self.sx(V, V, size);
                self.math(i.an, V, 2, true, true);
            }
            _ if op & 0xf1f8 == 0xc140 => self.exchange(i.r, i.dn),
            _ if op & 0xf1f8 == 0xc148 => self.exchange(i.ar, i.an),
            _ if (op & 0xf100 == 0x0100 || op & 0xff00 == 0x0800)
                && (ea < 8 || (16..=57).contains(&ea) || size == 0 && (58..=59).contains(&ea)) =>
            {
                self.bit(i)?;
            }
            _ if op & 0xf1f8 == 0xb1a8
                && self.is_large()
                && (self.ram_base == 0 || self.is_high()) =>
            {
                self.exclusive_or_long(i)?;
            }
            _ if (16..=57).contains(&ea)
                && size < 3
                && (group == 5
                    || is_binary && op & 256 != 0
                    || matches!(op >> 8, 0 | 2 | 4 | 6 | 10 | 12)) =>
            {
                self.on_memory(i)?;
            }
            _ if group == 5 && size < 3 && ea < 16 => self.quick(i)?,
            _ if matches!(group, 9 | 13) && size == 3 => self.sum_address(i)?,
            _ if group == 11 && ea == 60 && op & 256 == 0 => {
                let value = self.constant(size)?;
                self.math_imm(i.dn, value, size, true, true);
            }
            _ if is_binary && size != 3 && op & 256 == 0 => self.on_register(i)?,
            _ if group == 11 && size < 3 && ea < 8 => {
                self.xor(V, i.r, i.dn);
                self.nz(V, size);
                self.merge(i.r, V, size);
            }
            _ if group == 0 && op & 0x138 == 0 && op >> 8 != 8 && op >> 8 != 14 && size < 3 => {
                self.immediate(i)?;
            }
            _ => return None,
        }
        Some(())
    }

    fn exchange(&mut self, one: Reg, other: Reg) {
        self.mov(V, one);
        self.mov(one, other);
        self.mov(other, V);
    }

    // MOVE #imm,CCR updates all five flags without touching
    // the interrupt mask. Match the packed frame on entry.
    fn move_to_flags(&mut self) -> Option<()> {
        let ccr = self.fetch()? & 31;
        self.li(X, ccr >> 4);
        self.li(CV, (ccr & 3) | ((ccr & 8) << 28));
        self.li(NZ, !ccr & 4);
        Some(())
    }
}
