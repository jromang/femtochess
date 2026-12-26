//! What is done to the code that runs the most, before it is compressed: the values that its
//! instructions make are followed from one to the next, to find the constants, to join two
//! instructions in one, and to move the temporary ones to the registers that compressed
//! instructions can name.
//!
//! What is read from memory is never taken as known. Calls, returns and indirect jumps find every
//! register as its emitter left it.

use crate::code::{distance, position};
use crate::compact::is_short;
use crate::imm::{Imm, Upper};
use crate::inst::{Alu, AluImm, Inst, Shift, Unary, Word};
use crate::{Error, Reg};

/// What was done, for the platform to report.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub samples: u32,
    pub ranges: u32,
    pub constants: u32,
    pub dead: u32,
    pub allocated: u32,
    pub fused: u32,
    pub loops: u32,
}

/// A value: under 32, what a register held at the start of the block; from there on, what an
/// instruction of the block made.
type Value = u16;
const FIRST: usize = 32;

const ALL: u32 = u32::MAX;

/// An instruction with what is known of it. A register has one definition in a straight line of
/// instructions; at every place that something jumps to, it is the emitter's again.
#[derive(Clone, Copy, Debug)]
struct Step {
    word: Word,
    /// The register that it writes, unless it is x0 or the whole of the registers' state is at
    /// stake.
    written: Option<Reg>,
    /// All registers but that one, or none if the whole of their state is at stake.
    keeps: u32,
    /// The registers that it reads, as a set: all of them in that case.
    reads: u32,
    /// The registers that it reads.
    operands: [Option<Reg>; 2],
    /// The values that they hold.
    inputs: [Option<Value>; 2],
    /// Whether something jumps here.
    entry: bool,
    /// The registers whose value is still wanted after it.
    live: u32,
}

/// An instruction whose operands and result are known. The others see all registers.
fn is_known(word: Word) -> bool {
    word.is_plain() || word.is_branch() || word.is_jump()
}

impl Step {
    #[inline]
    fn new(word: Word) -> Self {
        if !is_known(word) {
            return Self {
                word,
                written: None,
                keeps: 0,
                reads: ALL,
                operands: [None; 2],
                inputs: [None; 2],
                entry: false,
                live: 0,
            };
        }
        let writes = word.writes() & !Reg::ZERO.bit();
        Self {
            word,
            written: (writes != 0).then(|| word.rd()),
            keeps: !writes,
            reads: word.reads(),
            operands: [word.first_operand(), word.second_operand()],
            inputs: [None; 2],
            entry: false,
            live: 0,
        }
    }

    fn rewrite(&mut self, word: Word) {
        *self = Self {
            entry: self.entry,
            live: self.live,
            ..Self::new(word)
        };
    }

    fn ends_block(self) -> bool {
        !self.word.is_plain()
    }

    /// Where it goes, if it is not only to the next one. Not told of a call.
    fn target(self, at: usize) -> Option<usize> {
        if !is_known(self.word) {
            return None;
        }
        position(at, self.word.offset()?)
    }

    fn is_plain_jump(self) -> bool {
        self.word.is_jump()
    }

    /// The registers whose value is wanted before it.
    fn live_before(self) -> u32 {
        self.live & self.keeps | self.reads
    }

    /// Whether the value that `made` leaves in its register is for this instruction alone.
    fn is_last_user(self, made: Reg) -> bool {
        self.written == Some(made) || self.live & made.bit() == 0
    }
}

/// The constant that an instruction makes of operands of which some are known.
fn constant(inst: Inst, known: impl Fn(Reg) -> Option<u32>) -> Option<u32> {
    Some(match inst {
        Inst::Lui { value, .. } => value.value(),
        Inst::AluImm { op, rs1, value, .. } => {
            let a = known(rs1)?;
            let b = value.value();
            match op {
                AluImm::Addi => a.wrapping_add_signed(b),
                AluImm::Slti => u32::from(a.cast_signed() < b),
                AluImm::Sltiu => u32::from(a < b.cast_unsigned()),
                AluImm::Xori => a ^ b.cast_unsigned(),
                AluImm::Ori => a | b.cast_unsigned(),
                AluImm::Andi => a & b.cast_unsigned(),
            }
        }
        Inst::Shift {
            op, rs1, amount, ..
        } => {
            let a = known(rs1)?;
            match op {
                Shift::Slli => a << amount.value(),
                Shift::Srli => a >> amount.value(),
                Shift::Srai => (a.cast_signed() >> amount.value()).cast_unsigned(),
                _ => return None,
            }
        }
        Inst::Alu { op, rs1, rs2, .. } => {
            let (a, b) = (known(rs1)?, known(rs2)?);
            match op {
                Alu::Add => a.wrapping_add(b),
                Alu::Sub => a.wrapping_sub(b),
                Alu::Sll => a.wrapping_shl(b),
                Alu::Xor => a ^ b,
                Alu::Srl => a.wrapping_shr(b),
                Alu::Or => a | b,
                Alu::And => a & b,
                Alu::Sh1add => b.wrapping_add(a << 1),
                Alu::Sh2add => b.wrapping_add(a << 2),
                Alu::Sh3add => b.wrapping_add(a << 3),
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// Direct jumps and branches keep the guest's whole state, so that what is wanted is followed
/// through them, backwards ones too: the flags that only the code out of the way consumes are.
fn liveness(steps: &mut [Step]) {
    for step in steps.iter_mut() {
        step.live = 0;
    }
    for _ in 0..24 {
        let mut changed = false;
        let mut next = ALL;
        for at in (0..steps.len()).rev() {
            let step = steps[at];
            let taken = || {
                let to = step.target(at).and_then(|to| steps.get(to));
                to.map_or(ALL, |to| to.live_before())
            };
            let live = if !step.ends_block() {
                next
            } else if step.word.is_branch() {
                next | taken()
            } else if step.is_plain_jump() {
                taken()
            } else {
                ALL
            };
            changed |= live != step.live;
            steps[at].live = live;
            next = steps[at].live_before();
        }
        if !changed {
            return;
        }
    }
    // The strangest of graphs only means that less is done.
    for step in steps {
        step.live = ALL;
    }
}

fn number(steps: &mut [Step]) {
    // The registers' own values at the start, by their numbers.
    let mut holds: [Value; 32] = std::array::from_fn(|reg| reg.try_into().unwrap_or(0));
    for (at, step) in steps.iter_mut().enumerate() {
        step.inputs = step
            .operands
            .map(|reg| reg.map(|reg| holds[reg.number() as usize]));
        if let Some(written) = step.written {
            holds[written.number() as usize] = value_of(at);
        }
    }
}

/// The value that instruction `at` of a block makes. [`optimize`] refuses code with too many.
fn value_of(at: usize) -> Value {
    (FIRST + at).try_into().unwrap_or(Value::MAX)
}

fn fold(steps: &mut [Step], stats: &mut Stats) {
    let mut known = [None; 32];
    known[0] = Some(0);
    for step in steps {
        let Some(rd) = step.written else { continue };
        let holds = |reg: Option<Reg>| reg.and_then(|reg| known[reg.number() as usize]);
        // Most instructions work on what is not known.
        let value = if step.word.is_upper() || holds(step.operands[0]).is_some() {
            constant(step.word.inst(), |reg| known[reg.number() as usize])
        } else {
            None
        };
        let simpler = if let Some(value) = value {
            literal(rd, value)
        } else if let Some(value) = holds(step.operands[1])
            && let Ok(value) = Imm::new(value)
            && let Inst::Alu { op, rs1, .. } = step.word.inst()
            && let Some(op) = op.with_immediate()
        {
            Some(Inst::AluImm { op, rd, rs1, value })
        } else {
            None
        };
        if let Some(simpler) = simpler.map(Inst::encode)
            && simpler != step.word
        {
            step.rewrite(simpler);
            stats.constants += 1;
        }
        known[rd.number() as usize] = value;
    }
}

/// A constant that takes one instruction.
fn literal(rd: Reg, value: u32) -> Option<Inst> {
    if let Ok(value) = Imm::new(value) {
        return Some(Inst::AluImm {
            op: AluImm::Addi,
            rd,
            rs1: Reg::ZERO,
            value,
        });
    }
    let value = Upper::new(value).ok()?;
    Some(Inst::Lui { rd, value })
}

fn is_literal(word: Word) -> bool {
    match word.inst() {
        Inst::Lui { .. } => true,
        Inst::AluImm { rs1, .. } | Inst::Shift { rs1, .. } => rs1 == Reg::ZERO,
        Inst::Unary { op, rs1, .. } => rs1 == Reg::ZERO && op != Unary::ZextH,
        _ => false,
    }
}

/// Loops that start with a literal go back to what follows it, if every way round has kept it:
/// not if something else jumps into the loop.
fn loops(steps: &mut [Step], stats: &mut Stats) {
    for at in 1..steps.len() {
        let step = steps[at];
        let Some(to) = step.target(at).filter(|&to| to < at) else {
            continue;
        };
        let first = steps[to];
        if let Some(literal) = first.written
            && is_literal(first.word)
            && steps[to + 1..=at]
                .iter()
                .all(|step| !step.entry && step.written != Some(literal) && is_known(step.word))
            && let Ok(shorter) = step.word.with_offset(distance(at, to + 1))
        {
            steps[at].rewrite(shorter);
            steps[to + 1].entry = true;
            stats.loops += 1;
        }
        // A branch out of the loop over the jump back is one branch back.
        if step.is_plain_jump()
            && !steps[at].entry
            && steps[at - 1].word.is_branch()
            && steps[at - 1].target(at - 1) == Some(at + 1)
            && let Some(to) = steps[at].target(at)
            && let Ok(back) = steps[at - 1]
                .word
                .inverted()
                .with_offset(distance(at - 1, to))
        {
            steps[at - 1].rewrite(back);
            steps[at].rewrite(Word::NOP);
            stats.loops += 1;
        }
    }
}

/// Joins an instruction to the one before it, whose value it alone uses.
fn fuse(steps: &mut [Step], stats: &mut Stats) {
    number(steps);
    for at in 1..steps.len() {
        let (before, step) = (steps[at - 1], steps[at]);
        let Some(made) = before.written else { continue };
        let uses = step.inputs.map(|input| input == Some(value_of(at - 1)));
        if uses == [false, false] {
            continue;
        }
        let joined = match (uses, before.word.inst()) {
            (
                [true, false],
                Inst::AluImm {
                    op: AluImm::Addi,
                    rs1,
                    value,
                    ..
                },
            ) => with_sum(step.word, rs1, value),
            ([true, false] | [false, true], _) => scaled(before.word, step, uses),
            _ => None,
        };
        if let Some(joined) = joined.filter(|_| step.is_last_user(made)) {
            steps[at - 1].rewrite(Word::NOP);
            steps[at].rewrite(joined);
            stats.fused += 1;
        }
    }
}

/// An access, or an `addi`, from `base` and `more`.
fn with_sum(word: Word, base: Reg, more: Imm) -> Option<Word> {
    let sum = |own: Imm| Imm::new(own.value() + more.value()).ok();
    let mut inst = word.inst();
    match &mut inst {
        Inst::Load {
            base: from, offset, ..
        }
        | Inst::Store {
            base: from, offset, ..
        }
        | Inst::AluImm {
            op: AluImm::Addi,
            rs1: from,
            value: offset,
            ..
        } => (*from, *offset) = (base, sum(*offset)?),
        _ => return None,
    }
    Some(inst.encode())
}

/// An index scaled by a shift, and added to a base.
fn scaled(shift: Word, step: Step, uses: [bool; 2]) -> Option<Word> {
    let (
        Inst::Shift {
            op: Shift::Slli,
            rs1: index,
            amount,
            ..
        },
        Inst::Alu {
            op: Alu::Add,
            rd,
            rs1,
            rs2,
        },
    ) = (shift.inst(), step.word.inst())
    else {
        return None;
    };
    let op = match amount.value() {
        1 => Alu::Sh1add,
        2 => Alu::Sh2add,
        3 => Alu::Sh3add,
        _ => return None,
    };
    let base = if uses[0] { rs2 } else { rs1 };
    Some(
        Inst::Alu {
            op,
            rd,
            rs1: index,
            rs2: base,
        }
        .encode(),
    )
}

/// Gives the values that live for a few instructions one of the registers that compressed
/// instructions can name, if one is free all that time. A value that others want stays where it
/// is. Nothing is ever saved in memory.
fn allocate(steps: &mut [Step], stats: &mut Stats) {
    number(steps);
    for at in 0..steps.len() {
        let Some(from) = steps[at]
            .written
            .filter(|reg| reg.number() >= 5 && !reg.is_compact())
        else {
            continue;
        };
        let value = Some(value_of(at));
        let users = &steps[at + 1..];
        let Some(last) = users.iter().rposition(|step| step.inputs.contains(&value)) else {
            continue;
        };
        let last = at + 1 + last;
        if !steps[last].is_last_user(from) {
            continue;
        }
        let used = steps[at + 1..=last]
            .iter()
            .fold(steps[at].live, |used, step| {
                used | step.word.reads() | step.written.map_or(0, Reg::bit)
            });
        let Some(to) = (8..16).map(Reg::new).find(|reg| used & reg.bit() == 0) else {
            continue;
        };
        let renamed = |step: Step, place: usize| {
            let input = |index: usize| {
                move |reg| {
                    if step.inputs[index] == value { to } else { reg }
                }
            };
            let written = |reg| if place == at { to } else { reg };
            step.word.with_registers(written, input(0), input(1))
        };
        let short = |word| i32::from(is_short(word));
        let gain: i32 = (at..=last)
            .map(|place| {
                let step = steps[place];
                short(renamed(step, place)) - short(step.word)
            })
            .sum();
        if gain <= 0 {
            continue;
        }
        for (place, step) in steps.iter_mut().enumerate().take(last + 1).skip(at) {
            let inputs = step.inputs;
            step.rewrite(renamed(*step, place));
            step.inputs = inputs;
            if place < last {
                step.live |= to.bit();
            }
        }
        stats.allocated += 1;
    }
}

/// Runs `pass` on each straight line of instructions.
fn blocks(steps: &mut [Step], mut pass: impl FnMut(&mut [Step])) {
    let mut start = 0;
    for at in 1..steps.len() {
        if steps[at].entry || steps[at - 1].ends_block() {
            pass(&mut steps[start..at]);
            start = at;
        }
    }
    pass(&mut steps[start..]);
}

/// Works on `code`, which is entered at `entries` and wherever one of its jumps goes.
pub(crate) fn optimize(
    code: &mut [Word],
    entries: impl Iterator<Item = usize>,
) -> Result<Stats, Error> {
    if code.len() >= usize::from(Value::MAX) - FIRST {
        return Err(Error::TooLong(code.len()));
    }
    let mut stats = Stats::default();
    let mut steps = Vec::new();
    steps.try_reserve_exact(code.len())?;
    stats.fused += crate::optimize::thread_edges(code);
    steps.extend(code.iter().copied().map(Step::new));
    let mut enter = |at: usize| match steps.get_mut(at) {
        Some(step) => {
            step.entry = true;
            Ok(())
        }
        None => Err(Error::Destination(at)),
    };
    for at in entries {
        enter(at)?;
    }
    for (at, word) in code.iter().enumerate() {
        if let Some(bytes) = word.offset() {
            enter(position(at, bytes).ok_or(Error::Destination(at))?)?;
        }
    }
    loops(&mut steps, &mut stats);
    blocks(&mut steps, |block| fold(block, &mut stats));
    liveness(&mut steps);
    blocks(&mut steps, |block| fuse(block, &mut stats));
    liveness(&mut steps);
    for step in &mut steps {
        if step.word.is_pure()
            && let Some(written) = step.written
            && step.live & written.bit() == 0
        {
            step.rewrite(Word::NOP);
            stats.dead += 1;
        }
    }
    blocks(&mut steps, |block| allocate(block, &mut stats));
    for (word, step) in code.iter_mut().zip(steps) {
        *word = step.word;
    }
    Ok(stats)
}

#[cfg(test)]
mod tests;
