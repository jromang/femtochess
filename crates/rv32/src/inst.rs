//! The instructions that the JITs use, and their encoding: RV32I and M, some of Zba, Zbb and Zbs,
//! and two transfers of the ESP32-P4's vector unit (RISC-V Unprivileged ISA, 20240411; ESP32-P4
//! Technical Reference Manual).

use crate::Error;
use crate::imm::{Amount, BranchOffset, Constant, Imm, JumpOffset, Upper};
use crate::reg::Reg;

/// Declares operations with the bits that tell them apart: the one place that knows each opcode.
macro_rules! operations {
    ($(#[$doc:meta])* $name:ident { $($(#[$variant:meta])* $operation:ident = $bits:literal,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u32)]
        pub enum $name {
            $($(#[$variant])* $operation = $bits,)*
        }

        impl $name {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$operation,)*];

            /// Its bits are its number: nothing is looked up.
            #[inline]
            pub(crate) const fn encode(self) -> u32 {
                self as u32
            }

            const fn decode(bits: u32) -> Option<Self> {
                match bits {
                    $($bits => Some(Self::$operation),)*
                    _ => None,
                }
            }
        }
    };
}

operations! {
    /// On two registers.
    Alu {
        Add = 0x0000_0033,
        Sub = 0x4000_0033,
        Sll = 0x0000_1033,
        Slt = 0x0000_2033,
        Sltu = 0x0000_3033,
        Xor = 0x0000_4033,
        Srl = 0x0000_5033,
        Sra = 0x4000_5033,
        Or = 0x0000_6033,
        And = 0x0000_7033,
        Xnor = 0x4000_4033,
        Orn = 0x4000_6033,
        Andn = 0x4000_7033,
        Mul = 0x0200_0033,
        Mulh = 0x0200_1033,
        Mulhu = 0x0200_3033,
        Div = 0x0200_4033,
        Divu = 0x0200_5033,
        Remu = 0x0200_7033,
        Minu = 0x0a00_5033,
        Ror = 0x6000_5033,
        Sh1add = 0x2000_2033,
        Sh2add = 0x2000_4033,
        Sh3add = 0x2000_6033,
        Bclr = 0x4800_1033,
        Bext = 0x4800_5033,
        Binv = 0x6800_1033,
        Bset = 0x2800_1033,
    }
}

operations! {
    /// On a register and an [`Imm`].
    AluImm {
        Addi = 0x0013,
        Slti = 0x2013,
        Sltiu = 0x3013,
        Xori = 0x4013,
        Ori = 0x6013,
        Andi = 0x7013,
    }
}

operations! {
    /// On a register and an [`Amount`].
    Shift {
        Slli = 0x0000_1013,
        Srli = 0x0000_5013,
        Srai = 0x4000_5013,
        Rori = 0x6000_5013,
        Bclri = 0x4800_1013,
        Bexti = 0x4800_5013,
        Binvi = 0x6800_1013,
        Bseti = 0x2800_1013,
    }
}

operations! {
    /// On one register.
    Unary {
        Clz = 0x6000_1013,
        SextB = 0x6040_1013,
        SextH = 0x6050_1013,
        /// The only one that is encoded as an [`Alu`] operation, with x0.
        ZextH = 0x0800_4033,
        Rev8 = 0x6980_5013,
    }
}

operations! {
    /// How a load fills its register.
    Load {
        Lb = 0x0003,
        Lh = 0x1003,
        Lw = 0x2003,
        Lbu = 0x4003,
        Lhu = 0x5003,
    }
}

operations! {
    /// How much a store writes.
    Store {
        Sb = 0x0023,
        Sh = 0x1023,
        Sw = 0x2023,
    }
}

operations! {
    /// What a branch asks of two registers.
    Test {
        Eq = 0x0063,
        Ne = 0x1063,
        /// Signed, as [`Test::Ge`].
        Lt = 0x4063,
        Ge = 0x5063,
        /// Unsigned, as [`Test::Geu`].
        Ltu = 0x6063,
        Geu = 0x7063,
    }
}

operations! {
    /// What a processor makes the other one see in order.
    Fence {
        /// `fence r,rw`: what follows is done after the reads before it.
        Acquire = 0x0230_000f,
        /// `fence rw,w`: what comes before is seen before the writes that follow it.
        Release = 0x0310_000f,
    }
}

/// The forms of the instructions, by their lowest seven bits.
mod form {
    pub(super) const LOAD: u32 = 0x03;
    pub(super) const FENCE: u32 = 0x0f;
    pub(super) const IMMEDIATE: u32 = 0x13;
    pub(super) const AUIPC: u32 = 0x17;
    pub(super) const VECTOR: u32 = 0x1f;
    pub(super) const STORE: u32 = 0x23;
    pub(super) const ALU: u32 = 0x33;
    pub(super) const LUI: u32 = 0x37;
    pub(super) const BRANCH: u32 = 0x63;
    pub(super) const JALR: u32 = 0x67;
    pub(super) const JAL: u32 = 0x6f;
    pub(super) const SYSTEM: u32 = 0x73;
}

/// What the passes over finished code ask of each instruction, several times of some: a byte for each
/// form, a bit for each question.
mod shape {
    use super::form;

    pub(super) const WRITES: u8 = 1;
    pub(super) const FIRST: u8 = 2;
    pub(super) const SECOND: u8 = 4;
    /// Gives a register a value made of others.
    pub(super) const PURE: u8 = 8;
    /// Reads or writes memory.
    pub(super) const ACCESS: u8 = 16;
    /// Goes to a place that is known.
    pub(super) const GOES: u8 = 32;
    /// The first register that it reads is an address.
    pub(super) const BASE: u8 = 64;

    pub(super) const OF: [u8; 128] = {
        let mut shapes = [0; 128];
        shapes[form::ALU as usize] = PURE | WRITES | FIRST | SECOND;
        shapes[form::IMMEDIATE as usize] = PURE | WRITES | FIRST;
        shapes[form::LUI as usize] = PURE | WRITES;
        shapes[form::LOAD as usize] = ACCESS | BASE | WRITES | FIRST;
        shapes[form::STORE as usize] = ACCESS | BASE | FIRST | SECOND;
        shapes[form::BRANCH as usize] = GOES | FIRST | SECOND;
        shapes[form::JALR as usize] = BASE | WRITES | FIRST;
        shapes[form::JAL as usize] = GOES | WRITES;
        shapes[form::AUIPC as usize] = WRITES;
        shapes[form::SYSTEM as usize] = WRITES;
        shapes
    };
}

/// `esp.vld.128.ip q, a5, 16`: 16 bytes into q0 to q3, and a5 moves past them.
const VECTOR_LOAD: u32 = 0x0313_809f;
/// `esp.vst.128.ip q, a3, 16`.
const VECTOR_STORE: u32 = 0x8312_809f;
const READ_CYCLES: u32 = 0xc000_2073;

impl Test {
    /// The test that passes where this one fails.
    #[must_use]
    pub const fn inverse(self) -> Self {
        match self {
            Self::Eq => Self::Ne,
            Self::Ne => Self::Eq,
            Self::Lt => Self::Ge,
            Self::Ge => Self::Lt,
            Self::Ltu => Self::Geu,
            Self::Geu => Self::Ltu,
        }
    }

    /// This test, or its [inverse](Self::inverse) if `yes` is not so.
    #[must_use]
    pub const fn when(self, yes: bool) -> Self {
        if yes { self } else { self.inverse() }
    }
}

impl Alu {
    /// The same operation on an [`Imm`] in place of the second register.
    pub(crate) const fn with_immediate(self) -> Option<AluImm> {
        Some(match self {
            Self::Add => AluImm::Addi,
            Self::Slt => AluImm::Slti,
            Self::Sltu => AluImm::Sltiu,
            Self::Xor => AluImm::Xori,
            Self::Or => AluImm::Ori,
            Self::And => AluImm::Andi,
            _ => return None,
        })
    }
}

/// One of the four vector registers that the transfers can name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vector {
    Q0,
    Q1,
    Q2,
    Q3,
}

impl Vector {
    pub const ALL: [Self; 4] = [Self::Q0, Self::Q1, Self::Q2, Self::Q3];

    const fn encode(self) -> u32 {
        match self {
            Self::Q0 => 0,
            Self::Q1 => 1 << 10,
            Self::Q2 => 2 << 10,
            Self::Q3 => 3 << 10,
        }
    }

    const fn decode(word: u32) -> Self {
        match word >> 10 & 3 {
            0 => Self::Q0,
            1 => Self::Q1,
            2 => Self::Q2,
            _ => Self::Q3,
        }
    }
}

/// An instruction. Its fields hold only what can be encoded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Inst {
    Alu {
        op: Alu,
        rd: Reg,
        rs1: Reg,
        rs2: Reg,
    },
    AluImm {
        op: AluImm,
        rd: Reg,
        rs1: Reg,
        value: Imm,
    },
    Shift {
        op: Shift,
        rd: Reg,
        rs1: Reg,
        amount: Amount,
    },
    Unary {
        op: Unary,
        rd: Reg,
        rs1: Reg,
    },
    Lui {
        rd: Reg,
        value: Upper,
    },
    Auipc {
        rd: Reg,
        value: Upper,
    },
    Load {
        op: Load,
        rd: Reg,
        base: Reg,
        offset: Imm,
    },
    Store {
        op: Store,
        value: Reg,
        base: Reg,
        offset: Imm,
    },
    Branch {
        test: Test,
        rs1: Reg,
        rs2: Reg,
        offset: BranchOffset,
    },
    Jal {
        rd: Reg,
        offset: JumpOffset,
    },
    Jalr {
        rd: Reg,
        base: Reg,
        offset: Imm,
    },
    Fence(Fence),
    /// `rdcycle`.
    ReadCycles {
        rd: Reg,
    },
    /// 16 bytes from where a5 points into a vector register; then a5 moves past them.
    VectorLoad(Vector),
    /// 16 bytes to where a3 points; then a3 moves past them.
    VectorStore(Vector),
    /// Room for an instruction that is not known yet. Code that still has one is not finished.
    Unresolved,
}

/// An [`Inst`] in the four bytes that the processor reads. There is no other way to make one, so
/// that a sequence of them is always a sequence of instructions.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct Word(u32);

impl Inst {
    #[inline]
    pub const fn encode(self) -> Word {
        match self {
            Self::Alu { op, rd, rs1, rs2 } => Word::alu(op, rd, rs1, rs2),
            Self::AluImm { op, rd, rs1, value } => Word::alu_imm(op, rd, rs1, value),
            Self::Shift {
                op,
                rd,
                rs1,
                amount,
            } => Word::shift(op, rd, rs1, amount),
            Self::Unary { op, rd, rs1 } => Word::unary(op, rd, rs1),
            Self::Lui { rd, value } => Word::lui(rd, value),
            Self::Auipc { rd, value } => Word(form::AUIPC | d(rd) | value.value()),
            Self::Load {
                op,
                rd,
                base,
                offset,
            } => Word::load(op, rd, base, offset),
            Self::Store {
                op,
                value,
                base,
                offset,
            } => Word::store(op, value, base, offset),
            Self::Branch {
                test,
                rs1,
                rs2,
                offset,
            } => Word::branch(test, rs1, rs2, offset),
            Self::Jal { rd, offset } => Word::jal(rd, offset),
            Self::Jalr { rd, base, offset } => Word(form::JALR | d(rd) | a(base) | offset.encode()),
            Self::Fence(fence) => Word(fence.encode()),
            Self::ReadCycles { rd } => Word(READ_CYCLES | d(rd)),
            Self::VectorLoad(q) => Word(VECTOR_LOAD | q.encode()),
            Self::VectorStore(q) => Word(VECTOR_STORE | q.encode()),
            Self::Unresolved => Word(0),
        }
    }

    /// The sum of a register and a constant.
    pub fn addi(rd: Reg, rs1: Reg, value: impl Constant) -> Result<Self, Error> {
        let op = AluImm::Addi;
        Imm::new(value).map(|value| Self::AluImm { op, rd, rs1, value })
    }

    /// The `addi` that copies `rs1`.
    pub const fn copy(rd: Reg, rs1: Reg) -> Self {
        Self::AluImm {
            op: AluImm::Addi,
            rd,
            rs1,
            value: Imm::ZERO,
        }
    }
}

/// An instruction of finished code, in the four bytes that it had: as it was, or already as its
/// compressed half. The two lowest bits tell them apart, as they do for the processor.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Part(u32);

pub(crate) enum Size {
    Half(u32),
    Whole(Word),
}

impl Part {
    #[inline]
    pub(crate) const fn half(bits: u32) -> Self {
        debug_assert!(bits & 3 != 3);
        Self(bits)
    }

    #[inline]
    pub(crate) const fn whole(Word(bits): Word) -> Self {
        Self(bits)
    }

    #[inline]
    pub(crate) const fn size(self) -> Size {
        if self.0 & 3 == 3 {
            Size::Whole(Word(self.0))
        } else {
            Size::Half(self.0)
        }
    }
}

/// A register's number where a result, a first and a second operand have it.
const fn d(reg: Reg) -> u32 {
    reg.number() << 7
}
const fn a(reg: Reg) -> u32 {
    reg.number() << 15
}
const fn b(reg: Reg) -> u32 {
    reg.number() << 20
}

/// The encoder, form by form: what the emitters call with an operation that they know, and
/// [`Inst::encode`] with any.
impl Word {
    #[inline]
    pub(crate) const fn alu(op: Alu, rd: Reg, rs1: Reg, rs2: Reg) -> Self {
        Self(op.encode() | d(rd) | a(rs1) | b(rs2))
    }

    #[inline]
    pub(crate) const fn alu_imm(op: AluImm, rd: Reg, rs1: Reg, value: Imm) -> Self {
        Self(op.encode() | d(rd) | a(rs1) | value.encode())
    }

    #[inline]
    pub(crate) const fn shift(op: Shift, rd: Reg, rs1: Reg, amount: Amount) -> Self {
        Self(op.encode() | d(rd) | a(rs1) | amount.value() << 20)
    }

    #[inline]
    pub(crate) const fn unary(op: Unary, rd: Reg, rs1: Reg) -> Self {
        Self(op.encode() | d(rd) | a(rs1))
    }

    #[inline]
    pub(crate) const fn lui(rd: Reg, value: Upper) -> Self {
        Self(form::LUI | d(rd) | value.value())
    }

    #[inline]
    pub(crate) const fn load(op: Load, rd: Reg, base: Reg, offset: Imm) -> Self {
        Self(op.encode() | d(rd) | a(base) | offset.encode())
    }

    #[inline]
    pub(crate) const fn store(op: Store, value: Reg, base: Reg, offset: Imm) -> Self {
        Self(op.encode() | b(value) | a(base) | offset.encode_store())
    }

    #[inline]
    pub(crate) const fn branch(test: Test, rs1: Reg, rs2: Reg, offset: BranchOffset) -> Self {
        Self(test.encode() | a(rs1) | b(rs2) | offset.encode())
    }

    #[inline]
    pub(crate) const fn jal(rd: Reg, offset: JumpOffset) -> Self {
        Self(form::JAL | d(rd) | offset.encode())
    }
}

impl From<Inst> for Word {
    #[inline]
    fn from(inst: Inst) -> Self {
        inst.encode()
    }
}

impl Word {
    /// Does nothing; the end of the work on some code takes it out.
    pub const NOP: Self = Inst::copy(Reg::ZERO, Reg::ZERO).encode();
    pub const UNRESOLVED: Self = Inst::Unresolved.encode();
    /// `ret`.
    pub(crate) const RETURN: Self = Inst::Jalr {
        rd: Reg::ZERO,
        base: Reg::RA,
        offset: Imm::ZERO,
    }
    .encode();

    /// What the processor reads.
    pub const fn bits(self) -> u32 {
        self.0
    }

    #[inline]
    pub const fn inst(self) -> Inst {
        let Self(w) = self;
        let (rd, rs1, rs2) = (Reg::field(w, 7), Reg::field(w, 15), Reg::field(w, 20));
        let funct3 = w & 0x707f;
        let funct10 = w & 0xfe00_707f;
        // Every word was encoded above: what is of none of these forms cannot be.
        match self.form() {
            form::IMMEDIATE => {
                if let Some(op) = AluImm::decode(funct3) {
                    let value = Imm::decode(w);
                    return Inst::AluImm { op, rd, rs1, value };
                }
                if let Some(op) = Shift::decode(funct10) {
                    return Inst::Shift {
                        op,
                        rd,
                        rs1,
                        amount: Amount::decode(w),
                    };
                }
                if let Some(op) = Unary::decode(w & 0xfff0_707f) {
                    return Inst::Unary { op, rd, rs1 };
                }
            }
            form::ALU => {
                if let Some(op) = Alu::decode(funct10) {
                    return Inst::Alu { op, rd, rs1, rs2 };
                }
                if let Some(op) = Unary::decode(w & 0xfff0_707f) {
                    return Inst::Unary { op, rd, rs1 };
                }
            }
            form::LUI => {
                let value = Upper::decode(w);
                return Inst::Lui { rd, value };
            }
            form::AUIPC => {
                let value = Upper::decode(w);
                return Inst::Auipc { rd, value };
            }
            form::LOAD => {
                if let Some(op) = Load::decode(funct3) {
                    return Inst::Load {
                        op,
                        rd,
                        base: rs1,
                        offset: Imm::decode(w),
                    };
                }
            }
            form::STORE => {
                if let Some(op) = Store::decode(funct3) {
                    return Inst::Store {
                        op,
                        value: rs2,
                        base: rs1,
                        offset: Imm::decode_store(w),
                    };
                }
            }
            form::BRANCH => {
                if let Some(test) = Test::decode(funct3) {
                    return Inst::Branch {
                        test,
                        rs1,
                        rs2,
                        offset: BranchOffset::decode(w),
                    };
                }
            }
            form::JAL => {
                let offset = JumpOffset::decode(w);
                return Inst::Jal { rd, offset };
            }
            form::JALR => {
                return Inst::Jalr {
                    rd,
                    base: rs1,
                    offset: Imm::decode(w),
                };
            }
            form::FENCE => {
                if let Some(fence) = Fence::decode(w) {
                    return Inst::Fence(fence);
                }
            }
            form::SYSTEM => return Inst::ReadCycles { rd },
            form::VECTOR => {
                let q = Vector::decode(w);
                return if w >> 31 == 0 {
                    Inst::VectorLoad(q)
                } else {
                    Inst::VectorStore(q)
                };
            }
            _ => {}
        }
        Inst::Unresolved
    }

    /// The bits that tell the forms of the instructions apart. The questions below are asked of every
    /// instruction of a translation, some of them several times: they are answered without decoding
    /// it all.
    #[inline]
    const fn form(self) -> u32 {
        self.0 & 0x7f
    }

    #[inline]
    const fn is(self, any: u8) -> bool {
        shape::OF[(self.0 & 0x7f) as usize] & any != 0
    }

    /// The register that it writes, as a set: `x0` for one that forgets its result. Empty for the
    /// instructions that write none.
    #[inline]
    pub const fn writes(self) -> u32 {
        (self.is(shape::WRITES) as u32) << self.rd().number()
    }

    /// The registers that it names as its operands, as a set, `x0` among them. The vector
    /// transfers' own pointers are not in it.
    #[inline]
    pub const fn reads(self) -> u32 {
        (self.is(shape::FIRST) as u32) << self.rs1().number()
            | (self.is(shape::SECOND) as u32) << self.rs2().number()
    }

    /// The field of the first register that it reads, whether it has one or not.
    #[inline]
    pub(crate) const fn rs1(self) -> Reg {
        Reg::field(self.0, 15)
    }

    /// The field of the second register that it reads, whether it has one or not.
    #[inline]
    pub(crate) const fn rs2(self) -> Reg {
        Reg::field(self.0, 20)
    }

    /// The field of the register that it writes, whether it has one or not.
    #[inline]
    pub(crate) const fn rd(self) -> Reg {
        Reg::field(self.0, 7)
    }

    /// Those of the registers that it reads whose value it works on, or stores, as a set: not the
    /// base of an address.
    #[inline]
    pub const fn reads_values(self) -> u32 {
        let first = self.is(shape::FIRST) && !self.is(shape::BASE);
        (first as u32) << self.rs1().number()
            | (self.is(shape::SECOND) as u32) << self.rs2().number()
    }

    /// The register that a plain instruction gives a value.
    #[inline]
    pub const fn result(self) -> Option<Reg> {
        if self.is_plain() && self.is(shape::WRITES) && self.0 & 0xf80 != 0 {
            Some(self.rd())
        } else {
            None
        }
    }

    /// The first register that it reads.
    #[inline]
    pub const fn first_operand(self) -> Option<Reg> {
        if self.is(shape::FIRST) {
            Some(self.rs1())
        } else {
            None
        }
    }

    /// The second register that it reads.
    #[inline]
    pub(crate) const fn second_operand(self) -> Option<Reg> {
        if self.is(shape::SECOND) {
            Some(self.rs2())
        } else {
            None
        }
    }

    /// Whether it makes a constant of its own, or an address of its own place.
    #[inline]
    pub(crate) const fn is_upper(self) -> bool {
        self.form() == form::LUI
    }

    #[inline]
    pub const fn is_address(self) -> bool {
        self.form() == form::AUIPC
    }

    /// Whether it never goes on to the next one: a jump, or a return.
    #[inline]
    pub(crate) const fn is_final(self) -> bool {
        matches!(self.0 & 0xfff, form::JAL | form::JALR)
    }

    /// Whether it does nothing but give a register a value made of others: no memory, no jump.
    #[inline]
    pub const fn is_pure(self) -> bool {
        self.is(shape::PURE)
    }

    /// Whether what follows it in memory always follows it in time, and it is known in full:
    /// neither a transfer nor one of the instructions that order others.
    #[inline]
    pub const fn is_plain(self) -> bool {
        self.is(shape::PURE | shape::ACCESS)
    }

    #[inline]
    pub const fn is_load(self) -> bool {
        self.form() == form::LOAD
    }

    /// Whether it reads or writes memory.
    #[inline]
    pub const fn is_access(self) -> bool {
        self.is(shape::ACCESS)
    }

    #[inline]
    pub const fn is_branch(self) -> bool {
        self.form() == form::BRANCH
    }

    /// Whether it goes to a place that is known, and leaves no return address.
    #[inline]
    pub const fn is_jump(self) -> bool {
        self.0 & 0xfff == form::JAL
    }

    /// Whether it goes to a place that is known, and leaves the address of what follows it.
    #[inline]
    pub(crate) const fn is_call(self) -> bool {
        self.form() == form::JAL && self.0 & 0xf80 != 0
    }

    /// Whether it is a branch whose destination is still to come.
    #[inline]
    pub const fn is_open_branch(self) -> bool {
        self.is_branch() && BranchOffset::decode(self.0).bytes() == 0
    }

    /// The distance to where a branch or a direct jump goes, in bytes.
    #[inline]
    pub const fn offset(self) -> Option<i32> {
        if !self.is(shape::GOES) {
            None
        } else if self.is_branch() {
            Some(BranchOffset::decode(self.0).bytes())
        } else {
            Some(JumpOffset::decode(self.0).bytes())
        }
    }

    /// The same branch or jump over another distance. Any other instruction as it is.
    #[inline]
    pub fn with_offset(self, bytes: i32) -> Result<Self, Error> {
        Ok(match self.form() {
            form::BRANCH => Self(self.0 & 0x01ff_f07f | BranchOffset::new(bytes)?.encode()),
            form::JAL => Self(self.0 & 0xfff | JumpOffset::new(bytes)?.encode()),
            _ => self,
        })
    }

    /// The same branch, taken when this one is not. Any other instruction as it is.
    #[must_use]
    #[inline]
    pub const fn inverted(self) -> Self {
        // The tests and their opposites are pairs, told apart by one bit.
        if self.is_branch() {
            Self(self.0 ^ Test::Eq.encode() ^ Test::Ne.encode())
        } else {
            self
        }
    }

    /// A plain instruction with another register as its first operand.
    #[must_use]
    #[inline]
    pub(crate) const fn with_first_operand(self, rs1: Reg) -> Self {
        Self(self.0 & !(31 << 15) | a(rs1))
    }

    /// What `addi` adds, to what, and where to, if it is one.
    #[inline]
    pub(crate) const fn sum(self) -> Option<(Reg, Reg, Imm)> {
        if self.0 & 0x707f != AluImm::Addi.encode() {
            return None;
        }
        let (rd, rs1) = (Reg::field(self.0, 7), Reg::field(self.0, 15));
        Some((rd, rs1, Imm::decode(self.0)))
    }

    /// The constant that a load or an `addi` adds to its first operand.
    #[inline]
    pub(crate) const fn addend(self) -> Option<Imm> {
        if self.form() == form::LOAD || self.0 & 0x707f == AluImm::Addi.encode() {
            Some(Imm::decode(self.0))
        } else {
            None
        }
    }

    /// The same load or `addi` with another constant.
    #[must_use]
    #[inline]
    pub(crate) const fn with_addend(self, value: Imm) -> Self {
        Self(self.0 & 0xf_ffff | value.encode())
    }

    /// Whether it extends a byte or a half with its sign.
    #[inline]
    pub(crate) const fn is_sign_extension(self) -> bool {
        let bits = self.0 & 0xfff0_707f;
        bits == Unary::SextB.encode() || bits == Unary::SextH.encode()
    }

    /// With each register replaced by what `to` says of it.
    #[must_use]
    pub fn renamed(self, to: impl Fn(Reg) -> Reg) -> Self {
        self.with_registers(&to, &to, &to)
    }

    /// With the register that it writes, and its first and second operands, replaced. Those that
    /// it does not have are left alone.
    #[must_use]
    pub fn with_registers(
        self,
        rd: impl Fn(Reg) -> Reg,
        rs1: impl Fn(Reg) -> Reg,
        rs2: impl Fn(Reg) -> Reg,
    ) -> Self {
        let Self(mut w) = self;
        if self.writes() != 0 {
            w = w & !(31 << 7) | d(rd(Reg::field(w, 7)));
        }
        let form = self.form();
        let has_second = matches!(form, form::ALU | form::BRANCH | form::STORE);
        if has_second || matches!(form, form::IMMEDIATE | form::LOAD | form::JALR) {
            w = w & !(31 << 15) | a(rs1(Reg::field(w, 15)));
        }
        // The bits of a unary operation are where the others have a register.
        if has_second && w & 0xfff0_707f != Unary::ZextH.encode() {
            w = w & !(31 << 20) | b(rs2(Reg::field(w, 20)));
        }
        Self(w)
    }
}

impl std::fmt::Debug for Word {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inst().fmt(f)
    }
}

#[cfg(test)]
mod tests;
