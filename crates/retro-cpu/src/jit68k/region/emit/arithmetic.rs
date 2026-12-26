//! Sums, logic and shifts, with the flags that they set.
use super::{
    Alu, AluImm, Builder, CV, D, EA, Emitter, Flags, GUEST, Imm, NZ, P, PAGE, Predicate, Reg, T,
    Test, V, X, ZERO, lower::Opcode, signed_byte, signed_half,
};

impl Builder<'_> {
    pub(super) fn sx(&mut self, d: Reg, s: Reg, size: u32) {
        match size {
            0 => self.sext_b(d, s),
            1 => self.sext_h(d, s),
            _ => self.mov(d, s),
        }
    }

    pub(super) fn zx(&mut self, d: Reg, s: Reg, size: u32) {
        match size {
            0 => self.andi(d, s, 255),
            1 => self.zext_h(d, s),
            _ => self.mov(d, s),
        }
    }

    pub(super) fn nz(&mut self, s: Reg, size: u32) {
        self.nz_from(s, size, s);
    }

    pub(super) fn nz_from(&mut self, s: Reg, size: u32, result: Reg) {
        self.predicate = Some((self.next, Predicate::Logical));
        self.sx(NZ, s, size);
        self.mov(CV, ZERO);
        self.overwrites = true;
        self.flags = Some((
            self.code.len(),
            Flags::Logical(
                if D.contains(result) || result == ZERO {
                    result
                } else {
                    NZ
                },
                size,
            ),
        ));
    }

    pub(super) fn merge(&mut self, d: Reg, s: Reg, size: u32) {
        if size == 2 {
            self.mov(d, s);
            return;
        }
        if size == 1 {
            // Toggle only the low bits that differ. ZEXT.H keeps the
            // original high half intact without two shifts and an OR.
            self.xor(T, d, s);
            self.zx(T, T, 1);
            self.xor(d, d, T);
            return;
        }
        self.zx(T, s, size);
        self.merge_clean(d, T, size);
    }

    pub(super) fn merge_clean(&mut self, d: Reg, s: Reg, size: u32) {
        if size == 2 {
            self.mov(d, s);
            return;
        }
        if size == 0 {
            self.andi(d, d, !255);
        } else {
            self.srli(d, d, 16);
            self.slli(d, d, 16);
        }
        self.or(d, d, s);
    }

    // Sign extension preserves the unsigned ordering of the low field.
    // V is set exactly when truncation changes the signed mathematical sum.
    pub(super) fn math(&mut self, dst: Reg, src: Reg, size: u32, sub: bool, cmp: bool) {
        self.overwrites = true;
        self.sx(T, dst, size);
        self.sx(P, src, size);
        let carry = if cmp { CV } else { X };
        if sub {
            self.sltu(carry, T, P);
            self.sub(V, T, P);
        } else {
            self.add(V, T, P);
        }
        self.sx(NZ, V, size);
        if !sub {
            self.sltu(carry, NZ, T);
        }
        if !cmp && size < 2 {
            self.narrow_flags();
            if self.prepay && D.contains(dst) {
                self.flags = Some((self.code.len(), Flags::Narrow));
            }
            return;
        }
        // A compare has no destination, leaving V and EA free for overflow.
        let (overflow, tmp) = if cmp {
            self.predicate = Some((self.next, Predicate::Compare));
            (V, EA)
        } else {
            (T, P)
        };
        if size == 2 {
            self.xor(overflow, T, NZ);
            self.op(if sub { Alu::Xnor } else { Alu::Xor }, tmp, P, NZ);
            self.and(overflow, overflow, tmp);
            self.srli(overflow, overflow, 31);
        } else {
            self.xor(overflow, V, NZ);
            self.snez(overflow, overflow);
        }
        self.sh1add(CV, overflow, carry);
    }

    pub(super) fn narrow_flags(&mut self) {
        // A byte or word overflows exactly when sign extension changes
        // the full precision result. Carry is already available in X.
        self.xor(T, V, NZ);
        self.snez(T, T);
        self.sh1add(CV, T, X);
    }

    pub(super) fn math_imm(&mut self, dst: Reg, value: u32, size: u32, sub: bool, cmp: bool) {
        let k = match size {
            0 => signed_byte(value),
            1 => signed_half(value),
            _ => value.cast_signed(),
        };
        // SLTIU sign-extends its 12-bit literal before unsigned comparison.
        // Subtraction must encode both the comparison and the negation.
        if !Imm::fits(k) || (sub && k == -2048) {
            self.li(P, k);
            return self.math(dst, P, size, sub, cmp);
        }
        self.overwrites = true;
        self.sx(T, dst, size);
        let carry = if cmp { CV } else { X };
        if sub {
            self.sltiu(carry, T, k);
        }
        let delta = if sub { -k } else { k };
        self.addi(V, T, delta);
        self.sx(NZ, V, size);
        if !sub {
            self.sltu(carry, NZ, T);
        }
        // Adding a positive constant overflows iff the signed result
        // decreased. A negative constant reverses the comparison.
        let overflow = if cmp {
            self.predicate = Some((self.next, Predicate::Immediate(k)));
            V
        } else {
            T
        };
        if delta < 0 {
            self.slt(overflow, T, NZ);
        } else {
            self.slt(overflow, NZ, T);
        }
        self.sh1add(CV, overflow, carry);
    }

    // ADDX/SUBX on byte and word registers. The signed result fits RV32.
    // Sticky Z may only be cleared. OR its previous nonzero test into
    // the low bit of NZ, leaving the new sign intact.
    pub(super) fn extended(&mut self, dst: Reg, src: Reg, size: u32, sub: bool) {
        let op = if sub { Alu::Sub } else { Alu::Add };
        self.sx(T, dst, size);
        self.sx(P, src, size);
        self.op(op, V, T, P);
        self.op(op, V, V, X);
        self.zx(T, dst, size);
        self.zx(P, src, size);
        self.op(op, T, T, P);
        self.op(op, T, T, X);
        self.bexti(X, T, 8 << size);
        self.sx(T, V, size);
        self.xor(CV, T, V);
        self.snez(CV, CV);
        self.sh1add(CV, CV, X);
        self.snez(NZ, NZ);
        self.or(NZ, NZ, T);
        self.merge(dst, V, size);
    }

    // MOVE.W d16(A5),Dn followed by ADD.W/SUB.W from the checked
    // data page to the same register. The block has prepaid its clocks.
    // No intermediate result can escape through an I/O or alignment
    // guard. Only the final arithmetic sets the visible flags, including X.
    pub(super) fn word_sum(&mut self, anchor: u32, dn: Reg) {
        let page = self.ram_base + self.profile.data_page.unwrap_or(0);
        let mut terms = self.text[self.next as usize..]
            .as_chunks::<4>()
            .0
            .iter()
            .take((14 - self.prior) as usize)
            .map_while(|&[a, b, h, l]| {
                let op = u32::from(u16::from_be_bytes([a, b]));
                let off = anchor
                    .wrapping_add_signed(i32::from(i16::from_be_bytes([h, l])))
                    .wrapping_sub(page);
                (matches!(op & 0xf1ff, 0xd06d | 0x906d)
                    && D.at(op >> 9) == dn
                    && off < 4096
                    && off & 1 == 0)
                    .then_some((a >> 4 == 9, off.wrapping_sub(2048)))
            })
            .fuse()
            .peekable();
        if terms.peek().is_none() {
            self.merge_clean(dn, V, 1);
            self.nz(dn, 1);
            return;
        }
        self.mov(EA, V);
        while let Some((sub, disp)) = terms.next() {
            self.memory = PAGE;
            self.displacement = disp;
            self.load(1);
            self.next += 4;
            self.cost += 8;
            self.prior += 1;
            if terms.peek().is_none() {
                self.math(EA, V, 1, sub, false);
                self.merge(dn, V, 1);
            } else if sub {
                self.sub(EA, EA, V);
            } else {
                self.add(EA, EA, V);
            }
        }
    }

    pub(super) fn offset(&mut self, d: Reg, s: Reg, off: u32) {
        if Imm::fits(off) {
            self.addi(d, s, off);
        } else {
            self.li(T, off);
            self.add(d, s, T);
        }
    }

    /// Read/modify/write with a single effective-address calculation.
    pub(super) fn on_memory(&mut self, i: Opcode) -> Option<()> {
        let Opcode {
            op,
            ea,
            size,
            group,
            ..
        } = i;
        let cmp = op >> 8 == 12;
        let imm = match group {
            0 => Some(self.constant(size)?),
            5 => Some(i.count),
            _ => None,
        };
        self.operand(ea, size, !cmp)?;
        self.load(size);
        let kind = match group {
            5 if op & 256 != 0 => 4,
            5 => 6,
            8 => 0,
            9 => 4,
            11 => 10,
            12 => 2,
            13 => 6,
            _ => op >> 8,
        };
        if matches!(kind, 4 | 6 | 12) {
            if let Some(value) = imm {
                self.math_imm(V, value, size, kind != 6, cmp);
            } else {
                self.math(V, i.dn, size, kind != 6, cmp);
            }
        } else {
            let src = if let Some(value) = imm {
                self.li(P, value);
                P
            } else {
                i.dn
            };
            self.op(logical(kind), V, V, src);
            self.nz(V, size);
        }
        if !cmp {
            self.write(size);
        }
        self.advance(ea, size);
        Some(())
    }

    /// ADDQ and SUBQ to a register.
    pub(super) fn quick(&mut self, i: Opcode) -> Option<()> {
        let sub = i.op & 256 != 0;
        if i.ea < 8 {
            self.math_imm(i.r, i.count, i.size, sub, false);
            self.merge(i.r, V, i.size);
        } else if i.size != 0 {
            let step = if sub { i.count.wrapping_neg() } else { i.count };
            self.addi(i.ar, i.ar, step);
        } else {
            return None;
        }
        Some(())
    }

    /// ADDA and SUBA.
    pub(super) fn sum_address(&mut self, i: Opcode) -> Option<()> {
        let an = i.an;
        let size = if i.op & 256 == 0 { 1 } else { 2 };
        if i.ea == 60 {
            let value = if size == 1 {
                signed_half(self.fetch()?).cast_unsigned()
            } else {
                self.constant(2)?
            };
            let value = if i.group == 9 {
                value.wrapping_neg()
            } else {
                value
            };
            self.offset(an, an, value);
            return Some(());
        }
        self.read(i.ea, size)?;
        self.advance(i.ea, size);
        self.sx(V, V, size);
        self.op(if i.group == 9 { Alu::Sub } else { Alu::Add }, an, an, V);
        Some(())
    }

    /// OR, SUB, CMP, AND and ADD to a data register.
    pub(super) fn on_register(&mut self, i: Opcode) -> Option<()> {
        let Opcode {
            ea,
            size,
            group,
            dn,
            ..
        } = i;
        if (8..16).contains(&ea) && (size == 0 || !matches!(group, 9 | 11 | 13)) {
            return None;
        }
        let src = if ea < 16 {
            GUEST.at(ea)
        } else {
            self.read(ea, size)?;
            self.advance(ea, size);
            V
        };
        match group {
            12 if let Some(mask) = self.known_mask(dn) => self.masked(dn, src, size, mask),
            8 if ea >= 16 => {
                // The loaded source is zero-extended.
                self.or(dn, dn, src);
                self.nz(dn, size);
            }
            8 | 12 => {
                self.op(if group == 8 { Alu::Or } else { Alu::And }, V, dn, src);
                self.nz(V, size);
                if ea >= 16 {
                    // A zero-extended memory source keeps AND's high bits clear.
                    self.merge_clean(dn, V, size);
                } else {
                    self.merge(dn, V, size);
                }
            }
            _ => {
                self.math(dn, src, size, group != 13, group == 11);
                if group != 11 {
                    self.merge(dn, V, size);
                }
            }
        }
        Some(())
    }

    /// The constant that the instruction before, a MOVEQ, put in a register.
    fn known_mask(&self, dn: Reg) -> Option<i32> {
        match self.predicate {
            Some((pc, Predicate::MoveQuick(reg, mask)))
                if self.prepay && pc == self.pc && reg == dn =>
            {
                Some(mask)
            }
            _ => None,
        }
    }

    // MOVEQ left a sign-extended byte in the destination.
    // Preserve that value through all source guards. A
    // nonnegative mask clears both the sign and upper bits.
    fn masked(&mut self, dn: Reg, src: Reg, size: u32, mask: i32) {
        if mask >= 0 || size == 2 {
            self.andi(dn, src, mask);
            self.nz(dn, 2);
        } else {
            // AND.B/W leaves the high ones from MOVEQ intact.
            self.andi(V, src, mask);
            self.li(T, if size == 0 { !255 } else { !65535 });
            self.or(dn, V, T);
            self.nz_from(V, size, dn);
        }
    }

    /// ORI, ANDI, SUBI, ADDI, EORI and CMPI to a data register.
    pub(super) fn immediate(&mut self, i: Opcode) -> Option<()> {
        let (r, size, kind) = (i.r, i.size, i.op >> 8);
        let v = self.constant(size)?;
        match kind {
            12 if v == 0 => self.nz(r, size),
            0 | 2 | 10 if size == 0 => {
                let (operation, value) = match kind {
                    0 => (AluImm::Ori, v),
                    2 => (AluImm::Andi, v | !255),
                    _ => (AluImm::Xori, v),
                };
                self.op_imm(operation, r, r, value);
                self.nz(r, size);
            }
            4 | 6 | 12 => {
                self.math_imm(r, v, size, kind != 6, kind == 12);
                if kind != 12 {
                    self.merge(r, V, size);
                }
            }
            _ => {
                self.li(V, v);
                self.op(logical(kind), V, V, r);
                self.nz(V, size);
                self.merge(r, V, size);
            }
        }
        Some(())
    }

    /// ASR.W, LSR and LSL of a register by one to eight.
    pub(super) fn shift(&mut self, i: Opcode) {
        let (r, count) = (i.r, i.count);
        if i.op & 0xf1f8 == 0xe040 {
            self.sx(V, r, 1);
            self.srli(X, V, count - 1);
            self.andi(X, X, 1);
            self.srai(V, V, count);
            self.mov(NZ, V);
            self.mov(CV, X);
            self.merge(r, V, 1);
            return;
        }
        self.zx(V, r, i.size);
        if i.op & 256 == 0 {
            self.srli(X, V, count - 1);
            self.srli(V, V, count);
        } else {
            self.srli(X, V, (8 << i.size) - count);
            self.slli(V, V, count);
        }
        self.andi(X, X, 1);
        self.sx(NZ, V, i.size);
        self.mov(CV, X);
        self.merge(r, V, i.size);
    }

    // LSR.B/W Dn,Dm. A zero count clears C but leaves X alone.
    // Clamp beyond the operand width before RV32 masks to five bits.
    pub(super) fn shift_by_register(&mut self, i: Opcode) {
        let (r, size) = (i.r, i.size);
        self.zx(V, r, size);
        self.andi(P, i.dn, 63);
        self.li(T, (8u32 << size) + 1);
        self.minu(P, P, T);
        self.addi(T, P, -1);
        self.bext(CV, V, T); // bit 31 is zero for count 0
        self.skip(Test::Eq, P, ZERO, 1);
        self.mov(X, CV);
        self.srl(V, V, P);
        self.sx(NZ, V, size);
        self.merge_clean(r, V, size);
    }

    /// ROXR.B #1,Dn.
    pub(super) fn rotate_extended(&mut self, r: Reg) {
        self.zx(V, r, 0);
        self.slli(T, X, 7);
        self.andi(X, V, 1);
        self.srli(V, V, 1);
        self.or(V, V, T);
        self.sx(NZ, V, 0);
        self.mov(CV, X);
        self.merge(r, V, 0);
    }

    /// ROL.L, ROL.W and ROR.W by one to eight.
    pub(super) fn rotate(&mut self, i: Opcode) {
        let (r, count) = (i.r, i.count);
        if i.size == 2 {
            // The last bit rotated out is now bit zero.
            self.rori(r, r, 32 - count);
            self.mov(NZ, r);
            self.andi(CV, r, 1);
            return;
        }
        let left = i.op & 256 != 0;
        self.zx(V, r, 1);
        if left {
            self.slli(T, V, count);
            self.srli(V, V, 16 - count);
        } else {
            self.srli(T, V, count);
            self.slli(V, V, 16 - count);
        }
        self.or(V, V, T);
        self.merge(r, V, 1);
        self.sx(NZ, V, 1);
        if left {
            self.andi(CV, r, 1);
        } else {
            self.srli(CV, r, 15);
            self.andi(CV, CV, 1);
        }
    }
}

/// The operation of an immediate instruction, by its opcode's high byte.
fn logical(kind: u32) -> Alu {
    match kind {
        0 => Alu::Or,
        2 => Alu::And,
        _ => Alu::Xor,
    }
}
