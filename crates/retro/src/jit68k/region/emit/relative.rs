//! Represent selected address registers as wrapping offsets from BASE
//! between the ABI save and restore. Translate all paths together, including
//! cold copies, ROM retries and the exits that store absolute guest state.
use super::{A, BASE, Code, EA, Inst, MAX_WORDS, Reg, TraceMode, Word};
use femtochess_rv32::{Alu, AluImm};

/// The registers, a bit for each.
pub(super) fn registers(mode: TraceMode) -> Option<u32> {
    let board = A.at(4).bit();
    let stack = A.at(7).bit();
    match mode {
        TraceMode::RelBoard => Some(board),
        TraceMode::RelStack => Some(stack),
        TraceMode::RelSet => Some(board | stack | A.at(1).bit()),
        _ => None,
    }
}

fn base_op(rd: Reg, rs1: Reg, subtract: bool) -> Word {
    Inst::Alu {
        op: if subtract { Alu::Sub } else { Alu::Add },
        rd,
        rs1,
        rs2: BASE,
    }
    .encode()
}

fn adjust(out: &mut Vec<Word>, mask: u32, subtract: bool) {
    let registers = (0..32).map(Reg::new).filter(|reg| mask & reg.bit() != 0);
    out.extend(registers.map(|reg| base_op(reg, reg, subtract)));
}

fn target(at: usize, word: Word) -> Option<usize> {
    let words = word.offset()?;
    (words & 3 == 0).then_some(())?;
    at.checked_add_signed((words / 4).try_into().ok()?)
}

// Through an indexed addition and optional signed displacement there is
// exactly one copy of BASE to cancel. No independent entry can bypass it.
fn relative_span(code: &[Word], labels: &[usize]) -> Option<usize> {
    let adds_offset = |word: &Word| {
        matches!(
            word.inst(),
            Inst::AluImm {
                op: AluImm::Addi,
                rd: EA,
                rs1: EA,
                ..
            }
        )
    };
    let n = if code.get(1).is_some_and(adds_offset) {
        2
    } else {
        1
    };
    (code.get(n) == Some(&base_op(EA, EA, true)) && labels[1..=n].iter().all(|&x| x == 0))
        .then_some(n)
}

/// Whether the sum or the difference has the same copies of BASE as its result.
fn keeps_one_base(inst: Inst, mask: u32) -> bool {
    match inst {
        Inst::AluImm {
            op: AluImm::Addi, ..
        } => true,
        Inst::Alu {
            op: Alu::Add,
            rs1,
            rs2,
            ..
        } => rs1 != rs2 && ((rs1.bit() | rs2.bit()) & mask).is_power_of_two(),
        Inst::Alu {
            op: Alu::Sub, rs2, ..
        } => mask & rs2.bit() == 0,
        _ => false,
    }
}

// Keep the original linked code intact until every new displacement fits.
// Reuse each label marker for its new index once it has been visited.
pub(super) fn rewrite(
    code: &mut Code,
    start: usize,
    restore: std::ops::Range<usize>,
    mask: u32,
) -> Option<Vec<usize>> {
    let mut map = vec![0; code.len() + 1];
    for entry in 0..code.entries() {
        let at = code.entry(entry).filter(|&at| at >= start)?;
        *map.get_mut(at)? = 1;
    }
    for (at, &word) in code.iter().enumerate().skip(start) {
        if word.offset().is_some() {
            let to = target(at, word).filter(|&to| to >= start)?;
            *map.get_mut(to)? = 1;
        }
    }

    let mut out = code[..start].to_vec();
    let mut i = start;
    while i < code.len() {
        let word = code[i];
        let inst = word.inst();
        map[i] = out.len();
        // The ABI restore loads the caller's s registers, including s9
        // (also used for guest A1). It is outside the guest register map.
        let (src, dst) = (word.reads() & mask, word.writes() & mask);
        if restore.contains(&i) || src | dst == 0 {
            out.push(word);
            i += 1;
            continue;
        }
        if !word.is_plain() {
            return None;
        }
        let one_base = keeps_one_base(inst, mask);
        match inst {
            Inst::AluImm {
                op: AluImm::Addi,
                rd,
                rs1,
                value,
            } if value.value() == 0 && src == 0 => out.push(base_op(rd, rs1, true)),
            Inst::Alu {
                op: Alu::Sub,
                rd,
                rs1,
                rs2: BASE,
            } if dst == 0 => out.push(Inst::copy(rd, rs1).encode()),
            _ if one_base && src != 0 && dst != 0 => out.push(word),
            _ if one_base
                && word.writes() == EA.bit()
                && let Some(n) = relative_span(&code[i..], &map[i..]) =>
            {
                out.extend_from_slice(&code[i..i + n]);
                i += n;
            }
            Inst::AluImm {
                op: AluImm::Addi,
                rd,
                rs1,
                value,
            } if value.value() == 0 && dst == 0 => out.push(base_op(rd, rs1, false)),
            _ => {
                // A less common use such as MOVEM, comparison, or a long
                // index consumes the original bits. No branch can observe
                // these registers until the representation is restored.
                adjust(&mut out, src, false);
                out.push(word);
                adjust(&mut out, src | dst, true);
            }
        }
        i += 1;
    }
    if out.len() + code.entries() + 1 > MAX_WORDS {
        return None;
    }
    map[i] = out.len();
    for (at, &word) in code.iter().enumerate().skip(start) {
        if let Some(to) = target(at, word) {
            let distance = i32::try_from(map[to]).ok()? - i32::try_from(map[at]).ok()?;
            out[map[at]] = word.with_offset(distance * 4).ok()?;
        }
    }
    code.truncate(0);
    code.extend(out);
    for entry in 0..code.entries() {
        let at = code.entry(entry).map(|at| map[at]);
        code.set_entry(entry, at);
    }
    Some(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_rv32::{Emitter, Test};

    const R: Reg = A.at(4);
    const S0: Reg = Reg::new(8);

    /// Code whose first two instructions are not to change, with its entries.
    fn code(entries: &[usize], write: impl FnOnce(&mut Code)) -> Code {
        let mut code = Code::with_capacity(entries.len(), 16).expect("room");
        code.extend([Word::NOP; 2]);
        write(&mut code);
        for (entry, &at) in entries.iter().enumerate() {
            code.set_entry(entry, Some(at));
        }
        code
    }

    fn index(code: &mut Code) {
        code.add(EA, R, S0);
    }
    fn step(code: &mut Code) {
        code.addi(EA, EA, -4);
    }
    fn unbase(code: &mut Code) {
        code.push(base_op(EA, EA, true));
    }
    fn save(code: &mut Code) {
        code.sw(R, S0, 0);
    }
    fn change(code: &mut Code, subtract: bool) {
        code.push(base_op(R, R, subtract));
    }

    #[test]
    fn guest_a1_is_relative_but_the_callers_saved_s9_stays_absolute() {
        let s9 = A.at(1);
        let load = |code: &mut Code| code.lw(s9, Reg::SP, 40);
        let mut before = code(&[2], |code| {
            load(code);
            load(code);
            code.ret();
        });
        let map = rewrite(&mut before, 2, 3..5, s9.bit()).expect("in reach");
        assert_eq!(map[3], 4);
        let after = code(&[2], |code| {
            load(code);
            code.push(base_op(s9, s9, true));
            load(code);
            code.ret();
        });
        assert_eq!(before[..], after[..]);
    }

    #[test]
    fn folds_one_base_and_relocates_both_edges() {
        let mut before = code(&[2, 7], |code| {
            code.branch_to(Test::Eq, Reg::ZERO, Reg::ZERO, 7);
            index(code);
            step(code);
            unbase(code);
            save(code);
            code.jump_to(2);
        });
        let map = rewrite(&mut before, 2, 0..0, R.bit()).expect("in reach");
        assert_eq!(map[7], 8);
        let after = code(&[2, 8], |code| {
            code.branch_to(Test::Eq, Reg::ZERO, Reg::ZERO, 8);
            index(code);
            step(code);
            change(code, false);
            save(code);
            change(code, true);
            code.jump_to(2);
        });
        assert_eq!(before[..], after[..]);
        assert_eq!(before.entry(1), after.entry(1));
    }

    #[test]
    fn never_skips_a_dispatch_or_branch_entry() {
        type Write = fn(&mut Code);
        let cases: [(usize, Write); 4] = [
            (3, |code| code.ret()),
            (4, |code| code.ret()),
            (2, |code| code.jump_to(3)),
            (2, |code| code.branch_to(Test::Eq, Reg::ZERO, Reg::ZERO, 4)),
        ];
        for (entry, tail) in cases {
            let mut before = code(&[2, entry], |code| {
                index(code);
                step(code);
                unbase(code);
                tail(code);
            });
            let map = rewrite(&mut before, 2, 0..0, R.bit()).expect("in reach");
            let after = code(&[], |code| {
                change(code, false);
                index(code);
                change(code, true);
                step(code);
                unbase(code);
            });
            assert_eq!(before[..7], after[..]);
            assert_eq!(map[4], 6);
        }
    }

    #[test]
    fn a_second_relative_operand_still_needs_both_absolute_inputs() {
        for other in [R, A.at(1)] {
            let mut before = code(&[2], |code| {
                code.add(EA, R, other);
                unbase(code);
                code.ret();
            });
            let mask = R.bit() | other.bit();
            let map = rewrite(&mut before, 2, 0..0, mask).expect("in reach");
            assert_eq!(before[map[3]], base_op(EA, EA, true));
            assert_eq!(map[3], if other == R { 5 } else { 7 });
        }
    }

    #[test]
    fn leave_original_intact_on_a_long_branch_or_unsupported_transfer() {
        let distant = code(&[2], |code| {
            code.branch_to(Test::Eq, Reg::ZERO, Reg::ZERO, 2 + 1023);
            for _ in 0..1022 {
                save(code);
            }
            code.ret();
        });
        let transfer = code(&[2], |code| {
            save(code);
            code.branch_to(Test::Eq, R, Reg::ZERO, 2);
            code.ret();
        });
        for mut code in [distant, transfer] {
            let original = code.to_vec();
            assert!(rewrite(&mut code, 2, 0..0, R.bit()).is_none());
            assert_eq!(code[..], original);
        }
    }
}
