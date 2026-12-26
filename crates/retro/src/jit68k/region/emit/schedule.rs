//! Schedule the ordered part of a linked Fidelity search image. All
//! register numbers are physical here. RV32C relaxation still follows.
use super::{Inst, Reg, TraceMode, Word};

#[derive(Clone, Copy, Default)]
struct Effects {
    read: u32,
    write: u32,
}

impl Effects {
    /// `None` for control flow, PC-relative addressing and P4 vector ops,
    /// which are barriers: the postincrements of vector pointers too.
    fn decode(word: Word) -> Option<Self> {
        if !word.is_plain() {
            return None;
        }
        // Bit zero orders all loads and stores, including accesses
        // through different base registers that might alias.
        let memory = Reg::ZERO.bit();
        let (read, write) = (word.reads() & !memory, word.writes() & !memory);
        Some(match word.inst() {
            Inst::Load { .. } | Inst::Store { .. } => Self {
                read,
                write: write | memory,
            },
            _ => Self { read, write },
        })
    }

    fn independent(self, other: Self) -> bool {
        self.read & other.write == 0 && self.write & (other.read | other.write) == 0
    }
}

// Pull a load ahead of up to two independent operations. A label on
// the first operation stays at the start of the resulting permutation.
fn early_loads(code: &mut [Word], labels: &[u32]) {
    for i in 1..code.len() {
        let Some(load) = Effects::decode(code[i]).filter(|_| is_load(code[i])) else {
            continue;
        };
        let mut start = i;
        let mut slots = 2;
        while start > 0 && slots != 0 && labels[start] == 0 {
            let w = code[start - 1];
            if !Effects::decode(w).is_some_and(|op| load.independent(op)) {
                break;
            }
            slots -= usize::from(w != Word::NOP);
            start -= 1;
        }
        code[start..=i].rotate_right(1);
    }
}

fn is_load(word: Word) -> bool {
    matches!(word.inst(), Inst::Load { .. })
}

pub(super) fn run(code: &mut [Word], labels: &[u32], mode: TraceMode) {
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
        if code[i] == Word::NOP {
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
                if code[j] != Word::NOP && next.read & busy == 0 && next.independent(crossed) {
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
        previous = if is_load(code[i]) || matches!(mode, TraceMode::Stagger | TraceMode::Ahead) {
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
    use femtochess_rv32::{Code, Emitter, Header, Test};

    fn x(number: u8) -> Reg {
        Reg::new(number)
    }

    fn one(write: impl FnOnce(&mut Code)) -> Word {
        let mut code = Code::default();
        write(&mut code);
        code[0]
    }

    /// A load, what uses it, and two instructions that have nothing to do with them.
    fn words() -> [Word; 4] {
        [
            one(|code| code.lw(x(5), x(6), 0)),
            one(|code| code.add(x(7), x(7), x(5))),
            one(|code| code.addi(x(8), x(8), 1)),
            one(|code| code.li(x(9), 0)),
        ]
    }

    #[test]
    fn fills_load_slots_without_counting_removed_words() {
        let [load, user, other, clear] = words();
        let nop = Word::NOP;
        let mut code = [load, nop, user, other, clear];
        run(&mut code, &[0; 5], Latency);
        assert_eq!(code, [load, nop, other, clear, user]);
        let saved = [one(|code| code.addi(x(5), x(6), 1)), user, other];
        let mut arithmetic = saved;
        run(&mut arithmetic, &[0; 3], Latency);
        assert_eq!(arithmetic, saved);
        run(&mut arithmetic, &[0; 3], Stagger);
        assert_eq!(arithmetic, [saved[0], other, user]);
        let mut early = [other, clear, load, user];
        run(&mut early, &[1, 0, 0, 0], Ahead);
        assert_eq!(early, [load, other, clear, user]);
    }

    #[test]
    fn linked_dispatch_and_branch_targets_stop_motion() {
        // The middle dispatch entry or a direct edge can start at `other`.
        // Without either edge the load consumer can move after `clear`.
        let [load, user, other, clear] = words();
        for (entry, back, movable) in [(2, false, false), (0, true, false), (0, false, true)] {
            let mut code = Code::with_capacity(2, 8).expect("room");
            code.set_entry(0, Some(0));
            code.set_entry(1, Some(entry));
            code.extend([load, user, other, clear]);
            if back {
                code.branch_to(Test::Eq, Reg::ZERO, Reg::ZERO, 2);
            }
            code.ret();
            let expected = if movable {
                [load, other, clear, user]
            } else {
                [load, user, other, clear]
            };
            code.finish_compact(Header::Jump, |words, labels| {
                run(words, labels, Latency);
                assert_eq!(words[..4], expected);
            })
            .expect("linked code");
        }
    }

    #[test]
    fn respects_register_hazards_memory_order_and_boundaries() {
        let [load, user, other, _] = words();
        let blocked = [
            one(|code| code.mov(x(8), x(7))),
            one(|code| code.addi(x(7), x(8), 1)),
            one(|code| code.addi(x(5), x(8), 1)),
            one(|code| code.sw(x(5), x(6), 0)),
        ];
        let barriers = [
            one(|code| code.branch_to(Test::Eq, Reg::ZERO, Reg::ZERO, 0)),
            one(|code| code.jump_to(0)),
            one(Emitter::ret),
            one(|code| code.table_address(x(6))),
            one(|code| code.vector_load(super::super::Vector::Q0)),
            one(|code| code.vector_store(super::super::Vector::Q0)),
        ];
        for mode in [Latency, Stagger, Ahead] {
            for blocked in blocked {
                let mut code = [load, user, blocked];
                run(&mut code, &[0; 3], mode);
                assert_eq!(code, [load, user, blocked]);
            }
            for barrier in barriers {
                let mut code = [load, user, barrier, other];
                run(&mut code, &[0; 4], mode);
                assert_eq!(code, [load, user, barrier, other]);
            }
            for labels in [[0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]] {
                let mut code = [load, user, Word::NOP, other];
                run(&mut code, &labels, mode);
                assert_eq!(code, [load, user, Word::NOP, other]);
            }
        }
        let store = |value, base| one(|code| code.sw(value, base, 0));
        let second = one(|code| code.lw(x(13), x(12), 0));
        let original = [store(x(10), x(10)), load, second];
        let mut code = original;
        early_loads(&mut code, &[0; 3]);
        assert_eq!(code, original);
        let original = [load, store(x(7), x(5)), second];
        let mut conflict = original;
        run(&mut conflict, &[0; 3], Stagger);
        assert_eq!(conflict, original);
    }
}
