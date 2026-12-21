//! Out-of-line slow paths for linked RV32 images. The recovery key includes
//! every piece of guest state which must be restored on a failed check.
use super::{Emitter, compact::branch, jal};

#[derive(Clone, Copy)]
pub(crate) struct Guard<K> {
    pub site: usize,
    pub recovery: K,
}

pub(crate) trait SideExits: Emitter {
    type Recovery: Copy + Eq;
    const MAX_EXIT_WORDS: usize;
    const FLUSH_AT: usize;
    fn buffers(&mut self) -> (&mut Vec<u32>, &mut Vec<Guard<Self::Recovery>>);
    fn recover(&mut self, state: Self::Recovery);

    /// Complete a local forward branch once the fallthrough size is known.
    #[cfg(any(feature = "arm-jit", feature = "h8-jit", feature = "sparc-jit"))]
    fn patch(&mut self, at: usize, cc: u32, a: u32, b: u32) {
        let code = self.buffers().0;
        let delta = (code.len() - at) * 4;
        assert!(delta < 4096);
        code[at] = branch(0x63 | cc << 12 | a << 15 | b << 20, delta as u32);
    }

    fn exit_if(&mut self, cc: u32, a: u32, b: u32, recovery: Self::Recovery) {
        let (code, guards) = self.buffers();
        guards.push(Guard {
            site: code.len(),
            recovery,
        });
        code.push(0x63 | cc << 12 | a << 15 | b << 20);
    }

    /// Keep a full instruction's headroom. RV32 conditional branches
    /// reach 4 KiB, so reject an out-of-range fixup even after estimating.
    fn exits(&mut self, force: bool) -> Option<()> {
        let (code, guards) = self.buffers();
        let Some(first) = guards.first() else {
            return Some(());
        };
        if !force && code.len() - first.site + guards.len() * Self::MAX_EXIT_WORDS < Self::FLUSH_AT
        {
            return Some(());
        }
        let skip = code.len();
        code.push(0);
        let mut last = None;
        let mut dest = 0;
        for i in 0..guards.len() {
            let Guard { site, recovery } = self.buffers().1[i];
            if last != Some(recovery) {
                last = Some(recovery);
                dest = self.buffers().0.len();
                self.recover(recovery);
            }
            let delta = dest.checked_sub(site)? * 4;
            if delta >= 4096 {
                return None;
            }
            let word = &mut self.buffers().0[site];
            *word = branch(*word, delta as u32);
        }
        let (code, guards) = self.buffers();
        code[skip] = jal((code.len() - skip) as i32 * 4);
        guards.clear();
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rv32::compact::branch_offset;

    #[derive(Default)]
    struct Image {
        code: Vec<u32>,
        guards: Vec<Guard<u32>>,
    }
    impl Emitter for Image {
        fn emit(&mut self, w: u32) {
            self.code.push(w);
        }
    }
    impl SideExits for Image {
        type Recovery = u32;
        const MAX_EXIT_WORDS: usize = 1;
        const FLUSH_AT: usize = 32;
        fn buffers(&mut self) -> (&mut Vec<u32>, &mut Vec<Guard<u32>>) {
            (&mut self.code, &mut self.guards)
        }
        fn recover(&mut self, state: u32) {
            self.emit(state);
        }
    }

    #[test]
    fn only_equal_states_share_recovery_code() {
        let mut b = Image::default();
        for state in [11, 11, 12] {
            b.exit_if(1, 5, 6, state);
        }
        b.exits(false).unwrap();
        assert_eq!(b.code.len(), 3);
        b.exits(true).unwrap();
        assert!(b.guards.is_empty());
        assert_eq!(b.code[3..], [jal(12), 11, 12]);
        for (i, target) in [4, 4, 5].into_iter().enumerate() {
            assert_eq!(i + branch_offset(b.code[i]) as usize / 4, target);
        }
    }

    #[test]
    fn reject_a_branch_outside_the_signed_displacement_range() {
        let mut b = Image::default();
        b.exit_if(0, 0, 0, 1);
        b.code.resize(1023, 0);
        assert!(b.exits(true).is_none());
    }
}
