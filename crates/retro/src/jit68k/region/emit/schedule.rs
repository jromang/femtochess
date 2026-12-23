//! Schedule the ordered part of a linked Fidelity search image. All
//! register numbers are physical here. RV32C relaxation still follows.
use super::TraceMode;

const NOP: u32 = 0x13;

#[derive(Clone, Copy, Default)]
struct Effects {
    read: u32,
    write: u32,
}

impl Effects {
    fn decode(w: u32) -> Option<Self> {
        let reg = |shift: u32| (1u32 << (w >> shift & 31)) & !1;
        let (a, b, d) = (reg(15), reg(20), reg(7));
        // Bit zero orders all loads and stores, including accesses
        // through different base registers that might alias.
        let (read, write) = match w & 127 {
            0x03 => (a, d | 1),
            0x23 => (a | b, 1),
            0x13 => (a, d),
            0x33 => (a | b, d),
            0x37 => (0, d),
            // Control flow, PC-relative addressing and P4 vector ops
            // are barriers, including postincrements of vector pointers.
            _ => return None,
        };
        Some(Self { read, write })
    }

    fn independent(self, other: Self) -> bool {
        self.read & other.write == 0 && self.write & (other.read | other.write) == 0
    }
}

// Pull a load ahead of up to two independent operations. A label on
// the first operation stays at the start of the resulting permutation.
fn early_loads(code: &mut [u32], labels: &[u32]) {
    for i in 1..code.len() {
        if code[i] & 127 != 3 {
            continue;
        }
        let load = Effects::decode(code[i]).expect("RV32 load");
        let mut start = i;
        let mut slots = 2;
        while start > 0 && slots != 0 && labels[start] == 0 {
            let w = code[start - 1];
            if !Effects::decode(w).is_some_and(|op| load.independent(op)) {
                break;
            }
            slots -= usize::from(w != NOP);
            start -= 1;
        }
        code[start..=i].rotate_right(1);
    }
}

pub(super) fn run(code: &mut [u32], labels: &[u32], mode: TraceMode) {
    if mode == TraceMode::Ahead {
        early_loads(code, labels);
    }
    let mut previous = 0;
    let mut load = 0;
    for i in 0..code.len() {
        // The linker records a nonzero live mask at every entry. Start
        // afresh even on a removed instruction that carries a label.
        if labels[i] != 0 {
            previous = 0;
            load = 0;
        }
        if code[i] == NOP {
            continue;
        }
        let Some(mut op) = Effects::decode(code[i]) else {
            previous = 0;
            load = 0;
            continue;
        };
        let busy = previous | load;
        if op.read & busy != 0 {
            let mut crossed = op;
            for j in i + 1..code.len().min(i + 7) {
                if labels[j] != 0 {
                    break;
                }
                let Some(next) = Effects::decode(code[j]) else {
                    break;
                };
                if code[j] != NOP && next.read & busy == 0 && next.independent(crossed) {
                    code[i..=j].rotate_right(1);
                    op = next;
                    break;
                }
                crossed.read |= next.read;
                crossed.write |= next.write;
            }
        }
        // Leave two slots after a load, one after other producers in
        // Stagger and Ahead. Never insert an instruction to fill a gap.
        load = if previous & 1 != 0 { previous } else { 0 };
        previous = if code[i] & 127 == 3 || matches!(mode, TraceMode::Stagger | TraceMode::Ahead) {
            op.write
        } else {
            0
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TraceMode::{Ahead, Latency, Stagger};

    const LOAD: u32 = 0x0003_2283; // lw x5,0(x6)
    const USE: u32 = 0x0053_83b3; // add x7,x7,x5
    const OTHER: u32 = 0x0014_0413; // addi x8,x8,1
    const CLEAR: u32 = 0x0000_0493; // li x9,0

    #[test]
    fn fills_load_slots_without_counting_removed_words() {
        let mut code = [LOAD, NOP, USE, OTHER, CLEAR];
        run(&mut code, &[0; 5], Latency);
        assert_eq!(code, [LOAD, NOP, OTHER, CLEAR, USE]);
        let mut arithmetic = [0x0013_0293, USE, OTHER];
        let saved = arithmetic;
        run(&mut arithmetic, &[0; 3], Latency);
        assert_eq!(arithmetic, saved);
        run(&mut arithmetic, &[0; 3], Stagger);
        assert_eq!(arithmetic, [saved[0], OTHER, USE]);
        let mut early = [OTHER, CLEAR, LOAD, USE];
        run(&mut early, &[1, 0, 0, 0], Ahead);
        assert_eq!(early, [LOAD, OTHER, CLEAR, USE]);
    }

    #[test]
    fn linked_dispatch_and_branch_targets_stop_motion() {
        use crate::rv32::{compact, jal};
        // The middle dispatch entry or a direct edge can start at OTHER.
        // Without either edge the load consumer can move after CLEAR.
        for (entry, tail, movable) in [
            (16, 0x8067, false),
            (8, compact::branch(0x63, (-8i32) as u32), false),
            (8, 0x8067, true),
        ] {
            let mut image = vec![jal(12), 8, entry, LOAD, USE, OTHER, CLEAR, tail];
            compact::pack_with(&mut image, 2, 1, 8, |words, labels| {
                run(words, labels, Latency);
                if movable {
                    assert_eq!(words[..4], [LOAD, OTHER, CLEAR, USE]);
                } else {
                    assert_eq!(words[..4], [LOAD, USE, OTHER, CLEAR]);
                }
            })
            .expect("valid linked RV32 code");
        }
    }

    #[test]
    fn respects_register_hazards_memory_order_and_boundaries() {
        for mode in [Latency, Stagger, Ahead] {
            for blocked in [
                0x0003_8413, // reads x7
                0x0014_0393, // writes x7
                0x0014_0293, // overwrites x5
                0x0053_2023, // stores x5
            ] {
                let mut code = [LOAD, USE, blocked];
                run(&mut code, &[0; 3], mode);
                assert_eq!(code, [LOAD, USE, blocked]);
            }
            for barrier in [0x63, 0x6f, 0x8067, 0x317, 0x0313_809f, 0x8312_809f] {
                let mut code = [LOAD, USE, barrier, OTHER];
                run(&mut code, &[0; 4], mode);
                assert_eq!(code, [LOAD, USE, barrier, OTHER]);
            }
            for labels in [[0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]] {
                let mut code = [LOAD, USE, NOP, OTHER];
                run(&mut code, &labels, mode);
                assert_eq!(code, [LOAD, USE, NOP, OTHER]);
            }
        }
        let mut code = [0x00a5_2023, LOAD, 0x0006_2683];
        let original = code;
        early_loads(&mut code, &[0; 3]);
        assert_eq!(code, original);
        let mut conflict = [LOAD, 0x0072_a023, 0x0006_2683];
        let original = conflict;
        run(&mut conflict, &[0; 3], Stagger);
        assert_eq!(conflict, original);
    }
}
