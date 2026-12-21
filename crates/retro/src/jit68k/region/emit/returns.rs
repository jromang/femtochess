//! Guarded links for frequent indirect branches on top of Pairs.
use super::{A, Builder, Emitter, P, Resume, T, TraceMode, V};

// Relative entry and destination offsets from V11 1.Na3. These hints
// only affect the ordered copy. The loaded instruction decides whether
// a comparison is legal, and a miss keeps the original dispatch.
pub(super) fn targets(mode: TraceMode, entry: u16) -> &'static [u16] {
    use TraceMode::{Cluster, Fanout, Islands, Mono, Multi, Split};
    if !matches!(mode, Mono | Multi | Fanout | Split | Islands | Cluster) {
        return &[];
    }
    match entry {
        0x174c => &[0x0292],
        0x0692 => &[0x02c6],
        0x0d6a | 0x0cce => &[0x02ca],
        0x0c80 | 0x0c70 => &[0x029a],
        0x0ef0 => &[0x03f4],
        0x1246 => &[0x04a2],
        0x2de4 => &[0x0454],
        0x3b8a => &[0x2d00],
        0x30ee => &[0x2ce4],
        0x08b4 => &[0x0368],
        0x0bec => &[0x04ac],
        0x08e8 => &[0x039c],
        0x1ec6 => &[0x1a14],
        _ if mode == Mono => &[],
        0x108c => &[0x0e90, 0x0ea0, 0x100e],
        0x1642 | 0x12da | 0x12ec | 0x15a0 => &[0x0ede, 0x0e8a, 0x0eac],
        0x12ae => &[0x0e8a, 0x0ede, 0x0eac],
        0x08cc => &[0x07b4, 0x07d4],
        0x13be => &[0x0eac, 0x0e8a, 0x0ede],
        0x0f14 if mode == Fanout => &[0x1500, 0x15a8, 0x1294, 0x12c0, 0x1324, 0x130e],
        _ => &[],
    }
}

impl Builder<'_> {
    fn candidates(&self) -> impl Iterator<Item = u32> + use<> {
        let len = self.text.len() as u32;
        self.predictions
            .iter()
            .copied()
            .map(u32::from)
            .filter(move |&pc| pc < len && pc & 1 == 0)
    }

    // A miss must refund the current instruction and retry it without
    // predictions. Nothing has been popped or committed at this point.
    fn miss_guard(&mut self, value: u32) {
        self.require(0, value, T);
        self.guards.last_mut().unwrap().recovery.resume = Resume::Cold(self.pc);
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
            let last = self.split_misses && candidates.peek().is_none();
            if last {
                self.miss_guard(V);
            } else {
                self.skip(1, V, T, 2);
            }
            self.imm(A + 7, A + 7, 4);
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
            if previous != 0 && (-2048..2048).contains(&(delta as i32)) {
                self.imm(T, T, delta);
            } else {
                self.li(T, pc);
            }
            if self.split_misses && candidates.peek().is_none() {
                self.miss_guard(P);
                self.link(pc);
                return true;
            }
            self.conditional(1, P, T, pc);
            previous = pc;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{TraceMode::*, targets};
    use crate::jit68k::region::{TEXT, emit};

    #[test]
    fn only_eligible_transfers_gain_links() {
        let base = 0x101_8000;
        let text = vec![0xff; TEXT];
        for (entry, op, mode) in [
            (0x0692, 0x4e75u16, Mono),
            (0x108c, 0x4e75, Multi),
            (0x0f14, 0x4ed1, Fanout),
        ] {
            let at = usize::from(entry);
            let compile = |op: u16, mode: super::TraceMode| {
                let mut image = text.clone();
                image[at..at + 2].copy_from_slice(&op.to_be_bytes());
                let saved = super::TraceMode::current();
                mode.select();
                let result = emit::compile(&image, base, base, true, Some(base + 0x4ce0), 0, None);
                saved.select();
                result.unwrap().0
            };
            assert!(!targets(mode, entry).is_empty());
            assert!(compile(op, mode).len() > compile(op, Pairs).len());
            // Even at a predicted site, a call must still push its return PC.
            assert_eq!(compile(0x4e91, mode), compile(0x4e91, Pairs));
        }
    }
}
