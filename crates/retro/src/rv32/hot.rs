//! Copy frequently dispatched RV32 blocks into a second, immutable image.
//! Use the original emitters' words, including guards, delay slots and
//! recovery code. A cold edge jumps to a verified Tier 1 entry.
//! No instructions or table slots are changed after publication.

#[derive(Debug)]
pub(crate) struct Hot {
    pub(super) words: Vec<u32>,
    // Index in the original table and byte offset in the copy.
    pub(super) labels: Vec<(usize, u32)>,
    pub(super) base: u32,
    pub(super) table: std::ops::Range<usize>,
    pub(super) stats: super::ir::Stats,
}

mod build {
    use super::Hot;
    use crate::rv32::{Emitter, compact, jal};
    use compact::{branch_offset, jump_offset};

    #[derive(Debug)]
    #[cfg_attr(test, derive(Clone))]
    pub(crate) struct Layout {
        pub table: std::ops::Range<usize>,
        pub table_base: u32,
        pub stride: u32,
        /// Register to set on direct handoff, or x0 for an implicit PC.
        pub pc: u32,
        pub scratch: u32,
        pub dispatch: usize,
        pub exit: usize,
    }

    // The H8 emitter reserves x27 as scratch for out-of-range JALs.
    // Reconstruct that specific AUIPC/JALR pair before moving either
    // word. In the bounded copy the target always fits one JAL.
    fn distant(code: &[u32], at: usize) -> Option<(usize, u32)> {
        let hi = code[at];
        let lo = *code.get(at + 1)?;
        if hi & 0xfff != (27 << 7 | 0x17)
            || lo & 0x000f_f07f != (27 << 15 | 0x67)
            || !matches!(lo >> 7 & 31, 0 | 5)
        {
            return None;
        }
        let d = (hi & !4095).wrapping_add((lo as i32 >> 20) as u32) as i32;
        if d & 3 != 0 {
            return None;
        }
        Some((at.checked_add_signed((d / 4) as isize)?, lo & 0xf80))
    }

    struct Stubs(Vec<u32>);
    impl Emitter for Stubs {
        fn emit(&mut self, w: u32) {
            self.0.push(w)
        }
    }

    // Before compression the code consists of aligned single words. Keep
    // selected words in their original order, including a one-word redirect
    // at a cold boundary, so short branch distances can only shrink.
    impl Layout {
        pub(crate) fn build(
            &self,
            code: &[u32],
            targets: &[u32],
            profile: &[u16],
            kib: usize,
        ) -> Option<Hot> {
            if profile.is_empty() || self.table.len() >= 0x8000 {
                return None;
            }
            let mut labels = Vec::new();
            let mut state = Vec::new();
            state.try_reserve_exact(code.len()).ok()?;
            const COLD: u16 = 0x8000;
            const UNSEEN: u16 = 0x7fff;
            state.resize(code.len(), UNSEEN);
            let selected = profile.len().checked_mul(64 / self.stride as usize)?;
            labels.try_reserve_exact(selected).ok()?;
            let mut work = Vec::new();
            work.try_reserve_exact(selected + 1 + kib * 512).ok()?;
            work.push(self.dispatch);
            for (i, &off) in code.get(self.table.clone())?.iter().enumerate() {
                let at = (self.table_base + off) as usize / 4;
                // Untranslated MC68000 words share the exit and need a live PC.
                if at == self.exit {
                    continue;
                }
                if at < self.table.end || off & 3 != 0 {
                    return None;
                }
                if profile.contains(&((i as u16 * self.stride as u16) & !63)) {
                    labels.push((self.table.start + i, at as u32));
                    work.push(at);
                } else {
                    *state.get_mut(at)? = COLD | i as u16;
                }
            }
            if labels.is_empty() {
                return None;
            }
            let mut order = Vec::new();
            let mut cold = Vec::new();
            let max = kib * 512;
            cold.try_reserve_exact(max).ok()?;
            order.try_reserve_exact(max).ok()?;
            while let Some(at) = work.pop() {
                let slot = state.get_mut(at)?;
                if *slot < UNSEEN {
                    continue;
                }
                if order.len() == max || at < self.table.end {
                    return None;
                }
                order.push(at);
                let old = std::mem::replace(slot, 0);
                if old & COLD != 0 {
                    cold.push((at, u32::from(old & !COLD) * self.stride));
                    continue;
                }
                let w = code[at];
                let kind = w & 127;
                if kind == 0x17 {
                    let (to, link) = distant(code, at)?;
                    work.push(to);
                    if link != 0 {
                        work.push(at + 2);
                    }
                    continue;
                }
                if matches!(kind, 0x63 | 0x6f) {
                    let d = if kind == 0x63 {
                        branch_offset(w)
                    } else {
                        jump_offset(w)
                    };
                    if d & 3 != 0 {
                        return None;
                    }
                    work.push(at.checked_add_signed((d as i32 / 4) as isize)?);
                }
                if !matches!(kind, 0x67 | 0x6f) || w & 0xf80 != 0 {
                    work.push(at + 1);
                }
            }
            order.sort_unstable();
            for (i, &at) in order.iter().enumerate() {
                state[at] = i as u16;
            }
            let index = |at: usize| usize::from(state[at]);
            let mut body = Vec::new();
            body.try_reserve_exact(order.len() + 4 * cold.len() + labels.len() + 1)
                .ok()?;
            body.push(index(self.dispatch) as u32 * 4);
            for &(_, at) in &labels {
                body.push(index(at as usize) as u32 * 4);
            }
            let header = body.len();
            cold.sort_unstable_by_key(|&(at, _)| at);
            let mut cold = cold.into_iter().peekable();
            let mut stubs = Stubs(Vec::new());
            stubs.0.try_reserve_exact(4 * cold.len()).ok()?;
            for &at in &order {
                let from = index(at);
                if let Some((_, pc)) = cold.next_if(|&(a, _)| a == at) {
                    body.push(jal(((order.len() + stubs.0.len() - from) * 4) as i32));
                    if self.pc != 0 {
                        stubs.li(self.pc, pc);
                    }
                    // An edge with a known destination can skip the table
                    // lookup. Both generations have the same register ABI.
                    // This scratch is already clobbered by indirect dispatch.
                    let addr = *targets.get((pc / self.stride) as usize)?;
                    if addr & 1 != 0 {
                        return None;
                    }
                    stubs.emit((addr.wrapping_add(2048) & !4095) | self.scratch << 7 | 0x37);
                    stubs.i(0x67, 0, self.scratch, addr);
                } else if code[at] & 127 == 0x17 {
                    let (to, link) = distant(code, at)?;
                    if state[at + 1] != UNSEEN {
                        return None;
                    }
                    body.push(jal((index(to) as i32 - from as i32) * 4) | link);
                } else {
                    body.push(compact::relocate_by(code[at], |d| {
                        let to = index(at.checked_add_signed((d / 4) as isize)?);
                        Some(((to as i32 - from as i32) * 4) as u32)
                    })?);
                }
            }
            body.extend(stubs.0);
            let stats = crate::rv32::ir::optimize(&mut body, header)?;
            compact::pack(&mut body, header, 0, 0)?;
            for ((_, off), &new) in labels.iter_mut().zip(&body[1..header]) {
                *off = new;
            }
            body.drain(..header);
            if body.len() > kib * 256 {
                return None;
            }
            Some(Hot {
                words: body,
                labels,
                base: self.table_base,
                table: self.table.clone(),
                stats,
            })
        }
    }
}
pub(crate) use build::Layout;

#[cfg(all(test, feature = "m68k-jit"))]
mod tests {
    use super::*;
    use crate::rv32::{Bounds, Image};

    #[test]
    fn only_rebind_selected_labels_and_keep_external_fallthrough_cold() {
        let layout = Layout {
            table: 1..34,
            table_base: 4,
            stride: 2,
            pc: 1,
            scratch: 8,
            dispatch: 34,
            exit: 35,
        };
        let mut code = vec![34 * 4; 38];
        code[1] = 35 * 4;
        code[33] = 36 * 4;
        code[34..].copy_from_slice(&[0x8067, 0x8067, 0x00100293, 0x297]);
        // The cold AUIPC must neither move nor be executed by fallthrough
        // in the copy. A direct selection of that label must be declined.
        assert!(layout.build(&code, &[0x48000000; 33], &[64], 4).is_none());
        assert!(layout.build(&code, &[0x48000000; 33], &[0], 0).is_none());
        let plan = layout.build(&code, &[0x48000000; 33], &[0], 4).unwrap();
        assert_eq!(plan.labels.len(), 1);
        let offset = plan.labels[0].1;
        assert!(offset < plan.words.len() as u32 * 4);
        let mut image = Image(
            code.clone(),
            Bounds {
                text: 66,
                bank: 0,
                window_bytes: 0,
                rom_bytes: 0,
                cpu: "test",
            },
            Some(crate::rv32::tier::Plan::Ready(plan)),
        );
        assert_eq!(image.words(), code);
        image.bind(0x48000000, Some(0x40000000)).unwrap();
        assert_eq!(
            image.words()[1].wrapping_add(0x48000004),
            0x40000000 + offset
        );
        assert_eq!(image.words()[2].wrapping_add(0x48000004), code[2]);
        assert_eq!(&image.words()[34..], &code[34..]);
    }
}
