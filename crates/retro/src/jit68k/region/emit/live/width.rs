//! Forward equal values within one single-entry run. Each new definition
//! gets a fresh number. Low bytes and words can agree even when a 68k
//! partial write leaves the two registers' high bits different.
use super::{Guard, Inst, Recovery, Reg, TraceMode, Word};
use femtochess_rv32::{Alu, AluImm, Imm, Load, Shift, Unary};

const S8: u8 = 1;
const S16: u8 = 2;
const U8: u8 = 4;
const U16: u8 = 8;
const CLEAR8: u8 = 16;
const CLEAR16: u8 = 32;

#[derive(Clone, Copy)]
struct Value {
    full: u16,
    byte: u16,
    word: u16,
    properties: u8,
    // Source of a copy. A write to the source invalidates the hint.
    source: Reg,
}

impl Value {
    fn new(id: u16) -> Self {
        Self {
            full: id,
            byte: id,
            word: id,
            properties: if id == 0 { u8::MAX } else { 0 },
            source: Reg::ZERO,
        }
    }
    fn has(self, bits: u8) -> bool {
        self.properties & bits != 0
    }
    fn field(self, kind: u8) -> u16 {
        if kind & (S8 | U8) != 0 {
            self.byte
        } else {
            self.word
        }
    }
}

/// What each register holds.
struct Held([Value; 32]);

impl Held {
    /// The registers as an unknown past left them: all different.
    fn unknown() -> Self {
        Self(std::array::from_fn(|reg| Value::new(number(reg))))
    }

    fn of(&self, reg: Reg) -> Value {
        self.0[place(reg)]
    }

    fn set(&mut self, reg: Reg, value: Value) {
        self.0[place(reg)] = value;
    }

    /// The first register for which `test` is so.
    fn find(&self, test: impl Fn(&Value) -> bool) -> Option<Reg> {
        let registers = (0..32).map(Reg::new);
        let mut held = registers.zip(&self.0);
        held.find(|(_, value)| test(value)).map(|(reg, _)| reg)
    }

    /// The register to read in the place of `reg`: the source of its copy, as long as it has the
    /// same value.
    fn original(&self, reg: Reg) -> Reg {
        let value = self.of(reg);
        if self.of(value.source).full == value.full {
            value.source
        } else {
            reg
        }
    }
}

fn place(reg: Reg) -> usize {
    reg.bit().trailing_zeros() as usize
}

/// The number of a definition. A run is shorter than the numbers there are.
fn number(definition: usize) -> u16 {
    definition.try_into().unwrap_or(u16::MAX)
}

/// The register that an instruction of the run writes.
fn written(word: Word) -> Option<Reg> {
    match word.inst() {
        Inst::Alu { rd, .. }
        | Inst::AluImm { rd, .. }
        | Inst::Shift { rd, .. }
        | Inst::Unary { rd, .. }
        | Inst::Lui { rd, .. }
        | Inst::Load { rd, .. } => Some(rd).filter(|&rd| rd != Reg::ZERO),
        _ => None,
    }
}

// XOR t,d,s / ZEXT.H t,t / XOR d,d,t copies exactly the low word
// from s. The temporary cannot alias either input.
fn word_merge(code: &[Word]) -> Option<(Reg, Reg, Reg)> {
    let xor = |word: Word| match word.inst() {
        Inst::Alu {
            op: Alu::Xor,
            rd,
            rs1,
            rs2,
        } => Some((rd, rs1, rs2)),
        _ => None,
    };
    let &[first, low, last, ..] = code else {
        return None;
    };
    let (t, d, s) = xor(first)?;
    let keeps_low = low.inst()
        == Inst::Unary {
            op: Unary::ZextH,
            rd: t,
            rs1: t,
        };
    (t != Reg::ZERO && t != d && t != s && keeps_low && xor(last)? == (d, d, t))
        .then_some((t, d, s))
}

/// What an instruction that only keeps a field of its operand does.
fn extension(inst: Inst) -> Option<(u8, Reg)> {
    Some(match inst {
        Inst::Unary { op, rs1, .. } => {
            let kind = match op {
                Unary::SextB => S8,
                Unary::SextH => S16,
                Unary::ZextH => U16,
                _ => return None,
            };
            (kind, rs1)
        }
        Inst::AluImm {
            op: AluImm::Andi,
            rs1,
            value,
            ..
        } if value.value() == 255 => (U8, rs1),
        _ => return None,
    })
}

/// What the form of an instruction tells of its result.
fn properties(inst: Inst) -> u8 {
    match inst {
        Inst::Load { op, .. } => match op {
            Load::Lb => S8 | S16,
            Load::Lh => S16,
            Load::Lbu => U8 | U16 | S16,
            Load::Lhu => U16,
            Load::Lw => 0,
        },
        Inst::AluImm { op, rs1, value, .. } => match (op, value.value()) {
            (AluImm::Andi, -256) => CLEAR8,
            (AluImm::Addi, _) if rs1 == Reg::ZERO => S16,
            _ => 0,
        },
        Inst::Shift { op, amount, .. } if amount.value() == 16 => match op {
            Shift::Slli => CLEAR8 | CLEAR16,
            Shift::Srli => U16,
            Shift::Srai => S16,
            _ => 0,
        },
        _ => 0,
    }
}

pub(super) fn forward(code: &mut [Word], guards: &[Guard<Recovery>], mode: TraceMode) {
    // Limit tag arithmetic even if the prepaid run length changes.
    if code.len() > usize::from(u16::MAX) - 32 {
        return;
    }
    let extend = mode != TraceMode::Copies;
    let copies = mode != TraceMode::Extend;
    let mut held = Held::unknown();
    let mut exits = guards.iter();
    let mut i = 0;
    while i < code.len() {
        let word = code[i];
        let new = Value::new(number(i + 32));
        if matches!(word.inst(), Inst::Branch { .. })
            && exits
                .next()
                .is_some_and(|guard| guard.recovery.rom_probe.is_some())
        {
            // ROM retry jumps over the pointer addition and clobbers
            // temporaries. Begin again at the actual join.
            held = Held::unknown();
            i += 2;
            continue;
        }
        if extend && let Some((t, d, s)) = word_merge(&code[i..]) {
            if d != Reg::ZERO {
                let from = held.of(s);
                held.set(
                    d,
                    Value {
                        byte: from.byte,
                        word: from.word,
                        ..new
                    },
                );
            }
            held.set(t, Value::new(number(i + 33)));
            i += 3;
            continue;
        }
        // Keep definitions available to side exits. The existing backwards
        // pass removes a copy only when neither successor needs it.
        let original = |reg| held.original(reg);
        let rewritten = word.with_registers(|rd| rd, original, original);
        code[i] = rewritten;
        i += 1;
        let Some(d) = written(word) else { continue };
        let mut value = new;
        let mut copy = None;
        let inst = word.inst();
        if extend && let Some((kind, from)) = extension(inst) {
            let from = held.of(from);
            let key = from.field(kind);
            copy = held.find(|v| v.has(kind) && v.field(kind) == key);
            value.byte = from.byte;
            if matches!(kind, S16 | U16) {
                value.word = from.word;
            }
            value.properties = match kind {
                S8 => S8 | S16,
                U8 => U8 | U16 | S16,
                _ => kind,
            };
        } else if copies
            && let Inst::AluImm {
                op: AluImm::Addi,
                rs1,
                value: Imm::ZERO,
                ..
            } = rewritten.inst()
        {
            copy = Some(rs1);
        } else {
            value.properties = properties(inst);
            if let Inst::Alu {
                op: Alu::Or,
                rs1,
                rs2,
                ..
            } = inst
            {
                let (a, b) = (held.of(rs1), held.of(rs2));
                if a.has(CLEAR8) {
                    value.byte = b.byte;
                }
                if a.has(CLEAR16) {
                    value.word = b.word;
                }
            }
        }
        if let Some(s) = copy {
            value = held.of(s);
            if s == d || value.full == held.of(d).full {
                code[i - 1] = Word::NOP;
            } else {
                code[i - 1] = Inst::copy(d, s).encode();
                value.source = s;
            }
        }
        held.set(d, value);
    }
}
