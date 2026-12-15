//! Effective addresses (PRM 2.2): where an operand lives, and reading and writing it.
//!
//! Timing (UM Table 8-1): extension words come through the prefetch queue (4 clocks each); `-(An)` and the two
//! indexed modes spend 2 internal clocks computing the address, except `-(An)` as a MOVE destination.

use crate::bus::{Bus, Size};
use crate::m68000::Timing;
use crate::m68000::cpu::{Cpu, Fault};
use crate::m68000::opcodes::{Sz, class};

/// Where an operand lives once its effective address is computed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Loc {
    D(usize),
    A(usize),
    Mem(u32),
    Imm(u32),
}

/// Whether the effective address (bits 5-0) of `op`, whose handler is built for `class`, is a data register.
#[inline(always)]
pub(crate) fn is_dn(op: u16, class: u8) -> bool {
    match class {
        class::DN => true,
        class::ANY => (op >> 3) & 7 == 0,
        _ => false,
    }
}

/// Whether the effective address (bits 5-0) of `op`, whose handler is built for `class`, is a register or an immediate
/// (UM: "8 if the effective address is register direct or immediate" for the long forms).
#[inline(always)]
pub(crate) fn is_reg_or_imm(op: u16, class: u8) -> bool {
    match class {
        class::DN | class::AN | class::IMM => true,
        class::ANY => {
            let (mode, reg) = ((op >> 3) & 7, op & 7);
            mode <= 1 || (mode == 7 && reg == 4)
        }
        _ => false,
    }
}

#[inline(always)]
pub(crate) fn sext8(v: u32) -> u32 {
    v as u8 as i8 as i32 as u32
}

#[inline(always)]
pub(crate) fn sext16(v: u32) -> u32 {
    v as u16 as i16 as i32 as u32
}

impl<T: Timing> Cpu<T> {
    /// Computes the effective address of field (`mode`, `reg`) for an operand of size `sz`, consuming extension
    /// words and applying `(An)+`/`-(An)` (a byte on A7 moves it by 2, PRM 2.2.4). `move_dst`: the destination of
    /// a MOVE, whose `-(An)` costs no extra clocks.
    #[inline(never)]
    pub(crate) fn ea<B: Bus>(
        &mut self,
        bus: &mut B,
        mode: u16,
        reg: u16,
        sz: Sz,
        move_dst: bool,
    ) -> Result<Loc, Fault> {
        Ok(match mode {
            0 => Loc::D(reg as usize),
            1 => Loc::A(reg as usize),
            7 if reg >= 4 => Loc::Imm(self.immediate(bus, sz)?),
            _ => Loc::Mem(self.ea_mem(bus, mode, reg, sz, move_dst)?),
        })
    }

    /// The operand of an instruction whose handler is built for `class` (`opcodes::class`): from the opcode's bits 5-0
    /// as `ea` computes it, the mode known when the class says it.
    #[inline(always)]
    pub(crate) fn ea_class<B: Bus>(
        &mut self,
        bus: &mut B,
        op: u16,
        sz: Sz,
        class: u8,
    ) -> Result<Loc, Fault> {
        let (mode, reg) = ((op >> 3) & 7, op & 7);
        match class {
            class::DN => Ok(Loc::D(reg as usize)),
            class::AN => Ok(Loc::A(reg as usize)),
            class::IMM => Ok(Loc::Imm(self.immediate(bus, sz)?)),
            class::MEM => Ok(Loc::Mem(self.ea_mem(bus, mode, reg, sz, false)?)),
            class::ANY => self.ea(bus, mode, reg, sz, false),
            // One memory mode: computed here.
            _ => {
                let (mode, reg) = class::mode_of(class, reg);
                Ok(Loc::Mem(self.ea_address(bus, mode, reg, sz, false)?))
            }
        }
    }

    /// The address of a memory operand (modes 2-6 and 7 with register 0-3), as `ea` computes it.
    #[inline(never)]
    pub(crate) fn ea_mem<B: Bus>(
        &mut self,
        bus: &mut B,
        mode: u16,
        reg: u16,
        sz: Sz,
        move_dst: bool,
    ) -> Result<u32, Fault> {
        self.ea_address(bus, mode, reg, sz, move_dst)
    }

    /// `ea_mem` itself, for a handler that knows the mode.
    #[inline(always)]
    pub(crate) fn ea_address<B: Bus>(
        &mut self,
        bus: &mut B,
        mode: u16,
        reg: u16,
        sz: Sz,
        move_dst: bool,
    ) -> Result<u32, Fault> {
        let r = reg as usize;
        Ok(match mode {
            2 => self.an(r),
            3 => {
                let step = if sz == Sz::B && r == 7 { 2 } else { sz.bytes() };
                let a = self.an(r);
                self.set_an(r, a.wrapping_add(step));
                a
            }
            4 => {
                if !move_dst {
                    self.idle(2);
                }
                let step = if sz == Sz::B && r == 7 { 2 } else { sz.bytes() };
                let a = self.an(r).wrapping_sub(step);
                self.set_an(r, a);
                a
            }
            5 => {
                let d = sext16(self.extension(bus)? as u32);
                self.an(r).wrapping_add(d)
            }
            6 => {
                let base = self.an(r);
                self.indexed(bus, base)?
            }
            _ => match reg {
                0 => sext16(self.extension(bus)? as u32),
                1 => {
                    let hi = self.extension(bus)? as u32;
                    let lo = self.extension(bus)? as u32;
                    hi << 16 | lo
                }
                2 => {
                    let base = self.pc.wrapping_add(2);
                    let d = sext16(self.extension(bus)? as u32);
                    base.wrapping_add(d)
                }
                _ => {
                    let base = self.pc.wrapping_add(2);
                    self.indexed(bus, base)?
                }
            },
        })
    }

    /// `(d8,base,Xn)`: the brief extension word (PRM 2.2.7): D/A in bit 15, register in 14-12, W/L in 11, d8 in 7-0.
    #[inline(always)]
    fn indexed<B: Bus>(&mut self, bus: &mut B, base: u32) -> Result<u32, Fault> {
        // The index is added while the queue refills (SingleStepTests): the 2 internal clocks come first.
        let ext = self.extension_after(bus, 2)? as u32;
        let r = ((ext >> 12) & 7) as usize;
        let x = if ext & 0x8000 != 0 {
            self.an(r)
        } else {
            self.d[r]
        };
        let x = if ext & 0x0800 != 0 { x } else { sext16(x) };
        Ok(base.wrapping_add(x).wrapping_add(sext8(ext)))
    }

    /// The immediate operand of size `sz` from the extension words (a byte is the low half of a word).
    #[inline(always)]
    pub(crate) fn immediate<B: Bus>(&mut self, bus: &mut B, sz: Sz) -> Result<u32, Fault> {
        Ok(match sz {
            Sz::B => self.extension(bus)? as u32 & 0xFF,
            Sz::W => self.extension(bus)? as u32,
            Sz::L => {
                let hi = self.extension(bus)? as u32;
                hi << 16 | self.extension(bus)? as u32
            }
        })
    }

    #[inline(always)]
    pub(crate) fn read_loc<B: Bus>(&mut self, bus: &mut B, loc: Loc, sz: Sz) -> Result<u32, Fault> {
        Ok(match loc {
            Loc::D(r) => self.d[r] & sz.mask(),
            Loc::A(r) => self.an(r) & sz.mask(),
            Loc::Imm(v) => v,
            Loc::Mem(a) => self.read_mem(bus, a, sz)?,
        })
    }

    /// Like `read_loc`, but a long in memory is read low word first (ADDX/SUBX on `-(An)`).
    pub(crate) fn read_loc_low_first<B: Bus>(
        &mut self,
        bus: &mut B,
        loc: Loc,
        sz: Sz,
    ) -> Result<u32, Fault> {
        match (loc, sz) {
            (Loc::Mem(a), Sz::L) => {
                let fc = self.data_fc();
                let lo = self.bus_read(bus, a.wrapping_add(2), Size::Word, fc, false)?;
                let hi = self.bus_read(bus, a, Size::Word, fc, false)?;
                Ok(hi << 16 | lo)
            }
            _ => self.read_loc(bus, loc, sz),
        }
    }

    /// Writes `v` (its low `sz` bits); a data register keeps its other bits, an address register takes all 32.
    #[inline(always)]
    pub(crate) fn write_loc<B: Bus>(
        &mut self,
        bus: &mut B,
        loc: Loc,
        sz: Sz,
        v: u32,
    ) -> Result<(), Fault> {
        match loc {
            Loc::D(r) => self.d[r] = (self.d[r] & !sz.mask()) | (v & sz.mask()),
            Loc::A(r) => self.set_an(r, v),
            Loc::Mem(a) => self.write_mem(bus, a, sz, v)?,
            Loc::Imm(_) => unreachable!("an immediate is never a destination"),
        }
        Ok(())
    }

    /// A data read of `sz` at `addr`: a long is two word cycles, high word first.
    #[inline(always)]
    pub(crate) fn read_mem<B: Bus>(
        &mut self,
        bus: &mut B,
        addr: u32,
        sz: Sz,
    ) -> Result<u32, Fault> {
        let fc = self.data_fc();
        Ok(match sz {
            Sz::B => self.bus_read(bus, addr, Size::Byte, fc, false)?,
            Sz::W => self.bus_read(bus, addr, Size::Word, fc, false)?,
            Sz::L => {
                let hi = self.bus_read(bus, addr, Size::Word, fc, false)?;
                let lo = self.bus_read(bus, addr.wrapping_add(2), Size::Word, fc, false)?;
                hi << 16 | lo
            }
        })
    }

    /// A data write of `sz` at `addr`: a long is two word cycles, high word first.
    #[inline(always)]
    pub(crate) fn write_mem<B: Bus>(
        &mut self,
        bus: &mut B,
        addr: u32,
        sz: Sz,
        v: u32,
    ) -> Result<(), Fault> {
        let fc = self.data_fc();
        match sz {
            Sz::B => self.bus_write(bus, addr, Size::Byte, v & 0xFF, fc),
            Sz::W => self.bus_write(bus, addr, Size::Word, v & 0xFFFF, fc),
            Sz::L => {
                self.bus_write(bus, addr, Size::Word, v >> 16, fc)?;
                self.bus_write(bus, addr.wrapping_add(2), Size::Word, v & 0xFFFF, fc)
            }
        }
    }

    /// The write that ends a read-modify-write instruction: a long goes out low word first (SingleStepTests).
    #[inline(always)]
    pub(crate) fn write_loc_rmw<B: Bus>(
        &mut self,
        bus: &mut B,
        loc: Loc,
        sz: Sz,
        v: u32,
    ) -> Result<(), Fault> {
        match (loc, sz) {
            (Loc::Mem(a), Sz::L) => {
                let fc = self.data_fc();
                self.bus_write(bus, a.wrapping_add(2), Size::Word, v & 0xFFFF, fc)?;
                self.bus_write(bus, a, Size::Word, v >> 16, fc)
            }
            _ => self.write_loc(bus, loc, sz, v),
        }
    }

    /// N and Z from `v` at `sz`; V and C cleared; X kept (MOVE, TST, CLR and the logical operations).
    #[inline(always)]
    pub(crate) fn set_logic_flags(&mut self, v: u32, sz: Sz) {
        let v = v & sz.mask();
        let n = (v >> sz.sign_bit()) as u16;
        let z = (v == 0) as u16;
        self.set_ccr((self.sr() & 0x10) | n << 3 | z << 2);
    }
}
