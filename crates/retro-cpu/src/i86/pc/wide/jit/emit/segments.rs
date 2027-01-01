use super::super::super::{CS, ES, Mode, x32};
use super::super::BASE_SHIFT;
use super::address::segment_slot;
use super::{
    A, B, Builder, D, DS, E, Emitter, FRAME, Flow, GPR, Halt, LEFT, LIMIT, Location, Long, NEXT,
    RAM, SP, SS, T, Test, Wide, Word, frame,
};
use Location::{Packed, Register};

impl Builder {
    pub(super) fn read_segment(&mut self, pc: &Wide, slot: u32) {
        if pc.width() == Long {
            self.lhu(A, FRAME, slot);
        } else {
            self.lw(A, FRAME, slot);
            self.srli(A, A, 4);
        }
    }

    pub(super) fn write_segment(&mut self, pc: &Wide, slot: u32) -> Result<(), Halt> {
        if super::super::flat_data(pc)
            && (Some(slot) == segment_slot(DS) || Some(slot) == segment_slot(SS))
        {
            return Err(Halt::Refused);
        }
        self.zext_h(A, A);
        if let Mode::Flat(ext) = &pc.mode {
            let bases = if ext.is_x32() {
                &x32::BASES[..]
            } else {
                ext.bases()
            };
            self.li(
                D,
                if ext.is_x32() {
                    x32::CODE << BASE_SHIFT
                } else {
                    0
                },
            );
            for &(selector, base) in bases {
                self.xori(T, A, u32::from(selector));
                let skip = self.code.hole();
                self.li(D, base << BASE_SHIFT);
                self.code.branch_here(skip, Test::Ne, T, super::Z);
            }
            self.or(A, A, D);
        } else {
            self.slli(A, A, 4);
        }
        self.sw(A, FRAME, slot);
        if self.registers == super::Registers::Words {
            if Some(slot) == segment_slot(DS) {
                self.cache_segment(pc, super::DATA_BASE);
            } else if Some(slot) == segment_slot(SS) {
                self.cache_segment(pc, super::STACK_BASE);
            }
        }
        Ok(())
    }

    fn cache_segment(&mut self, pc: &Wide, base: super::Reg) {
        // The selector and any stack pop are already committed. A segment
        // too short for the last word must resume at the next instruction.
        self.li(T, 1u32 << u16::BITS);
        self.add(T, T, A);
        let fits = self.code.hole();
        self.li(NEXT, pc.ip);
        self.addi(LEFT, LEFT, -1);
        self.jump_to(self.exit);
        self.code.branch_here(fits, Test::Ltu, T, LIMIT);
        self.lw(T, FRAME, frame::offset(frame::WORD_BANKS));
        self.srli(D, A, u16::BITS);
        self.add(base, RAM, A);
        self.bset(T, T, D);
        self.sw(T, FRAME, frame::offset(frame::WORD_BANKS));
    }

    pub(super) fn segment_stack(&mut self, pc: &Wide, op: u8) -> Result<(), Halt> {
        if pc.width() != Word && op == 0x0e {
            return Err(Halt::Refused);
        }
        let seg = usize::from(op >> 3);
        if seg == CS {
            self.li(A, u32::from(pc.seg[CS]));
            self.push_value(pc, A);
        } else {
            let slot = segment_slot(seg).ok_or(Halt::Refused)?;
            if op & 1 == 0 {
                self.read_segment(pc, slot);
                self.push_value(pc, A);
            } else {
                self.pop_value(pc, A, 0);
                self.write_segment(pc, slot)?;
            }
        }
        Ok(())
    }

    pub(super) fn far_load(&mut self, pc: &mut Wide, op: u8) -> Result<(), Halt> {
        let m = pc.byte()?;
        if m >= 192 {
            return Err(Halt::Refused);
        }
        let seg = self.offset(pc, m)?;
        self.linear(pc, seg);
        let d = pc.p.data;
        // Check the whole pointer before committing either register.
        self.addi(T, LIMIT, -(d.bytes() as i32) - 1);
        self.require(Test::Ltu, E, T);
        self.add(E, RAM, E);
        self.read(A, Packed, d);
        self.addi(E, E, d.bytes());
        self.read(B, Packed, Word);
        let slot = segment_slot(if op == 0xc4 { ES } else { DS }).ok_or(Halt::Refused)?;
        self.write(Register(usize::from(m >> 3 & 7)), d, A);
        self.mov(A, B);
        self.write_segment(pc, slot)?;
        Ok(())
    }

    pub(super) fn far_transfer(&mut self, pc: &mut Wide, op: u8) -> Result<Flow, Halt> {
        if pc.width() != Word || pc.p.data != Word {
            return Err(Halt::Refused);
        }
        let call = op == 0x9a;
        self.mov(D, GPR[SP]);
        if call {
            self.addi(D, D, -4);
        }
        self.zext_h(E, D);
        // Two separate stack operations can wrap SP between words.
        // Only combine them if the second word is contiguous.
        self.li(T, 0xfffe);
        self.require(Test::Ltu, E, T);
        self.linear(pc, SS);
        self.checked_pointer(Long, call, Packed);
        if call {
            let target = pc.fetch(Word)?;
            let selector = pc.fetch(Word)?;
            self.li(A, pc.ip | (u32::from(pc.seg[CS]) << 16));
            self.write(Packed, Long, A);
            self.li(NEXT, target);
            self.li(B, selector);
        } else {
            let extra = if op == 0xca { pc.fetch(Word)? } else { 0 };
            self.read(A, Packed, Long);
            self.zext_h(NEXT, A);
            self.srli(B, A, 16);
            self.plus(D, 4 + extra);
        }
        self.write(Register(SP), Word, D);
        self.sw(B, FRAME, frame::offset(frame::ENTRY));
        self.addi(LEFT, LEFT, -1);
        self.jump_to(self.exit);
        Ok(Flow::Transferred)
    }
}
