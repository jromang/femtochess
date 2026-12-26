//! What is done to every translation before it is compressed. An instruction keeps its place until
//! then: one that is not needed becomes a [`Word::NOP`], which compression leaves out.

use crate::code::{distance, position};
use crate::imm::{Amount, Imm};
use crate::inst::{Inst, Load, Shift, Unary, Word};
use crate::{Error, Reg};

const ALL: u32 = u32::MAX;

/// A value made by `prev` and then extended with its sign by `next`, made so by `prev` alone. A
/// shift by 16 comes before the extension where a big-endian word is read.
#[inline]
fn signed_result(prev: Word, next: Word) -> Option<Word> {
    if !next.is_sign_extension() {
        return None;
    }
    let Inst::Unary { op, rd, .. } = next.inst() else {
        return None;
    };
    Some(match (prev.inst(), op) {
        (
            Inst::Load {
                op: Load::Lbu,
                base,
                offset,
                ..
            },
            Unary::SextB,
        ) => Inst::Load {
            op: Load::Lb,
            rd,
            base,
            offset,
        }
        .encode(),
        (
            Inst::Load {
                op: Load::Lhu,
                base,
                offset,
                ..
            },
            Unary::SextH,
        ) => Inst::Load {
            op: Load::Lh,
            rd,
            base,
            offset,
        }
        .encode(),
        (
            Inst::Shift {
                op: Shift::Srli,
                rs1,
                amount,
                ..
            },
            Unary::SextH,
        ) if amount == Amount::HALF => Inst::Shift {
            op: Shift::Srai,
            rd,
            rs1,
            amount,
        }
        .encode(),
        _ => return None,
    })
}

/// Where a jump that only jumps goes, from instruction `at`.
fn plain_jump(code: &[Word], at: usize) -> Option<usize> {
    let word = code.get(at).filter(|word| word.is_jump())?;
    position(at, word.offset()?)
}

/// Shortens chains of direct jumps, before the places that are jumped to are marked. Others can
/// still go to a jump in the middle of a chain. The work is bounded even for loops of jumps, and
/// for the strangest of the guests' ROMs. Returns how many were changed.
pub(crate) fn thread_edges(code: &mut [Word]) -> u32 {
    let mut changed = 0;
    for at in 0..code.len() {
        let word = code[at];
        let Some(mut to) = word.offset().and_then(|bytes| position(at, bytes)) else {
            continue;
        };
        if word.is_call() {
            continue;
        }
        for _ in 0..8 {
            let Some(next) = plain_jump(code, to) else {
                break;
            };
            if next == at || next == to || next >= code.len() {
                break;
            }
            let Ok(shorter) = word.with_offset(distance(at, next)) else {
                break;
            };
            code[at] = shorter;
            to = next;
        }
        changed += u32::from(code[at] != word);
    }
    changed
}

/// Works on `code`, which is entered at `entries` and wherever one of its jumps goes, and after
/// each of its calls. `needs` has room for a set of registers for each instruction and one more,
/// all of them empty.
pub(crate) fn linked(
    code: &mut [Word],
    entries: impl Iterator<Item = usize>,
    needs: &mut [u32],
) -> Result<(), Error> {
    thread_edges(code);
    mark(code, entries, needs)?;
    skip_jumps(code, needs);
    prune(code, needs)
}

fn mark(
    code: &[Word],
    entries: impl Iterator<Item = usize>,
    needs: &mut [u32],
) -> Result<(), Error> {
    needs[code.len()] = ALL;
    for at in entries {
        *needs.get_mut(at).ok_or(Error::Destination(at))? = ALL;
    }
    for (at, word) in code.iter().enumerate() {
        let Some(bytes) = word.offset() else {
            continue;
        };
        if word.is_call() {
            needs[at + 1] = ALL;
        }
        let to = position(at, bytes).and_then(|to| needs.get_mut(to));
        *to.ok_or(Error::Destination(at))? = ALL;
    }
    Ok(())
}

/// A branch over a jump that is not far becomes the opposite branch, to where the jump goes. Not
/// if something else goes to the jump.
fn skip_jumps(code: &mut [Word], needs: &[u32]) {
    for at in 1..code.len() {
        if !code[at].is_jump() {
            continue;
        }
        let Some(bytes) = code[at].offset() else {
            continue;
        };
        if bytes == 4 {
            code[at] = Word::NOP;
            continue;
        }
        let before = code[at - 1];
        if needs[at] == 0
            && before.is_branch()
            && before.offset() == Some(8)
            && let Ok(direct) = before.inverted().with_offset(bytes + 4)
        {
            code[at - 1] = direct;
            code[at] = Word::NOP;
        }
    }
}

/// Takes out the instructions whose result nobody wants, going backwards over the code. `needs` is
/// zero for one that is only ever reached from the one before it, and otherwise has all registers,
/// until the walk has passed it: then those that it needs.
fn prune(code: &mut [Word], needs: &mut [u32]) -> Result<(), Error> {
    let mut live = ALL;
    for at in (0..code.len()).rev() {
        let mut word = code[at];
        if !word.is_plain() {
            let needed = |bytes| {
                let to = position(at, bytes).and_then(|to| needs.get(to));
                to.copied().ok_or(Error::Destination(at))
            };
            live = match word.offset() {
                // Both ways, that of a failed check included, may look at what arrives here.
                Some(bytes) if word.is_branch() => live | needed(bytes)? | word.reads(),
                Some(bytes) if word.is_jump() => needed(bytes)?,
                // Calls and indirect jumps may look at every register.
                _ => ALL,
            };
            needs[at] = live;
            continue;
        }
        let is_entered = needs[at] != 0;
        let written = word.writes();
        if written & !Reg::ZERO.bit() != 0 && live & written == 0 && word.is_pure() {
            code[at] = Word::NOP;
        } else {
            live &= !written;
            if at != 0
                && !is_entered
                && let Some(source) = word.first_operand()
                && source != Reg::ZERO
                && live & source.bit() == 0
            {
                let before = code[at - 1];
                if before.writes() == source.bit()
                    && let Some(signed) = signed_result(before, word)
                {
                    // The one before does it all, and is visited next.
                    code[at - 1] = signed;
                    code[at] = Word::NOP;
                    live |= written;
                    continue;
                }
                word = without_sum(before, word, source);
                code[at] = word;
            }
            live |= word.reads();
        }
        if is_entered {
            needs[at] = live;
        }
    }
    Ok(())
}

/// Does what `word` does without the value that the one before it makes for it in `source`, which
/// nobody else wants, if that is a sum with a constant.
#[inline]
fn without_sum(before: Word, word: Word, source: Reg) -> Word {
    let Some((rd, input, value)) = before.sum() else {
        return word;
    };
    if rd != source || input == source {
        return word;
    }
    // The addition stays, for the pass to find it dead: if it copies a register, another
    // operand may still read the copy (as in `add t0, t0, t0`).
    if value == Imm::ZERO {
        word.with_first_operand(input)
    } else {
        add_to_offset(word, input, value).unwrap_or(word)
    }
}

/// A load or an `addi` from `base` and `more` than its own constant, if the sum is one.
fn add_to_offset(word: Word, base: Reg, more: Imm) -> Option<Word> {
    let own = word.addend()?;
    // One that is out of an immediate's reach leaves the addition where it is.
    match Imm::new(own.value() + more.value()) {
        Ok(sum) => Some(word.with_first_operand(base).with_addend(sum)),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests;
