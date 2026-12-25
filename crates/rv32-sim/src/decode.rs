//! RISC-V Unprivileged ISA (20240411): RV32I and M (chapters 2 and 12, tables of chapter 34), C
//! (chapter 26), Zba, Zbb and Zbs (chapter 28). An encoding that is reserved, or that belongs to
//! another extension, decodes to nothing.

/// Operations on two values, the second a register or an immediate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alu {
    Add,
    Sub,
    Sll,
    Slt,
    Sltu,
    Xor,
    Srl,
    Sra,
    Or,
    And,
    Mul,
    Mulh,
    Mulhsu,
    Mulhu,
    Div,
    Divu,
    Rem,
    Remu,
    Sh1add,
    Sh2add,
    Sh3add,
    Andn,
    Orn,
    Xnor,
    Min,
    Minu,
    Max,
    Maxu,
    Rol,
    Ror,
    Bclr,
    Bext,
    Binv,
    Bset,
}

/// Operations on one register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    Clz,
    Ctz,
    Cpop,
    SextB,
    SextH,
    ZextH,
    OrcB,
    Rev8,
}

/// What a branch compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compare {
    Eq,
    Ne,
    Lt,
    Ge,
    Ltu,
    Geu,
}

/// The size of a memory access, and how a load fills its register.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Byte,
    ByteUnsigned,
    Half,
    HalfUnsigned,
    Word,
}

impl Width {
    pub fn bytes(self) -> usize {
        match self {
            Self::Byte | Self::ByteUnsigned => 1,
            Self::Half | Self::HalfUnsigned => 2,
            Self::Word => 4,
        }
    }
}

/// A decoded instruction. Registers are numbers from 0 to 31, offsets are in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inst {
    /// LUI.
    Upper {
        rd: u8,
        value: u32,
    },
    /// AUIPC.
    UpperPc {
        rd: u8,
        value: u32,
    },
    /// JAL.
    Jump {
        rd: u8,
        offset: i32,
    },
    /// JALR.
    JumpRegister {
        rd: u8,
        rs1: u8,
        offset: i32,
    },
    Branch {
        compare: Compare,
        rs1: u8,
        rs2: u8,
        offset: i32,
    },
    Load {
        width: Width,
        rd: u8,
        rs1: u8,
        offset: i32,
    },
    Store {
        width: Width,
        rs1: u8,
        rs2: u8,
        offset: i32,
    },
    Immediate {
        alu: Alu,
        rd: u8,
        rs1: u8,
        value: u32,
    },
    Register {
        alu: Alu,
        rd: u8,
        rs1: u8,
        rs2: u8,
    },
    One {
        unary: Unary,
        rd: u8,
        rs1: u8,
    },
    Fence,
    /// `esp.vld.128.ip q, rs1, 16`: 16 bytes into a vector register, then the pointer moves past
    /// them.
    VectorLoad {
        q: u8,
        rs1: u8,
    },
    /// `esp.vst.128.ip q, rs1, 16`.
    VectorStore {
        q: u8,
        rs1: u8,
    },
}

/// The two vector transfers in the only registers and with the only step that the 68040 backend
/// uses: a load through a5 and a store through a3, of q0 to q3 (bits 10 and 11). The encodings are
/// the backend's, which ran on the chip (`P4COPY verified`, tools/vintage/rv32/corep4x); no other
/// form is known here, so that a change of register or step is a fault.
const VECTOR_LOAD: u32 = 0x0313_809f;
const VECTOR_STORE: u32 = 0x8312_809f;
const VECTOR_REGISTER: u32 = 3 << 10;

/// A 32-bit instruction (its two low bits are set), or `None` if it is not one of ours.
pub fn decode(w: u32) -> Option<Inst> {
    let rd = (w >> 7 & 31) as u8;
    let rs1 = (w >> 15 & 31) as u8;
    let rs2 = (w >> 20 & 31) as u8;
    let funct3 = w >> 12 & 7;
    let immediate = w as i32 >> 20;
    Some(match w & 0x7f {
        0x37 => Inst::Upper {
            rd,
            value: w & !0xfff,
        },
        0x17 => Inst::UpperPc {
            rd,
            value: w & !0xfff,
        },
        0x6f => Inst::Jump {
            rd,
            offset: (w as i32 >> 31) << 20
                | (w & 0xff000 | w >> 9 & 0x800 | w >> 20 & 0x7fe) as i32,
        },
        0x67 if funct3 == 0 => Inst::JumpRegister {
            rd,
            rs1,
            offset: immediate,
        },
        0x63 => Inst::Branch {
            compare: match funct3 {
                0 => Compare::Eq,
                1 => Compare::Ne,
                4 => Compare::Lt,
                5 => Compare::Ge,
                6 => Compare::Ltu,
                7 => Compare::Geu,
                _ => return None,
            },
            rs1,
            rs2,
            offset: (w as i32 >> 31) << 12
                | (w << 4 & 0x800 | w >> 20 & 0x7e0 | w >> 7 & 0x1e) as i32,
        },
        0x03 => Inst::Load {
            width: match funct3 {
                0 => Width::Byte,
                1 => Width::Half,
                2 => Width::Word,
                4 => Width::ByteUnsigned,
                5 => Width::HalfUnsigned,
                _ => return None,
            },
            rd,
            rs1,
            offset: immediate,
        },
        0x23 => Inst::Store {
            width: match funct3 {
                0 => Width::Byte,
                1 => Width::Half,
                2 => Width::Word,
                _ => return None,
            },
            rs1,
            rs2,
            offset: (w as i32 >> 25) << 5 | i32::from(rd),
        },
        0x13 => return immediate_operation(w, rd, rs1),
        0x33 if w >> 20 == 0x080 && funct3 == 4 => Inst::One {
            unary: Unary::ZextH,
            rd,
            rs1,
        },
        0x33 => Inst::Register {
            alu: register_operation(w >> 25, funct3)?,
            rd,
            rs1,
            rs2,
        },
        // FENCE alone. FENCE.I, of the same opcode, belongs to whoever publishes the code.
        0x0f if funct3 == 0 => Inst::Fence,
        0x1f => {
            let q = (w >> 10 & 3) as u8;
            match w & !VECTOR_REGISTER {
                VECTOR_LOAD => Inst::VectorLoad { q, rs1: 15 },
                VECTOR_STORE => Inst::VectorStore { q, rs1: 13 },
                _ => return None,
            }
        }
        _ => return None,
    })
}

fn immediate_operation(w: u32, rd: u8, rs1: u8) -> Option<Inst> {
    let signed = (w as i32 >> 20) as u32;
    let shift = w >> 20 & 31;
    let one = |unary| Some(Inst::One { unary, rd, rs1 });
    let (alu, value) = match (w >> 12 & 7, w >> 25) {
        (0, _) => (Alu::Add, signed),
        (2, _) => (Alu::Slt, signed),
        (3, _) => (Alu::Sltu, signed),
        (4, _) => (Alu::Xor, signed),
        (6, _) => (Alu::Or, signed),
        (7, _) => (Alu::And, signed),
        (1, 0x00) => (Alu::Sll, shift),
        (1, 0x14) => (Alu::Bset, shift),
        (1, 0x24) => (Alu::Bclr, shift),
        (1, 0x34) => (Alu::Binv, shift),
        (1, 0x30) => {
            return one(match shift {
                0 => Unary::Clz,
                1 => Unary::Ctz,
                2 => Unary::Cpop,
                4 => Unary::SextB,
                5 => Unary::SextH,
                _ => return None,
            });
        }
        (5, 0x00) => (Alu::Srl, shift),
        (5, 0x20) => (Alu::Sra, shift),
        (5, 0x24) => (Alu::Bext, shift),
        (5, 0x30) => (Alu::Ror, shift),
        (5, 0x14) if shift == 7 => return one(Unary::OrcB),
        (5, 0x34) if shift == 24 => return one(Unary::Rev8),
        _ => return None,
    };
    Some(Inst::Immediate {
        alu,
        rd,
        rs1,
        value,
    })
}

fn register_operation(funct7: u32, funct3: u32) -> Option<Alu> {
    Some(match (funct7, funct3) {
        (0x00, 0) => Alu::Add,
        (0x00, 1) => Alu::Sll,
        (0x00, 2) => Alu::Slt,
        (0x00, 3) => Alu::Sltu,
        (0x00, 4) => Alu::Xor,
        (0x00, 5) => Alu::Srl,
        (0x00, 6) => Alu::Or,
        (0x00, 7) => Alu::And,
        (0x20, 0) => Alu::Sub,
        (0x20, 4) => Alu::Xnor,
        (0x20, 5) => Alu::Sra,
        (0x20, 6) => Alu::Orn,
        (0x20, 7) => Alu::Andn,
        (0x01, 0) => Alu::Mul,
        (0x01, 1) => Alu::Mulh,
        (0x01, 2) => Alu::Mulhsu,
        (0x01, 3) => Alu::Mulhu,
        (0x01, 4) => Alu::Div,
        (0x01, 5) => Alu::Divu,
        (0x01, 6) => Alu::Rem,
        (0x01, 7) => Alu::Remu,
        (0x05, 4) => Alu::Min,
        (0x05, 5) => Alu::Minu,
        (0x05, 6) => Alu::Max,
        (0x05, 7) => Alu::Maxu,
        (0x10, 2) => Alu::Sh1add,
        (0x10, 4) => Alu::Sh2add,
        (0x10, 6) => Alu::Sh3add,
        (0x14, 1) => Alu::Bset,
        (0x24, 1) => Alu::Bclr,
        (0x24, 5) => Alu::Bext,
        (0x34, 1) => Alu::Binv,
        (0x30, 1) => Alu::Rol,
        (0x30, 5) => Alu::Ror,
        _ => return None,
    })
}

/// The 32-bit instruction that a compressed one stands for, or `None` if it is reserved or a
/// floating-point one.
pub fn expand(half: u16) -> Option<u32> {
    let w = u32::from(half);
    // Bit `from` of the instruction, moved to bit `to`; and a run of `count` of them.
    let bits = |from: u32, count: u32, to: u32| (w >> from & ((1 << count) - 1)) << to;
    let sign = |from: u32, to: u32| if w >> from & 1 != 0 { !0 << to } else { 0 };
    let full = w >> 7 & 31;
    let second = w >> 2 & 31;
    let (high, low) = (8 + (w >> 7 & 7), 8 + (w >> 2 & 7));
    let six = sign(12, 5) | second;
    let word_offset = bits(10, 3, 3) | bits(6, 1, 2) | bits(5, 1, 6);
    Some(match (w & 3, w >> 13) {
        // C.ADDI4SPN, C.LW, C.SW
        (0, 0) => {
            let offset = bits(11, 2, 4) | bits(7, 4, 6) | bits(6, 1, 2) | bits(5, 1, 3);
            if offset == 0 {
                return None;
            }
            i_type(0x13, 0, low, 2, offset)
        }
        (0, 2) => i_type(0x03, 2, low, high, word_offset),
        (0, 6) => s_type(2, high, low, word_offset),
        // C.ADDI (C.NOP), C.JAL, C.LI
        (1, 0) => i_type(0x13, 0, full, full, six),
        (1, 1) => j_type(1, jump_offset(w)),
        (1, 2) => i_type(0x13, 0, full, 0, six),
        // C.ADDI16SP, C.LUI
        (1, 3) if full == 2 => {
            let offset =
                sign(12, 9) | bits(6, 1, 4) | bits(5, 1, 6) | bits(3, 2, 7) | bits(2, 1, 5);
            if offset == 0 {
                return None;
            }
            i_type(0x13, 0, 2, 2, offset)
        }
        (1, 3) if six != 0 => six << 12 | full << 7 | 0x37,
        (1, 4) => return expand_arithmetic(w, high, low, six),
        (1, 5) => j_type(0, jump_offset(w)),
        // C.BEQZ, C.BNEZ
        (1, 6 | 7) => {
            let offset =
                sign(12, 8) | bits(10, 2, 3) | bits(5, 2, 6) | bits(3, 2, 1) | bits(2, 1, 5);
            b_type(w >> 13 & 1, high, offset)
        }
        // C.SLLI, C.LWSP
        (2, 0) if w >> 12 & 1 == 0 => i_type(0x13, 1, full, full, second),
        (2, 2) if full != 0 => i_type(
            0x03,
            2,
            full,
            2,
            bits(12, 1, 5) | bits(4, 3, 2) | bits(2, 2, 6),
        ),
        (2, 4) => match (w >> 12 & 1, full, second) {
            (_, 0, 0) => return None,                   // reserved, C.EBREAK
            (0, _, 0) => i_type(0x67, 0, 0, full, 0),   // C.JR
            (1, _, 0) => i_type(0x67, 0, 1, full, 0),   // C.JALR
            (0, _, _) => r_type(0, 0, full, 0, second), // C.MV
            _ => r_type(0, 0, full, full, second),      // C.ADD
        },
        // C.SWSP
        (2, 6) => s_type(2, 2, second, bits(9, 4, 2) | bits(7, 2, 6)),
        _ => return None,
    })
}

/// C.SRLI, C.SRAI, C.ANDI, C.SUB, C.XOR, C.OR and C.AND.
fn expand_arithmetic(w: u32, high: u32, low: u32, six: u32) -> Option<u32> {
    let shift = w >> 2 & 31;
    Some(match (w >> 10 & 3, w >> 12 & 1, w >> 5 & 3) {
        (0, 0, _) => i_type(0x13, 5, high, high, shift),
        (1, 0, _) => i_type(0x13, 5, high, high, 0x400 | shift),
        (2, _, _) => i_type(0x13, 7, high, high, six),
        (3, 0, 0) => r_type(0x20, 0, high, high, low),
        (3, 0, 1) => r_type(0, 4, high, high, low),
        (3, 0, 2) => r_type(0, 6, high, high, low),
        (3, 0, 3) => r_type(0, 7, high, high, low),
        _ => return None,
    })
}

fn jump_offset(w: u32) -> u32 {
    let bit = |from: u32, to: u32| (w >> from & 1) << to;
    (if w >> 12 & 1 != 0 { !0 << 11 } else { 0 })
        | bit(11, 4)
        | (w >> 9 & 3) << 8
        | bit(8, 10)
        | bit(7, 6)
        | bit(6, 7)
        | (w >> 3 & 7) << 1
        | bit(2, 5)
}

fn i_type(opcode: u32, funct3: u32, rd: u32, rs1: u32, immediate: u32) -> u32 {
    immediate << 20 | rs1 << 15 | funct3 << 12 | rd << 7 | opcode
}

fn r_type(funct7: u32, funct3: u32, rd: u32, rs1: u32, rs2: u32) -> u32 {
    funct7 << 25 | rs2 << 20 | rs1 << 15 | funct3 << 12 | rd << 7 | 0x33
}

fn s_type(funct3: u32, rs1: u32, rs2: u32, offset: u32) -> u32 {
    (offset >> 5) << 25 | rs2 << 20 | rs1 << 15 | funct3 << 12 | (offset & 31) << 7 | 0x23
}

fn b_type(funct3: u32, rs1: u32, offset: u32) -> u32 {
    (offset >> 12 & 1) << 31
        | (offset >> 5 & 63) << 25
        | rs1 << 15
        | funct3 << 12
        | (offset >> 1 & 15) << 8
        | (offset >> 11 & 1) << 7
        | 0x63
}

fn j_type(rd: u32, offset: u32) -> u32 {
    (offset >> 20 & 1) << 31
        | (offset >> 1 & 0x3ff) << 21
        | (offset >> 11 & 1) << 20
        | (offset >> 12 & 0xff) << 12
        | rd << 7
        | 0x6f
}
