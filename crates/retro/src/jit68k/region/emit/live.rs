//! Only a prepaid run has a single entry across guest branches. A failed
//! guard must still see the state just before its original instruction.
#[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
mod byte_test;
mod width;

use super::{Guard, Recovery, TraceMode};

const NOP: u32 = 0x13;

// Most guards have no work to replay. Store only an index and length
// in the recovery key and allocate the instructions once per image.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Replay {
    offset: u16,
    count: u8,
}

impl Replay {
    pub(super) fn len(self) -> usize {
        usize::from(self.count)
    }

    fn push(&mut self, words: &mut Vec<u32>, w: u32) -> bool {
        // Use the six words otherwise reserved for the ROM retry. A
        // retry can rejoin the path, so it never has delayed operations.
        if self.count == 6 || words.try_reserve(1).is_err() {
            return false;
        }
        if self.count == 0 {
            let Ok(offset) = u16::try_from(words.len()) else {
                return false;
            };
            self.offset = offset;
        }
        words.push(w);
        self.count += 1;
        true
    }

    pub(super) fn emit(self, words: &[u32], code: &mut Vec<u32>) {
        if self.count != 0 {
            let start = usize::from(self.offset);
            code.extend(words[start..start + self.len()].iter().rev().copied());
        }
    }
}

fn inputs(w: u32) -> u32 {
    let a = 1 << (w >> 15 & 31);
    match w & 127 {
        0x37 => 0,
        0x33 | 0x23 | 0x63 => a | 1 << (w >> 20 & 31),
        _ => a,
    }
}

// Walk backwards up to each guard. A pure operation can run on the
// taken edge alone if its result dies on fallthrough and none of the
// instructions left behind clobbers its operands or destination.
fn sink(code: &mut [u32], guards: &mut [Guard<Recovery>], start: usize, words: &mut Vec<u32>) {
    let mut live = u32::MAX;
    // Each preceding guard must also preserve the values used by
    // this guard's replay, even when the hot path never reads them.
    let mut incoming = u32::MAX;
    let mut writes = 0;
    let mut replay = None;
    let mut branches = guards.iter_mut().rev();
    for i in (start..code.len()).rev() {
        let w = code[i];
        let op = w & 127;
        let uses = inputs(w);
        if op == 0x63 {
            let Some(g) = branches.next() else { return };
            if g.site != i {
                return;
            }
            replay = if g.recovery.rom_probe.is_none() {
                Some(&mut g.recovery.replay)
            } else {
                None
            };
            writes = 0;
            live = incoming | uses;
            incoming = u32::MAX;
        } else if op == 0x23 {
            live |= uses;
            incoming |= uses;
        } else {
            let dst = 1 << (w >> 7 & 31);
            if dst == 1 {
                live |= uses;
                incoming |= uses;
                continue;
            }
            incoming = (incoming & !dst) | uses;
            if op != 3
                && live & dst == 0
                && writes & (uses | dst) == 0
                && replay.as_mut().is_some_and(|r| r.push(words, w))
            {
                code[i] = NOP;
            } else {
                writes |= dst;
                live = (live & !dst) | uses;
            }
        }
    }
}

pub(super) fn optimize(
    code: &mut [u32],
    guards: &mut [Guard<Recovery>],
    start: usize,
    mode: TraceMode,
    words: &mut Vec<u32>,
) {
    // Relative branches and jump targets inside the run require their
    // own dataflow. Keep the whole run intact in that case.
    let end = (start..code.len())
        .find(|&i| {
            let w = code[i];
            w == 0 || w & 127 == 0x6f || w & 127 == 0x63 && w & 0xfe00_0f80 != 0
        })
        .unwrap_or(code.len());
    if code[end..]
        .iter()
        .any(|w| matches!(w & 127, 0x63 | 0x6f) && w >> 31 != 0)
    {
        return;
    }
    let code = &mut code[..end];
    let n = guards.partition_point(|g| g.site < end);
    let guards = &mut guards[..n];
    let mut branches = guards.iter();
    for (i, &w) in code.iter().enumerate().skip(start) {
        match w & 127 {
            0x03 | 0x13 | 0x23 | 0x33 | 0x37 => (),
            0x63 if w & 0xfe00_0f80 == 0 && branches.next().is_some_and(|g| g.site == i) => (),
            _ => return,
        }
    }
    if branches.next().is_some() {
        return;
    }
    #[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
    if matches!(mode, TraceMode::Narrow | TraceMode::Live) {
        narrow(&mut code[start..]);
    }
    if mode.forward() {
        #[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
        if matches!(mode, TraceMode::ByteTest | TraceMode::LateTest) {
            byte_test::run(code, guards, start);
        }
        width::forward(&mut code[start..], guards, mode);
    }
    if mode.forward() || matches!(mode, TraceMode::Sink | TraceMode::Live) {
        sink(code, guards, start, words);
    }
}

// Propagate required bits through arithmetic and logical instructions.
// Low bits of ADD/SUB depend only on bits at or below the highest bit
// requested. A memory address, side exit or unknown ALU use needs all bits.
#[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
fn narrow(code: &mut [u32]) {
    let mut need = [u32::MAX; 32];
    for w in code.iter_mut().rev() {
        let op = *w & 127;
        let a = (*w >> 15 & 31) as usize;
        let b = (*w >> 20 & 31) as usize;
        if op == 0x63 {
            need.fill(u32::MAX);
            continue;
        }
        if op == 0x23 {
            need[a] = u32::MAX;
            need[b] |= match *w >> 12 & 7 {
                0 => 255,
                1 => 65535,
                _ => u32::MAX,
            };
            continue;
        }
        let d = (*w >> 7 & 31) as usize;
        if d == 0 {
            if op == 3 {
                need[a] = u32::MAX;
            }
            continue;
        }
        let bits = std::mem::take(&mut need[d]);
        if op == 0x37 {
            continue;
        }
        if op == 3 {
            need[a] = u32::MAX;
            continue;
        }
        if bits == 0 {
            *w = NOP;
            continue;
        }
        let alu = *w & 0xfe00_707f;
        let mask = match *w & 0xfff0_707f {
            0x6040_1013 => Some((255, true)),
            0x6050_1013 => Some((65535, true)),
            0x0800_4033 => Some((65535, false)),
            _ if *w & 0x707f == 0x7013 => Some((((*w as i32) >> 20) as u32, false)),
            _ => None,
        };
        if let Some((mask, signed)) = mask {
            if bits & !mask == 0 {
                *w = if d == a {
                    NOP
                } else {
                    0x13 | (d as u32) << 7 | (a as u32) << 15
                };
            }
            need[a] |= bits & mask;
            if signed && bits & !mask != 0 {
                need[a] |= (mask >> 1) + 1;
            }
        } else if matches!(alu, 0x33 | 0x4000_0033) || *w & 0x707f == 0x13 {
            let low = u32::MAX >> bits.leading_zeros();
            need[a] |= low;
            if op == 0x33 {
                need[b] |= low
            }
        } else if matches!(alu, 0x4033 | 0x6033 | 0x7033) {
            need[a] |= bits;
            need[b] |= bits;
        } else {
            need[a] = u32::MAX;
            if op == 0x33 {
                need[b] = u32::MAX;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CV, D, NZ, Resume, T, V, X};
    use super::*;

    fn guard(site: usize) -> Guard<Recovery> {
        Guard {
            site,
            recovery: Recovery {
                resume: Resume::Linked(0x10),
                pending: 0,
                prior: 0,
                flags: None,
                rom_probe: None,
                merge_byte: None,
                replay: Replay::default(),
            },
        }
    }

    fn li(dst: u32) -> u32 {
        0x13 | dst << 7
    }
    fn copy(dst: u32, src: u32) -> u32 {
        li(dst) | src << 15
    }
    const CHECK: u32 = 0x63 | NZ << 15;

    #[test]
    fn zero_test_uses_the_byte_and_recovers_signed_flags_on_exit() {
        use super::super::Flags;
        let load = 0x4003 | V << 7 | D << 15;
        let sign = copy(NZ, V) | 0x6040_1000;
        for branch in [CHECK, CHECK | 0x1000] {
            for clear in [true, false] {
                let mut code = [
                    load,
                    sign,
                    if clear { li(CV) } else { NOP },
                    branch,
                    0x63,
                    li(NZ),
                ];
                let mut guards = [guard(3), guard(4)];
                if !clear {
                    for g in &mut guards {
                        g.recovery.flags = Some(Flags::Logical(NZ, 2));
                    }
                }
                byte_test::run(&mut code, &mut guards, 0);
                assert_eq!(code[1], NOP);
                assert_eq!(code[3], branch ^ ((NZ ^ V) << 15));
                assert_eq!(code[4], 0x63);
                for g in guards {
                    assert!(matches!(g.recovery.flags, Some(Flags::Logical(V, 0))));
                }
            }
        }
    }

    #[test]
    fn sign_tests_live_flags_and_clobbered_bytes_keep_the_extension() {
        let load = 0x4003 | V << 7 | D << 15;
        let sign = copy(NZ, V) | 0x6040_1000;
        for words in [
            [load, sign, li(CV), CHECK | 0x4000, li(NZ)],
            [load, sign, li(CV), CHECK, copy(T, NZ)],
            [load, sign, li(V), CHECK, li(NZ)],
            [load, sign, NOP, CHECK, li(NZ)],
            [load | 0x1000, sign, li(CV), CHECK, li(NZ)],
        ] {
            let mut code = words;
            byte_test::run(&mut code, &mut [guard(3)], 0);
            assert_eq!(code, words);
        }
        let mut code = [load, sign, li(CV), CHECK, li(V), 0x63, li(NZ)];
        let saved = code;
        byte_test::run(&mut code, &mut [guard(3), guard(5)], 0);
        assert_eq!(code, saved);
    }

    #[test]
    fn reuses_signed_words_after_a_partial_register_write() {
        let signed = |d, s| copy(d, s) | 0x6050_1000;
        let mut code = [
            signed(NZ, V),
            copy(T, D) | 0x4020 | V << 20, // XOR
            copy(T, T) | 0x0800_4020,      // ZEXT.H
            copy(D, D) | 0x4020 | T << 20, // XOR
            CHECK,
            signed(T, D),
            copy(V, T) | 1 << 20,
        ];
        width::forward(&mut code, &[guard(4)], TraceMode::Extend);
        assert_eq!(code[5], copy(T, NZ));
        assert_eq!(code[6], copy(V, NZ) | 1 << 20);
        // Reading the high half must still use D.
        let mut high = code[..5].to_vec();
        high.push(copy(V, D) | 0x0100_5000);
        width::forward(&mut high, &[guard(4)], TraceMode::Flow);
        assert_eq!(high[5], copy(V, D) | 0x0100_5000);
    }

    #[test]
    fn byte_equivalence_does_not_imply_word_equivalence() {
        let mut code = [
            copy(NZ, V) | 0x6040_1000,
            copy(D, D) | 0xf000_7000,
            copy(D, D) | 0x6020 | V << 20,
            copy(T, D) | 0x6040_1000,
            copy(V, D) | 0x6050_1000,
        ];
        width::forward(&mut code, &[], TraceMode::Flow);
        assert_eq!(code[3], copy(T, NZ));
        assert_eq!(code[4], copy(V, D) | 0x6050_1000);
    }

    #[test]
    fn forwarding_stops_at_redefinitions_and_rom_joins() {
        let mut code = [copy(T, D), li(D), copy(V, T)];
        width::forward(&mut code, &[], TraceMode::Flow);
        assert_eq!(code[2], copy(V, T));
        let mut probe = guard(1);
        probe.recovery.rom_probe = Some(0);
        let mut code = [copy(T, D), CHECK, copy(V, D), copy(NZ, T), copy(CV, V)];
        width::forward(&mut code, &[probe], TraceMode::Flow);
        assert_eq!(code[3], copy(NZ, T));
        assert_eq!(code[4], copy(CV, V));
    }

    #[test]
    fn replay_lists_are_disjoint_and_bounded() {
        let mut words = Vec::new();
        let mut first = Replay::default();
        let mut second = Replay::default();
        for r in D..D + 6 {
            assert!(first.push(&mut words, li(r)));
        }
        assert!(!first.push(&mut words, li(X)));
        assert!(second.push(&mut words, li(CV)));
        let mut code = Vec::new();
        second.emit(&words, &mut code);
        first.emit(&words, &mut code);
        assert_eq!(code[0], li(CV));
        assert!(code[1..].iter().copied().eq((D..D + 6).rev().map(li)));
        words.resize(1 << 16, 0);
        assert!(!Replay::default().push(&mut words, li(T)));
    }

    #[test]
    fn internal_back_edge_keeps_the_original_definitions() {
        let original = [copy(CV, X), CHECK, li(CV), crate::rv32::jal(-8)];
        let mut code = original;
        let mut words = Vec::new();
        optimize(&mut code, &mut [guard(1)], 0, TraceMode::Sink, &mut words);
        assert_eq!(code, original);
        assert!(words.is_empty());
    }

    #[test]
    fn replay_keeps_order_and_branch_operands() {
        let ops = [
            copy(T, V),
            copy(CV, T),
            copy(NZ, X),
            CHECK,
            li(CV),
            li(T),
            li(NZ),
        ];
        let mut code = ops;
        let mut guards = [guard(3)];
        let mut words = Vec::new();
        optimize(&mut code, &mut guards, 0, TraceMode::Sink, &mut words);
        assert_eq!(&code[..2], &[NOP, NOP]);
        assert_eq!(&code[2..], &ops[2..]);
        let mut replay = Vec::new();
        guards[0].recovery.replay.emit(&words, &mut replay);
        assert_eq!(replay, ops[..2]);
    }

    #[test]
    fn earlier_exit_preserves_inputs_of_later_replay() {
        let mut code = [copy(V, X), CHECK, copy(CV, V), CHECK, li(CV), li(V)];
        let mut guards = [guard(1), guard(3)];
        let mut words = Vec::new();
        optimize(&mut code, &mut guards, 0, TraceMode::Sink, &mut words);
        assert_eq!(code[0], copy(V, X));
        assert_eq!(code[2], NOP);
        assert_eq!(words, [copy(CV, V)]);
    }

    #[test]
    fn never_delay_a_clobbered_source_load_or_rom_retry() {
        let load = 0x4003 | V << 7 | D << 15;
        let mut guards = [guard(3)];
        // The guard consumes V so the overwrite cannot move with the copy.
        let original = [load, copy(CV, V), li(V), CHECK | V << 20, li(CV), li(V)];
        let mut code = original;
        let mut words = Vec::new();
        optimize(&mut code, &mut guards, 0, TraceMode::Sink, &mut words);
        assert_eq!(code, original);
        let mut guards = [guard(1)];
        guards[0].recovery.rom_probe = Some(0);
        let original = [copy(CV, V), CHECK, li(CV)];
        let mut code = original;
        let mut words = Vec::new();
        optimize(&mut code, &mut guards, 0, TraceMode::Sink, &mut words);
        assert_eq!(code, original);
    }

    #[test]
    fn redundant_extension_requires_all_upper_bits_dead() {
        let sx = 0x60401013 | T << 7 | T << 15;
        let mask = 0x0ff07013 | T << 7 | T << 15;
        let mut bytes = [sx, copy(T, T) | 1 << 20, mask];
        optimize(&mut bytes, &mut [], 0, TraceMode::Live, &mut Vec::new());
        assert_eq!(bytes[0], NOP);
        let original = [sx, CHECK, mask];
        let mut guarded = original;
        optimize(
            &mut guarded,
            &mut [guard(1)],
            0,
            TraceMode::Live,
            &mut Vec::new(),
        );
        assert_eq!(guarded, original);
        let mut word = [sx, 0x08004033 | T << 7 | T << 15];
        optimize(&mut word, &mut [], 0, TraceMode::Live, &mut Vec::new());
        assert_eq!(word[0], sx);
    }
}
