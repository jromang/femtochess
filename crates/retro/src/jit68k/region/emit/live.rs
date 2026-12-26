//! Only a prepaid run has a single entry across guest branches. A failed
//! guard must still see the state just before its original instruction.
#[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
mod byte_test;
mod width;

use super::{Code, Guard, Inst, Recovery, Reg, TraceMode, Word, single_entry};
#[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
use femtochess_rv32::{Alu, AluImm, Unary};

const ZERO: u32 = Reg::ZERO.bit();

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

    fn push(&mut self, words: &mut Vec<Word>, word: Word) -> bool {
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
        words.push(word);
        self.count += 1;
        true
    }

    pub(super) fn emit(self, words: &[Word], code: &mut Code) {
        if self.count != 0 {
            let start = usize::from(self.offset);
            code.extend(words[start..start + self.len()].iter().rev().copied());
        }
    }
}

// Walk backwards up to each guard. A pure operation can run on the
// taken edge alone if its result dies on fallthrough and none of the
// instructions left behind clobbers its operands or destination.
fn sink(code: &mut [Word], guards: &mut [Guard<Recovery>], start: usize, words: &mut Vec<Word>) {
    let mut live = u32::MAX;
    // Each preceding guard must also preserve the values used by
    // this guard's replay, even when the hot path never reads them.
    let mut incoming = u32::MAX;
    let mut writes = 0;
    let mut replay = None;
    let mut branches = guards.iter_mut().rev();
    for i in (start..code.len()).rev() {
        let word = code[i];
        let uses = word.reads();
        let written = word.writes();
        if matches!(word.inst(), Inst::Branch { .. }) {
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
        } else if written & !ZERO == 0 {
            // A store, or nothing at all.
            live |= uses;
            incoming |= uses;
        } else {
            incoming = (incoming & !written) | uses;
            if word.is_pure()
                && live & written == 0
                && writes & (uses | written) == 0
                && replay.as_mut().is_some_and(|r| r.push(words, word))
            {
                code[i] = Word::NOP;
            } else {
                writes |= written;
                live = (live & !written) | uses;
            }
        }
    }
}

pub(super) fn optimize(
    code: &mut [Word],
    guards: &mut [Guard<Recovery>],
    start: usize,
    mode: TraceMode,
    words: &mut Vec<Word>,
) {
    // Relative branches and jump targets inside the run require their
    // own dataflow. Keep the whole run intact in that case.
    let end = single_entry(code, start);
    if code[end..]
        .iter()
        .any(|word| word.offset().is_some_and(|bytes| bytes < 0))
    {
        return;
    }
    let code = &mut code[..end];
    let n = guards.partition_point(|g| g.site < end);
    let guards = &mut guards[..n];
    let mut branches = guards.iter();
    for (i, word) in code.iter().enumerate().skip(start) {
        let is_guard =
            word.is_open_branch() && branches.next().is_some_and(|guard| guard.site == i);
        if !word.is_plain() && !is_guard {
            return;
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
fn narrow(code: &mut [Word]) {
    const ALL: u32 = u32::MAX;
    let mut need = Need([ALL; 32]);
    for word in code.iter_mut().rev() {
        let inst = word.inst();
        match inst {
            Inst::Branch { .. } => need.0.fill(ALL),
            Inst::Store {
                op, value, base, ..
            } => {
                need.add(base, ALL);
                need.add(value, stored(op));
            }
            Inst::Lui { rd, .. } => {
                need.take(rd);
            }
            Inst::Load { rd, base, .. } => {
                need.take(rd);
                need.add(base, ALL);
            }
            Inst::Alu { rd, .. }
            | Inst::AluImm { rd, .. }
            | Inst::Shift { rd, .. }
            | Inst::Unary { rd, .. }
                if rd != Reg::ZERO =>
            {
                let bits = need.take(rd);
                if bits == 0 {
                    *word = Word::NOP;
                } else if let Some((from, kept, signed)) = field(inst) {
                    if bits & !kept == 0 {
                        *word = if from == rd {
                            Word::NOP
                        } else {
                            Inst::copy(rd, from).encode()
                        };
                    }
                    need.add(from, bits & kept);
                    if signed && bits & !kept != 0 {
                        need.add(from, (kept >> 1) + 1);
                    }
                } else {
                    need.operands(inst, bits);
                }
            }
            _ => {}
        }
    }
}

/// The bits of each register that somebody wants.
#[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
struct Need([u32; 32]);

#[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
impl Need {
    fn slot(&mut self, reg: Reg) -> &mut u32 {
        &mut self.0[reg.bit().trailing_zeros() as usize]
    }

    fn add(&mut self, reg: Reg, bits: u32) {
        *self.slot(reg) |= bits;
    }

    fn take(&mut self, reg: Reg) -> u32 {
        std::mem::take(self.slot(reg))
    }

    fn operands(&mut self, inst: Inst, bits: u32) {
        let below = u32::MAX >> bits.leading_zeros();
        let (rs1, rs2, bits) = match inst {
            Inst::Alu { op, rs1, rs2, .. } => {
                let bits = match op {
                    Alu::Add | Alu::Sub => below,
                    Alu::Xor | Alu::Or | Alu::And => bits,
                    _ => u32::MAX,
                };
                (rs1, Some(rs2), bits)
            }
            Inst::AluImm {
                op: AluImm::Addi,
                rs1,
                ..
            } => (rs1, None, below),
            Inst::AluImm { rs1, .. } | Inst::Shift { rs1, .. } | Inst::Unary { rs1, .. } => {
                (rs1, None, u32::MAX)
            }
            _ => return,
        };
        self.add(rs1, bits);
        if let Some(rs2) = rs2 {
            self.add(rs2, bits);
        }
    }
}

#[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
fn stored(op: femtochess_rv32::Store) -> u32 {
    match op {
        femtochess_rv32::Store::Sb => 255,
        femtochess_rv32::Store::Sh => 65535,
        femtochess_rv32::Store::Sw => u32::MAX,
    }
}

/// The register of which an instruction keeps some bits, which, and whether it extends them with
/// their sign.
#[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
fn field(inst: Inst) -> Option<(Reg, u32, bool)> {
    Some(match inst {
        Inst::Unary { op, rs1, .. } => match op {
            Unary::SextB => (rs1, 255, true),
            Unary::SextH => (rs1, 65535, true),
            Unary::ZextH => (rs1, 65535, false),
            _ => return None,
        },
        Inst::AluImm {
            op: AluImm::Andi,
            rs1,
            value,
            ..
        } => (rs1, value.value().cast_unsigned(), false),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
