//! The instructions that move data, and those that look at one operand.
use super::{
    Alu, Builder, CV, EA, Emitter, LEFT, NZ, Predicate, Reg, SP, STEPS, Shift, T, Test, V, ZERO,
    address::in_page, lower::Opcode, signed_byte, signed_half,
};
use crate::jit68k::region::{GENIUS_RAM, GENIUS_ROM_WAIT};

impl Builder<'_> {
    pub(super) fn move_quick(&mut self, i: Opcode) {
        let value = signed_byte(i.op);
        self.li(i.dn, value);
        self.nz(i.dn, 2);
        self.predicate = Some((self.next, Predicate::MoveQuick(i.dn, value)));
    }

    pub(super) fn repeated_moves(&mut self, i: Opcode) {
        let mut n = 2;
        while n < 16 && self.peek(self.pc + 2 * n) == Some(i.op) {
            n += 1;
        }
        self.copies(i.ar, i.an, n);
    }

    /// MOVE and MOVEA.
    pub(super) fn move_data(&mut self, i: Opcode) -> Option<()> {
        let ea = i.ea;
        let size = match i.group {
            1 => 0,
            2 => 2,
            _ => 1,
        };
        let dest = ((i.op >> 3) & 56) | ((i.op >> 9) & 7);
        // A memory-to-memory MOVE copies bytes unchanged. Convert
        // only the flags, after both address checks have succeeded.
        let raw = size != 0 && (16..60).contains(&ea) && (16..=57).contains(&dest);
        let source = if self.genius() && self.rom && self.book_read(i.op) {
            // The opening book is in low ROM. Check the live
            // address for each load, including direct entry at
            // the second MOVE. RAM and odd words use the bus.
            self.require_in(i.ar, in_page(18, size, 0));
            self.lw(EA, SP, 60);
            self.add(EA, EA, i.ar);
            self.point(0, false);
            self.load(size);
            self.cost += GENIUS_ROM_WAIT;
            V
        } else if raw {
            self.read_memory(ea, size)?;
            self.load_raw(size);
            V
        } else if ea < 8 {
            i.r
        } else {
            self.read(ea, size)?;
            V
        };
        match dest {
            0..=7 => self.move_to_data(i.dn, source, ea, size),
            8..=15 if size != 0 => {
                self.advance(ea, size);
                self.sx(i.an, source, size);
            }
            16..=57 => {
                if (24..40).contains(&ea) && (ea & 7 == dest & 7 || dest >= 48) {
                    return None;
                }
                self.operand(dest, size, true)?;
                if raw {
                    self.store_raw(size, V);
                    self.rev8(NZ, V);
                    if size == 1 {
                        self.srai(NZ, NZ, 16);
                    }
                    self.nz(NZ, 2);
                } else {
                    self.write_from(size, source);
                    self.nz(source, size);
                }
                self.advance(ea, size);
                self.advance(dest, size);
            }
            _ => return None,
        }
        Some(())
    }

    fn move_to_data(&mut self, dn: Reg, source: Reg, ea: u32, size: u32) {
        if size == 1
            && ea == 45
            && let Some(anchor) = self.anchor
        {
            return self.word_sum(anchor, dn);
        }
        self.advance(ea, size);
        if ea >= 16 {
            self.merge_clean(dn, V, size);
            // N and Z depend only on the loaded field. Avoid
            // waiting for the merge. A later guard can recover
            // the flags from Dn after V has been reused.
            self.nz_from(V, size, dn);
        } else {
            self.merge(dn, source, size);
            self.nz(dn, size);
        }
    }

    pub(super) fn test(&mut self, i: Opcode) -> Option<()> {
        let (ea, size) = (i.ea, i.size);
        if ea < 8 {
            self.nz(i.r, size);
        } else if size == 0 && (16..60).contains(&ea) {
            // TST.B needs only a sign-extended value. Load it into
            // the flags register directly, even across a guard.
            self.read_memory(ea, 0)?;
            self.lb(NZ, self.memory, self.displacement);
            self.cost += 4;
            self.advance(ea, 0);
            self.nz(NZ, 2);
        } else {
            self.read(ea, size)?;
            self.advance(ea, size);
            self.nz(V, size);
        }
        Some(())
    }

    pub(super) fn clear(&mut self, i: Opcode) -> Option<()> {
        let (ea, size) = (i.ea, i.size);
        if ea < 8 {
            self.merge(i.r, ZERO, size);
        } else if ea <= 57 {
            self.operand(ea, size, true)?;
            self.mov(V, ZERO);
            self.write(size);
            self.advance(ea, size);
        } else {
            return None;
        }
        self.nz(ZERO, 2);
        Some(())
    }

    /// PEA d16(PC).
    pub(super) fn push_relative(&mut self) -> Option<()> {
        let pc = self.base + self.next;
        let displacement = signed_half(self.fetch()?);
        self.push_address(pc.wrapping_add_signed(displacement))
    }

    /// SPL.
    pub(super) fn set_if_plus(&mut self, r: Reg) {
        self.xor(V, NZ, CV);
        self.srli(V, V, 31);
        self.addi(V, V, -1);
        self.merge(r, V, 0);
    }

    /// ST.
    pub(super) fn set_true(&mut self, i: Opcode) -> Option<()> {
        self.li(V, -1);
        if i.ea < 8 {
            self.merge(i.r, V, 0);
        } else {
            self.operand(i.ea, 0, true)?;
            self.write(0);
            self.advance(i.ea, 0);
        }
        Some(())
    }

    // TAS on private RAM tests the old byte and preserves X.
    pub(super) fn test_and_set(&mut self, ea: u32) -> Option<()> {
        self.operand(ea, 0, true)?;
        self.load(0);
        self.nz(V, 0);
        self.ori(V, V, 0x80);
        self.write(0);
        Some(())
    }

    /// Whether the BTST at hand is of the status byte of one of the V5's
    /// latches.
    pub(super) fn reads_status(&self) -> bool {
        matches!(
            (self.peek(self.next + 2), self.peek(self.next + 4)),
            (Some(0x14), Some(0)) | (Some(0x50), Some(2))
        )
    }

    // The status byte of a latch is immutable during native
    // execution. Its data byte still needs a side-effecting read.
    pub(super) fn test_status(&mut self) -> Option<()> {
        let bit = self.fetch()? & 7;
        let port = self.constant(2)?;
        let status = if self.cache_status() {
            STEPS
        } else {
            self.lw(T, SP, 52);
            self.lw(V, T, 88);
            V
        };
        self.srli(T, status, 8);
        self.li(EA, port);
        self.require(Test::Eq, T, EA);
        self.keep_sign();
        self.bexti(NZ, status, bit);
        self.cost += 4;
        Some(())
    }

    // Bit operations update Z alone. Retain the old sign
    // in CV and extract a non-negative result for the Z test.
    fn keep_sign(&mut self) {
        self.andi(T, NZ, !3);
        self.xor(CV, CV, T);
    }

    /// BTST, BCHG, BCLR and BSET.
    pub(super) fn bit(&mut self, i: Opcode) -> Option<()> {
        let Opcode { ea, size, .. } = i;
        let imm = if i.op & 0x100 == 0 {
            Some(self.fetch()?)
        } else {
            None
        };
        let value = if ea < 8 {
            i.r
        } else {
            self.operand(ea, 0, size != 0)?;
            self.load(0);
            V
        };
        self.keep_sign();
        if self.classic.is_some() && ea < 8 && size != 0 {
            if let Some(bit) = imm {
                self.cost += (bit & 16) >> 3;
            } else {
                // BCHG/BCLR/BSET use the original bit number even
                // when source and destination are the same register.
                self.andi(T, i.dn, 16);
                self.srli(T, T, 3);
                self.sub(LEFT, LEFT, T);
            }
        }
        // Zbs uses the low five index bits, as the 68k does for
        // register operands. Byte operands wrap at eight instead.
        // Extract before modifying even when Dn is both operands.
        let operation = match size {
            0 => None,
            1 => Some((Shift::Binvi, Alu::Binv)),
            2 => Some((Shift::Bclri, Alu::Bclr)),
            _ => Some((Shift::Bseti, Alu::Bset)),
        };
        if let Some(bit) = imm {
            let bit = bit & if ea < 8 { 31 } else { 7 };
            self.bexti(NZ, value, bit);
            if let Some((update, _)) = operation {
                self.op_shift(update, value, value, bit);
            }
        } else {
            let bit = if ea < 8 {
                i.dn
            } else {
                self.andi(T, i.dn, 7);
                T
            };
            self.bext(NZ, value, bit);
            if let Some((_, update)) = operation {
                self.op(update, value, value, bit);
            }
        }
        if size != 0 && ea >= 8 {
            self.write(0);
        }
        self.advance(ea, 0);
        Some(())
    }

    /// Whether the machine is a Genius or one for tournaments.
    pub(super) fn is_030(&self) -> bool {
        matches!(self.ram_base, 0 | GENIUS_RAM)
    }

    // EOR.L Dn,d16(An) on word-aligned 68030 data. The long
    // read guard checks both halfwords. Keep both stores below
    // translated code on Genius, above it on tournament boards.
    pub(super) fn exclusive_or_long(&mut self, i: Opcode) -> Option<()> {
        self.addr(i.ea, 2)?;
        if self.ram_base == GENIUS_RAM {
            self.li(T, self.base - 4);
            self.require(Test::Geu, T, EA);
        } else {
            self.li(T, self.base + self.end);
            self.require(Test::Geu, EA, T);
        }
        self.pointer(2, false);
        self.load(2);
        self.xor(V, V, i.dn);
        self.nz(V, 2);
        self.rev8(T, V);
        self.sh(T, EA, 0);
        self.srli(T, T, 16);
        self.sh(T, EA, 2);
        self.cost += 4;
        Some(())
    }
}
