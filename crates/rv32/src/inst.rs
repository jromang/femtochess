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
        pub enum $name {
            $($(#[$variant])* $operation,)*
        }

        impl $name {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$operation,)*];

            const fn encode(self) -> u32 {
                match self {
                    $(Self::$operation => $bits,)*
                }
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
    /// The one encoder.
    #[inline]
    pub const fn encode(self) -> Word {
        const fn d(reg: Reg) -> u32 {
            reg.number() << 7
        }
        const fn a(reg: Reg) -> u32 {
            reg.number() << 15
        }
        const fn b(reg: Reg) -> u32 {
            reg.number() << 20
        }
        Word(match self {
            Self::Alu { op, rd, rs1, rs2 } => op.encode() | d(rd) | a(rs1) | b(rs2),
            Self::AluImm { op, rd, rs1, value } => op.encode() | d(rd) | a(rs1) | value.encode(),
            Self::Shift {
                op,
                rd,
                rs1,
                amount,
            } => op.encode() | d(rd) | a(rs1) | amount.value() << 20,
            Self::Unary { op, rd, rs1 } => op.encode() | d(rd) | a(rs1),
            Self::Lui { rd, value } => form::LUI | d(rd) | value.value(),
            Self::Auipc { rd, value } => form::AUIPC | d(rd) | value.value(),
            Self::Load {
                op,
                rd,
                base,
                offset,
            } => op.encode() | d(rd) | a(base) | offset.encode(),
            Self::Store {
                op,
                value,
                base,
                offset,
            } => op.encode() | b(value) | a(base) | offset.encode_store(),
            Self::Branch {
                test,
                rs1,
                rs2,
                offset,
            } => test.encode() | a(rs1) | b(rs2) | offset.encode(),
            Self::Jal { rd, offset } => form::JAL | d(rd) | offset.encode(),
            Self::Jalr { rd, base, offset } => form::JALR | d(rd) | a(base) | offset.encode(),
            Self::Fence(fence) => fence.encode(),
            Self::ReadCycles { rd } => READ_CYCLES | d(rd),
            Self::VectorLoad(q) => VECTOR_LOAD | q.encode(),
            Self::VectorStore(q) => VECTOR_STORE | q.encode(),
            Self::Unresolved => 0,
        })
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

impl From<Inst> for Word {
    fn from(inst: Inst) -> Self {
        inst.encode()
    }
}

impl Word {
    /// Does nothing; the end of the work on some code takes it out.
    pub const NOP: Self = Inst::copy(Reg::ZERO, Reg::ZERO).encode();
    pub const UNRESOLVED: Self = Inst::Unresolved.encode();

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
    const fn form(self) -> u32 {
        self.0 & 0x7f
    }

    /// The register that it writes, as a set: `x0` for one that forgets its result. Empty for the
    /// instructions that write none.
    #[inline]
    pub const fn writes(self) -> u32 {
        match self.form() {
            form::ALU
            | form::IMMEDIATE
            | form::LUI
            | form::AUIPC
            | form::LOAD
            | form::JAL
            | form::JALR
            | form::SYSTEM => Reg::field(self.0, 7).bit(),
            _ => 0,
        }
    }

    /// The registers that it names as its operands, as a set, `x0` among them. The vector
    /// transfers' own pointers are not in it.
    #[inline]
    pub const fn reads(self) -> u32 {
        let (rs1, rs2) = (Reg::field(self.0, 15).bit(), Reg::field(self.0, 20).bit());
        match self.form() {
            form::ALU | form::BRANCH | form::STORE => rs1 | rs2,
            form::IMMEDIATE | form::LOAD | form::JALR => rs1,
            _ => 0,
        }
    }

    /// The first register that a plain instruction reads.
    #[inline]
    pub(crate) const fn first_operand(self) -> Option<Reg> {
        match self.form() {
            form::ALU | form::IMMEDIATE | form::LOAD | form::STORE => Some(Reg::field(self.0, 15)),
            _ => None,
        }
    }

    /// Whether it does nothing but give a register a value made of others: no memory, no jump.
    #[inline]
    pub const fn is_pure(self) -> bool {
        matches!(self.form(), form::ALU | form::IMMEDIATE | form::LUI)
    }

    /// Whether what follows it in memory always follows it in time, and it is known in full:
    /// neither a transfer nor one of the instructions that order others.
    #[inline]
    pub const fn is_plain(self) -> bool {
        self.is_pure() || matches!(self.form(), form::LOAD | form::STORE)
    }

    #[inline]
    pub(crate) const fn is_branch(self) -> bool {
        self.form() == form::BRANCH
    }

    /// Whether it goes to a place that is known, and leaves no return address.
    #[inline]
    pub(crate) const fn is_jump(self) -> bool {
        self.form() == form::JAL && self.writes() == Reg::ZERO.bit()
    }

    /// Whether it goes to a place that is known, and leaves the address of what follows it.
    #[inline]
    pub(crate) const fn is_call(self) -> bool {
        self.form() == form::JAL && self.writes() != Reg::ZERO.bit()
    }

    /// Whether it is a branch whose destination is still to come.
    #[inline]
    pub const fn is_open_branch(self) -> bool {
        self.is_branch() && BranchOffset::decode(self.0).bytes() == 0
    }

    /// The distance to where a branch or a direct jump goes, in bytes.
    #[inline]
    pub const fn offset(self) -> Option<i32> {
        match self.form() {
            form::BRANCH => Some(BranchOffset::decode(self.0).bytes()),
            form::JAL => Some(JumpOffset::decode(self.0).bytes()),
            _ => None,
        }
    }

    /// The same branch or jump over another distance. Any other instruction as it is.
    pub fn with_offset(self, bytes: i32) -> Result<Self, Error> {
        Ok(match self.inst() {
            Inst::Branch { test, rs1, rs2, .. } => Inst::Branch {
                test,
                rs1,
                rs2,
                offset: BranchOffset::new(bytes)?,
            }
            .encode(),
            Inst::Jal { rd, .. } => Inst::Jal {
                rd,
                offset: JumpOffset::new(bytes)?,
            }
            .encode(),
            _ => self,
        })
    }

    /// The same branch, taken when this one is not. Any other instruction as it is.
    #[must_use]
    pub const fn inverted(self) -> Self {
        match self.inst() {
            Inst::Branch {
                test,
                rs1,
                rs2,
                offset,
            } => Inst::Branch {
                test: test.inverse(),
                rs1,
                rs2,
                offset,
            }
            .encode(),
            _ => self,
        }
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
        let mut inst = self.inst();
        match &mut inst {
            Inst::Alu {
                rd: d,
                rs1: a,
                rs2: b,
                ..
            } => (*d, *a, *b) = (rd(*d), rs1(*a), rs2(*b)),
            Inst::AluImm { rd: d, rs1: a, .. }
            | Inst::Shift { rd: d, rs1: a, .. }
            | Inst::Unary { rd: d, rs1: a, .. }
            | Inst::Load { rd: d, base: a, .. }
            | Inst::Jalr { rd: d, base: a, .. } => (*d, *a) = (rd(*d), rs1(*a)),
            Inst::Store { value, base, .. } => (*base, *value) = (rs1(*base), rs2(*value)),
            Inst::Branch { rs1: a, rs2: b, .. } => (*a, *b) = (rs1(*a), rs2(*b)),
            Inst::Lui { rd: d, .. }
            | Inst::Auipc { rd: d, .. }
            | Inst::Jal { rd: d, .. }
            | Inst::ReadCycles { rd: d } => *d = rd(*d),
            Inst::Fence(_) | Inst::VectorLoad(_) | Inst::VectorStore(_) | Inst::Unresolved => {}
        }
        inst.encode()
    }
}

impl std::fmt::Debug for Word {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inst().fmt(f)
    }
}

#[cfg(test)]
mod tests;
