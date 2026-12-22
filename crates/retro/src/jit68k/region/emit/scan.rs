//! Fuse frequent byte scans only when the complete operand and branch
//! patterns match. Keep the ordinary entry for short remaining budgets.
use super::{
    A, BASE, Builder, CV, D, EA, Emitter, Flags, LEFT, LIMIT, MAX_WORDS, NZ, PAGE, PAGE_OFFSET,
    RAM, Resume, T, TraceMode, V, X,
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
        let at = (pc + end).wrapping_add_signed(i32::from(disp as i8));
        (disp != 0 && at.is_multiple_of(2) && at < text.len() as u32).then_some(at)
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
                && (x as i8).checked_add(8) == Some(y as i8) =>
        {
            Some(Sequence::Probe { offset: x as i8, target: branch(16, disp)? })
        }
        _ => None,
    }
}

impl Builder<'_> {
    pub(super) fn sequence(&self, pc: u32, mode: TraceMode) -> Option<Sequence> {
        if self.anchor != self.ram_base.checked_add(0x4ce0) {
            return None;
        }
        decode(self.text, pc, mode)
    }

    pub(super) fn emit_sequence(&mut self, pc: u32, sequence: Sequence) -> Option<u32> {
        if self.code.len() + 1024 > MAX_WORDS {
            return None;
        }
        self.flush_exits()?;
        self.code[1 + pc as usize / 2] = ((self.code.len() - 1) * 4) as u32;
        self.prior = 0;
        let clocks: u32 = match sequence {
            Sequence::Scan { .. } => 52,
            Sequence::Probe { .. } => 32,
        };
        self.pending = clocks.wrapping_neg();
        self.imm(LEFT, LEFT, self.pending);
        self.require_or_resume(5, LEFT, 0, Resume::Cold(pc));
        match sequence {
            Sequence::Scan { out, mask, beq } => {
                self.sub(EA, A, BASE);
                self.require_or_resume(6, EA, LIMIT, Resume::Cold(pc));
                self.add(EA, EA, RAM);
                self.i(0x4003, V, EA, (-2048i32) as u32);
                self.imm(A, A, 1);
                self.merge_clean(D + 4, V, 0);
                self.pending = (-40i32) as u32;
                self.prior = 2;
                self.require_or_resume(1, V, 0, Resume::Linked(out));
                self.guards.last_mut()?.recovery.flags = Some(Flags::Logical(0, 2));

                // Only X survives the following logical operations.
                self.zx(T, D + 3, 0);
                self.add(V, T, V);
                self.i(0x5013, X, V, 8);
                self.zx(T, V, 0);
                self.merge_clean(D + 3, T, 0);
                self.i(0x7013, V, D + 3, (-120i32) as u32);
                self.sx(NZ, V, 1);
                self.mov(CV, 0);
                self.li(D + 5, 0xffff0000);
                self.i(0x6033, D + 5, D + 5, V);
                self.pending = (-24i32) as u32;
                self.prior = 6;
                self.require_or_resume(0, NZ, 0, Resume::Linked(pc));

                // (D3.W & 0xff88) == 0 proves D3.W == T <= 0x77.
                // The checked A5 anchor therefore keeps this byte in RAM.
                self.imm(EA, PAGE, 0x4ce0u32.wrapping_sub(PAGE_OFFSET));
                self.add(EA, EA, T);
                self.i(0x4003, V, EA, (-2048i32) as u32);
                self.i(0x7013, D + 5, V, u32::from(mask));
                if mask >= 128 {
                    self.sx(NZ, D + 5, 0);
                    self.i(0x6013, D + 5, D + 5, !255);
                } else {
                    self.mov(NZ, D + 5);
                }
                // The skipped ADDQ to an address register preserves CCR.
                self.pending = (-4i32) as u32;
                self.prior = 9;
                self.require_or_resume(if beq { 1 } else { 0 }, NZ, 0, Resume::Linked(pc + 22));
                self.imm(A + 2, A + 2, 1);
                self.steps(10);
                self.link(pc + 22);
                Some(pc + 22)
            }
            Sequence::Probe { offset, target } => {
                self.sx(T, D + 3, 1);
                self.add(EA, A + 4, T);
                if offset != 0 {
                    self.imm(EA, EA, offset as u32);
                }
                self.sub(EA, EA, BASE);
                self.imm(T, LIMIT, (-8i32) as u32);
                self.require_or_resume(6, EA, T, Resume::Cold(pc));
                self.add(EA, EA, RAM);
                self.i(0x4003, V, EA, (-2048i32) as u32);
                // Only the nonzero exit observes the first MOVE.
                self.pending = (-16i32) as u32;
                self.prior = 2;
                self.require_or_resume(0, V, 0, Resume::Linked(pc + 6));
                let recovery = &mut self.guards.last_mut()?.recovery;
                recovery.merge_byte = Some((D + 4) as u8);
                recovery.flags = Some(Flags::Logical(D + 4, 0));
                self.i(0x4003, V, EA, (-2040i32) as u32);
                self.merge_clean(D + 4, V, 0);
                self.sx(NZ, V, 0);
                self.mov(CV, 0);
                self.steps(4);
                self.conditional(1, NZ, 0, target);
                self.link(pc + 16);
                Some(pc + 16)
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
