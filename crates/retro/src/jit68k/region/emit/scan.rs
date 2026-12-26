//! Fuse frequent byte scans only when the complete operand and branch
//! patterns match. Keep the ordinary entry for short remaining budgets.
use super::{
    A, BASE, BIASED, Builder, CV, D, EA, Emitter, Error, Extent, Flags, LEFT, LIMIT, NZ, PAGE,
    PAGE_OFFSET, RAM, Recovery, Resume, SideExits, T, Test, TraceMode, V, X, ZERO, index,
};

pub(super) enum Sequence {
    Scan { out: u32, mask: u8, beq: bool },
    Probe { offset: i8, target: u32 },
}

// Keep each instruction and extension word together in the patterns.
#[rustfmt::skip]
fn decode(text: &[u8], pc: u32, mode: TraceMode) -> Option<Sequence> {
    let (words, _) = text.get(pc as usize..)?.as_chunks::<2>();
    let branch = |end: u32, disp: u8| {
        let at = (pc + end).wrapping_add_signed(i32::from(disp.cast_signed()));
        (disp != 0 && at.is_multiple_of(2) && (at as usize) < text.len()).then_some(at)
    };
    match *words {
        // MOVE.B (A0)+,D4 / BEQ out / ADD.B D4,D3
        // MOVEQ #-120,D5 / AND.W D3,D5 / BNE back
        // MOVEQ #mask,D5 / AND.B (A5,D3.W),D5 / Bcc / ADDQ.W #1,A2
        [[0x18, 0x18], [0x67, out], [0xd6, 0x04],
         [0x7a, 0x88], [0xca, 0x43], [0x66, 0xf4],
         [0x7a, mask], [0xca, 0x35], [0x30, 0], [cc @ (0x66 | 0x67), 2], [0x52, 0x4a], _, ..]
            if matches!(mode, TraceMode::Scan | TraceMode::Walk) =>
        {
            Some(Sequence::Scan { out: branch(4, out)?, mask, beq: cc == 0x67 })
        }
        // MOVE.B (disp,A4,D3.W),D4 / BEQ next / two skipped words
        // next: MOVE.B (disp+8,A4,D3.W),D4 / BEQ target
        [[0x18, 0x34], [0x30, x], [0x67, 4], _, _,
         [0x18, 0x34], [0x30, y], [0x67, disp], _, ..]
            if matches!(mode, TraceMode::Probe | TraceMode::Walk)
                && x.cast_signed().checked_add(8) == Some(y.cast_signed()) =>
        {
            Some(Sequence::Probe { offset: x.cast_signed(), target: branch(16, disp)? })
        }
        _ => None,
    }
}

impl Builder<'_> {
    /// Changes what the exit of the last guard does.
    fn last_exit(&mut self, change: impl FnOnce(&mut Recovery)) {
        if let Some(guard) = self.guards.last_mut() {
            change(&mut guard.recovery);
        }
    }

    pub(super) fn sequence(&self, pc: u32, mode: TraceMode) -> Option<Sequence> {
        if self.anchor != self.ram_base.checked_add(0x4ce0) {
            return None;
        }
        decode(self.text, pc, mode)
    }

    pub(super) fn emit_sequence(&mut self, pc: u32, sequence: Sequence) -> Result<u32, Error> {
        self.room(1024)?;
        self.flush_exits();
        self.code.set_entry(index(pc), Some(self.code.len()));
        self.prior = 0;
        let clocks: u32 = match sequence {
            Sequence::Scan { .. } => 52,
            Sequence::Probe { .. } => 32,
        };
        self.pending = clocks.wrapping_neg();
        self.addi(LEFT, LEFT, self.pending);
        self.require_or_resume(Test::Ge, LEFT, ZERO, Resume::Cold(pc));
        match sequence {
            Sequence::Scan { out, mask, beq } => {
                self.sub(EA, A.at(0), BASE);
                let in_ram = Extent::Under { limit: LIMIT };
                self.mem_guard(EA, in_ram, self.recovery(Resume::Cold(pc)));
                self.add(EA, EA, RAM);
                self.lbu(V, EA, BIASED);
                self.addi(A.at(0), A.at(0), 1);
                self.merge_clean(D.at(4), V, 0);
                self.pending = 0u32.wrapping_sub(40);
                self.prior = 2;
                self.require_or_resume(Test::Ne, V, ZERO, Resume::Linked(out));
                self.last_exit(|exit| exit.flags = Some(Flags::Logical(ZERO, 2)));

                // Only X survives the following logical operations.
                self.zx(T, D.at(3), 0);
                self.add(V, T, V);
                self.srli(X, V, 8);
                self.zx(T, V, 0);
                self.merge_clean(D.at(3), T, 0);
                self.andi(V, D.at(3), -120);
                self.sx(NZ, V, 1);
                self.mov(CV, ZERO);
                self.li(D.at(5), 0xffff_0000u32);
                self.or(D.at(5), D.at(5), V);
                self.pending = 0u32.wrapping_sub(24);
                self.prior = 6;
                self.require_or_resume(Test::Eq, NZ, ZERO, Resume::Linked(pc));

                // (D3.W & 0xff88) == 0 proves D3.W == T <= 0x77.
                // The checked A5 anchor therefore keeps this byte in RAM.
                self.addi(EA, PAGE, 0x4ce0u32.wrapping_sub(PAGE_OFFSET));
                self.add(EA, EA, T);
                self.lbu(V, EA, BIASED);
                self.andi(D.at(5), V, u32::from(mask));
                if mask >= 128 {
                    self.sx(NZ, D.at(5), 0);
                    self.ori(D.at(5), D.at(5), !255);
                } else {
                    self.mov(NZ, D.at(5));
                }
                // The skipped ADDQ to an address register preserves CCR.
                self.pending = 0u32.wrapping_sub(4);
                self.prior = 9;
                self.require_or_resume(Test::Ne.when(beq), NZ, ZERO, Resume::Linked(pc + 22));
                self.addi(A.at(2), A.at(2), 1);
                self.steps(10);
                self.link(pc + 22);
                Ok(pc + 22)
            }
            Sequence::Probe { offset, target } => {
                self.sx(T, D.at(3), 1);
                self.add(EA, A.at(4), T);
                if offset != 0 {
                    self.addi(EA, EA, i32::from(offset));
                }
                self.sub(EA, EA, BASE);
                self.addi(T, LIMIT, -8);
                let in_ram = Extent::Under { limit: T };
                self.mem_guard(EA, in_ram, self.recovery(Resume::Cold(pc)));
                self.add(EA, EA, RAM);
                self.lbu(V, EA, BIASED);
                // Only the nonzero exit observes the first MOVE.
                self.pending = 0u32.wrapping_sub(16);
                self.prior = 2;
                self.require_or_resume(Test::Eq, V, ZERO, Resume::Linked(pc + 6));
                self.last_exit(|exit| {
                    exit.merge_byte = Some(D.at(4));
                    exit.flags = Some(Flags::Logical(D.at(4), 0));
                });
                self.lbu(V, EA, -2040);
                self.merge_clean(D.at(4), V, 0);
                self.sx(NZ, V, 0);
                self.mov(CV, ZERO);
                self.steps(4);
                self.conditional(Test::Ne, NZ, ZERO, target);
                self.link(pc + 16);
                Ok(pc + 16)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_needs_the_word_mask_and_unscaled_word_index() {
        let words: [u16; 12] = [
            0x1818, 0x6712, 0xd604, 0x7a88, 0xca43, 0x66f4, 0x7a01, 0xca35, 0x3000, 0x6702, 0x524a,
            0xffff,
        ];
        let bytes = words.map(u16::to_be_bytes);
        let text = bytes.as_flattened();
        assert!(matches!(
            decode(text, 0, TraceMode::Scan),
            Some(Sequence::Scan {
                out: 22,
                mask: 1,
                beq: true
            })
        ));
        assert!(decode(text, 0, TraceMode::Probe).is_none());
        assert!(decode(&text[..22], 0, TraceMode::Walk).is_none());
        for (i, op) in [
            (1, 0x6700),
            (1, 0x6701),
            (1, 0x6714),
            (3, 0x7a08),
            (4, 0xca03),
            (5, 0x66f6),
            (8, 0x3800),
            (8, 0x3200),
            (8, 0x3001),
            (10, 0x524b),
        ] {
            let mut changed = bytes;
            changed[i] = u16::to_be_bytes(op);
            assert!(decode(changed.as_flattened(), 0, TraceMode::Walk).is_none());
        }
    }

    #[test]
    fn probe_displacement_is_signed_and_must_not_wrap() {
        let mut words = [
            0x1834u16, 0x30ff, 0x6704, 0, 0, 0x1834, 0x3007, 0x67f0, 0xffff,
        ];
        let probe =
            |w: [u16; 9]| decode(w.map(u16::to_be_bytes).as_flattened(), 0, TraceMode::Walk);
        assert!(matches!(
            probe(words),
            Some(Sequence::Probe {
                offset: -1,
                target: 0
            })
        ));
        words[1] = 0x307f;
        words[6] = 0x3087;
        assert!(probe(words).is_none());
    }
}
