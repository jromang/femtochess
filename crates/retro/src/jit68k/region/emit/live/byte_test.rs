//! Test a freshly loaded byte directly. 68040 MOVE.B and TST.B leave
//! a signed result in NZ, but BEQ and BNE need only the zero predicate.
//! Materialize the signed result only for guards that leave the run.
use super::super::{CV, Flags, Inst, NZ, V, ZERO};
use super::{Guard, Recovery, Word};
use femtochess_rv32::{Load, Test, Unary};

const SIGN: Word = Inst::Unary {
    op: Unary::SextB,
    rd: NZ,
    rs1: V,
}
.encode();
const CLEAR: Word = Inst::copy(CV, ZERO).encode();

/// Whether it leaves if NZ is zero, or if it is not, and does nothing else with it.
fn tests_nz(word: Word) -> bool {
    matches!(
        word.inst(),
        Inst::Branch {
            test: Test::Eq | Test::Ne,
            rs1: NZ,
            rs2: ZERO,
            ..
        }
    )
}

// The caller has already checked that every branch is a recorded exit.
// ROM probes can rejoin, but preserve V and both flag registers.
pub(super) fn run(code: &mut [Word], guards: &mut [Guard<Recovery>], start: usize) {
    let mut byte = false;
    for i in start..code.len() {
        let word = code[i];
        if word.writes() & V.bit() != 0 {
            byte = matches!(word.inst(), Inst::Load { op: Load::Lbu, .. });
        }
        if !byte || word != SIGN {
            continue;
        }
        let first = guards.partition_point(|g| g.site < i);
        let mut end = first;
        let mut cleared = false;
        let mut available = true;
        for &next in &code[i + 1..] {
            if matches!(next.inst(), Inst::Branch { .. }) {
                let g = &guards[end];
                if !available || !tests_nz(next) && next.reads() & NZ.bit() != 0 {
                    break;
                }
                match g.recovery.flags {
                    Some(Flags::Logical(NZ, 2)) => (),
                    None if cleared => (),
                    _ => break,
                }
                end += 1;
            } else if next.reads() & NZ.bit() != 0 {
                break;
            } else if next.writes() & NZ.bit() != 0 {
                if first != end {
                    code[i] = Word::NOP;
                    for g in &mut guards[first..end] {
                        if tests_nz(code[g.site]) {
                            code[g.site] = code[g.site].with_registers(|d| d, |_| V, |b| b);
                        }
                        g.recovery.flags = Some(Flags::Logical(V, 0));
                    }
                }
                break;
            } else if next.writes() & V.bit() != 0 {
                available = false;
            } else if next.writes() & CV.bit() != 0 {
                cleared = next == CLEAR;
            }
        }
    }
}
