//! Program control: Bcc/BRA/BSR, DBcc, Scc, JMP, JSR, RTS, RTR, RTE, LINK, UNLK (PRM chapter 4).
//!
//! A branch or jump displacement that is already in the prefetch queue is used from there without a new bus
//! cycle; the target is then fetched into an empty queue (two reads). Clock counts: UM Tables 8-9 and 8-10.

use crate::bus::{Bus, Size};
use crate::m68000::Timing;
use crate::m68000::cpu::{Cpu, Fault, FaultKind};
use crate::m68000::ea::{Loc, sext8, sext16};
use crate::m68000::opcodes::{Sz, class};
use crate::m68000::ops::move_::src_field;

/// Condition `cc` (PRM Table 3-19) for the flags N Z V C (bits 3-0 of `nzvc`): a few instructions for a known `cc`.
#[inline(always)]
const fn condition_holds(cc: u16, nzvc: u16) -> bool {
    let (n, z, v, c) = (nzvc & 8 != 0, nzvc & 4 != 0, nzvc & 2 != 0, nzvc & 1 != 0);
    match cc & 0xF {
        0 => true,
        1 => false,
        2 => !c && !z,
        3 => c || z,
        4 => !c,
        5 => c,
        6 => !z,
        7 => z,
        8 => !v,
        9 => v,
        10 => !n,
        11 => n,
        12 => n == v,
        13 => n != v,
        14 => !z && n == v,
        _ => z || n != v,
    }
}

/// For each condition, bit `nzvc` set when it holds for those flags.
const CONDITIONS: [u16; 16] = {
    let mut table = [0u16; 16];
    let mut cc = 0;
    while cc < 16 {
        let mut nzvc = 0;
        while nzvc < 16 {
            if condition_holds(cc, nzvc) {
                table[cc as usize] |= 1 << nzvc;
            }
            nzvc += 1;
        }
        cc += 1;
    }
    table
};

impl<T: Timing> Cpu<T> {
    /// Condition `cc` (PRM Table 3-19, the low 4 bits) against the current flags.
    #[inline(always)]
    pub(crate) fn condition(&self, cc: u16) -> bool {
        (CONDITIONS[(cc & 0xF) as usize] >> (self.sr() & 0xF)) & 1 != 0
    }

    /// An address error for an odd jump target, raised before the instruction stacks anything.
    #[inline(always)]
    pub(crate) fn check_target(&mut self, target: u32) -> Result<(), Fault> {
        if target & 1 == 0 {
            Ok(())
        } else {
            let fc = self.program_fc();
            Err(self.fail(FaultKind::Address {
                addr: target,
                write: false,
                fc,
                instruction: true,
            }))
        }
    }

    /// Continues at `target` with an empty prefetch queue.
    #[inline(always)]
    pub(crate) fn jump_to<B: Bus>(&mut self, bus: &mut B, target: u32) -> Result<(), Fault> {
        self.check_target(target)?;
        self.pc = target;
        self.fill_prefetch(bus)
    }

    /// `idle(n)` then `jump_to(target)`, with the address error's own interval: the clocks of the jump are then added
    /// up only once.
    #[inline(always)]
    fn idle_then_jump<B: Bus>(&mut self, bus: &mut B, n: u32, target: u32) -> Result<(), Fault> {
        if target & 1 != 0 {
            self.idle(n);
            return self.check_target(target);
        }
        self.idle(n);
        self.pc = target;
        self.fill_prefetch(bus)
    }

    /// Bcc and BRA; condition 1 (false) is BSR. `class`: the handler's (`opcodes::class::BRA` ...).
    #[inline(always)]
    pub(crate) fn op_bcc<B: Bus>(&mut self, bus: &mut B, op: u16, class: u8) -> Result<(), Fault> {
        // The condition, known to the handler of a conditional branch.
        let known = class != class::ANY && class >> class::CONDITION_SHIFT != 0;
        let cc = if known {
            (class >> class::CONDITION_SHIFT) as u16
        } else {
            (op >> 8) & 0xF
        };
        let (kind, byte) = match class {
            class::ANY => (
                match cc {
                    0 => class::BRA,
                    1 => class::BSR,
                    _ => class::BCC,
                },
                op & 0xFF != 0,
            ),
            _ => (class & 3, class & class::WORD_DISPLACEMENT == 0),
        };
        let disp = if byte {
            sext8(op as u32)
        } else {
            sext16(self.prefetch()[1] as u32)
        };
        let target = self.pc.wrapping_add(2).wrapping_add(disp);
        if kind == class::BSR {
            let ret = self.pc.wrapping_add(if byte { 2 } else { 4 });
            self.idle(2);
            self.push_long(bus, ret)?;
            return self.jump_to(bus, target);
        }
        let taken = kind == class::BRA
            || if known {
                condition_holds(cc, self.sr())
            } else {
                self.condition(cc)
            };
        if taken {
            return self.idle_then_jump(bus, 2, target);
        }
        self.idle(4);
        if !byte {
            self.extension(bus)?;
        }
        self.prefetch_next(bus)
    }

    /// DBcc Dn,disp: unless the condition holds, Dn.W is decremented and the branch taken until it reaches -1.
    /// `class`: the handler's (`opcodes::class::DBF` or `DBCC`).
    #[inline(always)]
    pub(crate) fn op_dbcc<B: Bus>(&mut self, bus: &mut B, op: u16, class: u8) -> Result<(), Fault> {
        let target = self
            .pc
            .wrapping_add(2)
            .wrapping_add(sext16(self.prefetch()[1] as u32));
        // DBF's condition (false) never holds.
        if class != class::DBF && self.condition((op >> 8) & 0xF) {
            self.idle(4);
            self.extension(bus)?;
            return self.prefetch_next(bus);
        }
        let r = (op & 7) as usize;
        let count = (self.d[r] as u16).wrapping_sub(1);
        self.d[r] = (self.d[r] & 0xFFFF_0000) | count as u32;
        if count != 0xFFFF {
            return self.idle_then_jump(bus, 2, target);
        }
        self.idle(2);
        // UM Table 8-9: 14(3/0) when the count expires: the branch target is fetched and discarded.
        let fc = self.program_fc();
        self.bus_read(bus, target, Size::Word, fc, true)?;
        self.extension(bus)?;
        self.prefetch_next(bus)
    }

    /// Scc: $FF when the condition holds, else $00; a memory operand is read first.
    #[inline(always)]
    pub(crate) fn op_scc<B: Bus>(&mut self, bus: &mut B, op: u16, class: u8) -> Result<(), Fault> {
        let dst = self.ea_class(bus, op, Sz::B, class)?;
        let set = self.condition((op >> 8) & 0xF);
        let mut extra = if set { 2 } else { 0 };
        if let Loc::Mem(_) = dst {
            self.read_loc(bus, dst, Sz::B)?;
            extra = 0;
        }
        self.prefetch_then_idle(bus, extra)?;
        self.write_loc(bus, dst, Sz::B, if set { 0xFF } else { 0 })
    }

    /// The target of JMP/JSR: the first extension word comes from the queue without a bus cycle. Returns the
    /// target and the address of the next instruction.
    fn jump_target<B: Bus>(&mut self, bus: &mut B, op: u16) -> Result<(u32, u32), Fault> {
        let (m, r) = src_field(op);
        let ext = self.prefetch()[1] as u32;
        let next = self.pc.wrapping_add(2);
        Ok(match (m, r) {
            (2, _) => (self.an(r as usize), next),
            (5, _) => {
                self.idle(2);
                (
                    self.an(r as usize).wrapping_add(sext16(ext)),
                    next.wrapping_add(2),
                )
            }
            (6, _) => {
                self.idle(6);
                (
                    self.index_target(self.an(r as usize), ext),
                    next.wrapping_add(2),
                )
            }
            (7, 0) => {
                self.idle(2);
                (sext16(ext), next.wrapping_add(2))
            }
            (7, 1) => {
                let fc = self.program_fc();
                let lo = self.bus_read(bus, self.pc.wrapping_add(4), Size::Word, fc, true)?;
                (ext << 16 | lo, next.wrapping_add(4))
            }
            (7, 2) => {
                self.idle(2);
                (next.wrapping_add(sext16(ext)), next.wrapping_add(2))
            }
            _ => {
                self.idle(6);
                (self.index_target(next, ext), next.wrapping_add(2))
            }
        })
    }

    /// `base + Xn + d8` from a brief extension word (PRM 2.2.7).
    fn index_target(&self, base: u32, ext: u32) -> u32 {
        let r = ((ext >> 12) & 7) as usize;
        let x = if ext & 0x8000 != 0 {
            self.an(r)
        } else {
            self.d[r]
        };
        let x = if ext & 0x0800 != 0 { x } else { sext16(x) };
        base.wrapping_add(x).wrapping_add(sext8(ext))
    }

    pub(crate) fn op_jmp<B: Bus>(&mut self, bus: &mut B, op: u16) -> Result<(), Fault> {
        let (target, _) = self.jump_target(bus, op)?;
        self.jump_to(bus, target)
    }

    pub(crate) fn op_jsr<B: Bus>(&mut self, bus: &mut B, op: u16) -> Result<(), Fault> {
        let (target, ret) = self.jump_target(bus, op)?;
        self.check_target(target)?;
        // The first word of the target is fetched before the return address is stacked (SingleStepTests).
        self.pc = target;
        let fc = self.program_fc();
        self.prefetch[0] = self.bus_read(bus, target, Size::Word, fc, true)? as u16;
        self.push_long(bus, ret)?;
        self.prefetch[1] = self.bus_read(bus, target.wrapping_add(2), Size::Word, fc, true)? as u16;
        Ok(())
    }

    pub(crate) fn pop_long<B: Bus>(&mut self, bus: &mut B) -> Result<u32, Fault> {
        let sp = self.a7();
        let v = self.read_mem(bus, sp, Sz::L)?;
        self.set_a7(sp.wrapping_add(4));
        Ok(v)
    }

    pub(crate) fn op_rts<B: Bus>(&mut self, bus: &mut B) -> Result<(), Fault> {
        let target = self.pop_long(bus)?;
        self.jump_to(bus, target)
    }

    /// The status word and the PC from the stack, in the order the chip reads them: the PC's high word, the status
    /// word, the PC's low word (SingleStepTests).
    fn pop_status_and_pc<B: Bus>(&mut self, bus: &mut B) -> Result<(u16, u32), Fault> {
        let sp = self.a7();
        let hi = self.read_mem(bus, sp.wrapping_add(2), Sz::W)?;
        let status = self.read_mem(bus, sp, Sz::W)? as u16;
        let lo = self.read_mem(bus, sp.wrapping_add(4), Sz::W)?;
        self.set_a7(sp.wrapping_add(6));
        Ok((status, hi << 16 | lo))
    }

    /// RTR: the condition codes, then the PC, from the stack.
    pub(crate) fn op_rtr<B: Bus>(&mut self, bus: &mut B) -> Result<(), Fault> {
        let (ccr, target) = self.pop_status_and_pc(bus)?;
        self.set_sr((self.sr() & 0xFF00) | (ccr & 0x1F));
        self.jump_to(bus, target)
    }

    /// RTE: SR and PC from the supervisor stack, then SR takes effect (and may switch to the user stack).
    pub(crate) fn op_rte<B: Bus>(&mut self, bus: &mut B) -> Result<(), Fault> {
        let (sr, target) = self.pop_status_and_pc(bus)?;
        self.set_sr(sr);
        self.jump_to(bus, target)
    }

    /// LINK An,#d16: push An, An = SP, SP += d16.
    pub(crate) fn op_link<B: Bus>(&mut self, bus: &mut B, op: u16) -> Result<(), Fault> {
        let r = (op & 7) as usize;
        let d = sext16(self.extension(bus)? as u32);
        let value = self.an(r);
        let sp = self.a7().wrapping_sub(4);
        self.set_a7(sp);
        self.write_mem(bus, sp, Sz::L, if r == 7 { sp } else { value })?;
        self.set_an(r, sp);
        self.set_a7(sp.wrapping_add(d));
        self.prefetch_next(bus)
    }

    /// UNLK An: SP = An, then An is popped.
    pub(crate) fn op_unlk<B: Bus>(&mut self, bus: &mut B, op: u16) -> Result<(), Fault> {
        let r = (op & 7) as usize;
        let sp = self.an(r);
        let v = self.read_mem(bus, sp, Sz::L)?;
        self.set_a7(sp.wrapping_add(4));
        self.set_an(r, v);
        self.prefetch_next(bus)
    }
}
