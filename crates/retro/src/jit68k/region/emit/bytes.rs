//! Reuse byte addresses inside single-entry, prepaid paths. Only unresolved guard branches may leave
//! the path. A ROM retry rejoins before its load, without changing V.
use super::{A, Alu, BASE, Builder, D, EA, Inst, LIMIT, RAM, Reg, Resume, T, V, Word};
use femtochess_rv32::{AluImm, BranchOffset, Imm, Load, Test, Unary};

const RANGE: Word = range(LIMIT);
const POINTER: Word = Inst::Alu {
    op: Alu::Add,
    rd: EA,
    rs1: EA,
    rs2: RAM,
}
.encode();
const OFFSET: Word = Inst::Alu {
    op: Alu::Sub,
    rd: EA,
    rs1: EA,
    rs2: BASE,
}
.encode();
/// The start of the RAM is half the reach of an immediate before its pointer.
const FIRST: i32 = -2048;
const LOAD: Word = load(Imm::constant(FIRST));

/// The guard of the byte at EA, whose exit is still to come.
const fn range(limit: Reg) -> Word {
    Inst::Branch {
        test: Test::Geu,
        rs1: EA,
        rs2: limit,
        offset: BranchOffset::ZERO,
    }
    .encode()
}

const fn load(offset: Imm) -> Word {
    Inst::Load {
        op: Load::Lbu,
        rd: V,
        base: EA,
        offset,
    }
    .encode()
}

fn linear(word: Word) -> bool {
    word.is_plain() || word.is_open_branch()
}

/// The registers that hold a place of the RAM, or its limits.
const FIXED: u32 = EA.bit() | RAM.bit() | BASE.bit() | LIMIT.bit();

#[derive(Clone, Copy)]
struct Read {
    start: usize,
    index: Reg,
    base: Reg,
    displacement: i32,
}

impl Builder<'_> {
    // Match the exact SEXT.H / ADD / optional ADDI / SUB sequence for
    // d8(An,Dn.W). Accept only a byte test or a move to a data register.
    fn indexed_byte(&self, guard: usize) -> Option<Read> {
        let g = &self.guards[guard];
        let Resume::Interpret(pc) = g.recovery.resume else {
            return None;
        };
        let op = self.peek(pc)?;
        if op & 0xfff8 != 0x4a30 && op & 0xf1f8 != 0x1030 {
            return None;
        }
        let at = g.site;
        if g.recovery.rom_probe != Some(guard)
            || self.code.get(at..at + 3)? != [RANGE, POINTER, LOAD]
            || self.code[at - 1] != OFFSET
        {
            return None;
        }
        let (start, displacement) = match self.code[at - 2].inst() {
            Inst::AluImm {
                op: AluImm::Addi,
                rd: EA,
                rs1: EA,
                value,
            } => (at - 4, value.value()),
            _ => (at - 3, 0),
        };
        let (
            Inst::Unary {
                op: Unary::SextH,
                rd: T,
                rs1: index,
            },
            Inst::Alu {
                op: Alu::Add,
                rd: EA,
                rs1: T,
                rs2: base,
            },
        ) = (self.code[start].inst(), self.code[start + 1].inst())
        else {
            return None;
        };
        if !D.contains(index) || !A.contains(base) {
            return None;
        }
        Some(Read {
            start,
            index,
            base,
            displacement,
        })
    }

    pub(super) fn pair_reads(&mut self, start: usize, guards: usize) {
        let mut previous = None;
        for i in guards..self.guards.len() {
            let Some(b) = self.indexed_byte(i) else {
                continue;
            };
            let Some((j, a)) = previous.replace((i, b)) else {
                continue;
            };
            let gap = b.displacement - a.displacement;
            let first = self.guards[j].site;
            let second = self.guards[i].site;
            if a.start < start
                || a.index != b.index
                || a.base != b.base
                || !(1..=255).contains(&gap)
                || first + 3 > b.start
                || !self.code[start..second].iter().copied().all(linear)
                || self.code[first + 3..b.start]
                    .iter()
                    .any(|word| word.writes() & (a.index.bit() | a.base.bit() | FIXED) != 0)
            {
                continue;
            }
            // Require both offsets in primary RAM. A miss, including a
            // possible ROM read, returns at the original first operation
            // before either read. Preserve the branch between the loads.
            // Use one freed word at the second address calculation for
            // ADDI T,LIMIT,-gap. No label crosses this single-entry span.
            self.erase_guard(i);
            self.code.copy_within(first..b.start, first + 1);
            self.code.replace(first, Inst::addi(T, LIMIT, -gap));
            self.code[first + 1] = range(T);
            self.guards[j].recovery.rom_probe = None;
            for g in &mut self.guards[j..i] {
                g.site += 1;
            }
            self.code[b.start + 1..second + 2].fill(Word::NOP);
            let next = Imm::new(FIRST + gap).map(|offset| load(offset).inst());
            self.code.replace(second + 2, next);
            return;
        }
    }
}
