//! Reuse byte addresses and postpone overwritten register merges inside
//! single-entry, prepaid paths. Only unresolved guard branches may leave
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

/// Keeps the upper 24 bits of `reg`.
const fn mask(reg: Reg) -> Word {
    Inst::AluImm {
        op: AluImm::Andi,
        rd: reg,
        rs1: reg,
        value: Imm::constant(!255),
    }
    .encode()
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

    // ANDI Dn,Dn,-256 / OR Dn,Dn,V only changes the low byte.
    // If a second mask kills that byte before any read, keep the old
    // value in V for intervening exits and merge it there instead.
    pub(super) fn defer_bytes(&mut self, start: usize, guards: usize) {
        let mut candidate = None;
        let mut saved = false;
        let mut next = guards;
        for at in start..self.code.len() {
            let word = self.code[at];
            if !linear(word) {
                break;
            }
            let masked = D.iter().find(|&(_, reg)| word == mask(reg));
            let masked = masked.map(|(_, reg)| reg);
            if let Some((site, reg, first)) = candidate {
                if at == site + 1 {
                    continue;
                }
                if masked == Some(reg) {
                    self.code[site..site + 2].fill(Word::NOP);
                    for g in &mut self.guards[first..next] {
                        g.recovery.merge_byte = Some(reg);
                    }
                    candidate = None;
                } else if (word.reads() | word.writes()) & reg.bit() != 0 {
                    candidate = None;
                }
            }
            if matches!(word.inst(), Inst::Branch { .. }) {
                if self.guards.get(next).is_none_or(|g| g.site != at) {
                    break;
                }
                if !saved || self.guards[next].recovery.merge_byte.is_some() {
                    candidate = None;
                }
                next += 1;
            }
            if word.writes() & V.bit() != 0 {
                saved = false;
            }
            if let Some(reg) = masked {
                let merge = Inst::Alu {
                    op: Alu::Or,
                    rd: reg,
                    rs1: reg,
                    rs2: V,
                };
                if self.code.get(at + 1) == Some(&merge.encode()) {
                    candidate = Some((at, reg, next));
                    saved = true;
                }
            }
        }
    }
}
