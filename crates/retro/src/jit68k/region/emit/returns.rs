//! Guarded links for frequent indirect branches on top of Pairs.
use super::{A, Builder, Emitter, Imm, P, Reg, Resume, T, Test, V};

// The hints only affect the ordered copy. The loaded instruction decides
// whether a comparison is legal, and a miss keeps the original dispatch.
impl Builder<'_> {
    fn candidates(&self) -> impl Iterator<Item = u32> + use<> {
        let len = self.end;
        self.predictions
            .iter()
            .copied()
            .map(u32::from)
            .filter(move |&pc| pc < len && pc & 1 == 0)
    }

    // A miss must refund the current instruction and retry it without
    // predictions. Nothing has been popped or committed at this point.
    fn miss_guard(&mut self, value: Reg) {
        self.require_or_resume(Test::Eq, value, T, Resume::Cold(self.pc));
    }

    pub(super) fn predict_return(&mut self) -> bool {
        if !self.prepay {
            return false;
        }
        // Compare the entire stack word in host byte order. The stack
        // guard and load have already run. Pop exactly once on a hit.
        let mut candidates = self.candidates().peekable();
        while let Some(pc) = candidates.next() {
            self.li(T, (self.base + pc).swap_bytes());
            let last = candidates.peek().is_none();
            if last {
                self.miss_guard(V);
            } else {
                self.skip(Test::Ne, V, T, 2);
            }
            self.addi(A.at(7), A.at(7), 4);
            self.link(pc);
            if last {
                return true;
            }
        }
        false
    }

    pub(super) fn predict_jump(&mut self) -> bool {
        if !self.prepay {
            return false;
        }
        // P is already relative. Nearby alternatives need one ADDI.
        let mut previous = 0;
        let mut candidates = self.candidates().peekable();
        while let Some(pc) = candidates.next() {
            let delta = pc.wrapping_sub(previous);
            if previous != 0 && Imm::fits(delta) {
                self.addi(T, T, delta);
            } else {
                self.li(T, pc);
            }
            if candidates.peek().is_none() {
                self.miss_guard(P);
                self.link(pc);
                return true;
            }
            self.conditional(Test::Ne, P, T, pc);
            previous = pc;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use crate::jit68k::region::TEXT;
    use crate::jit68k::region::emit::Source;

    #[test]
    fn only_eligible_transfers_gain_links() {
        let source = Source::fidelity();
        let recorded = source.profile.recorded.expect("a game");
        let compile = |entry: u16, op: u16| {
            let mut text = vec![0xff; TEXT];
            let at = usize::from(entry);
            text[at..at + 2].copy_from_slice(&op.to_be_bytes());
            let image = super::super::compile(Source {
                text: &text,
                ..source
            });
            image.expect("an image").binary.words().len()
        };
        // Two blocks of the order, one of which is known to go to three places.
        let (known, unknown) = (0x108c, 0x1088);
        assert_eq!(
            (
                recorded.targets(known).len(),
                recorded.targets(unknown).len(),
            ),
            (3, 0)
        );
        assert!(compile(known, 0x4e75) > compile(unknown, 0x4e75));
        // Even at a predicted site, a call must still push its return PC.
        assert_eq!(compile(known, 0x4e91), compile(unknown, 0x4e91));
    }
}
