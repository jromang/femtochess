//! The instruction set as data: one pattern per instruction form (PRM chapter 4 and 8 encodings), each with the
//! effective-address modes it accepts. The 65 536-entry decode table is built from it once, and the disassembler
//! reads the same patterns, so decoding and disassembly cannot disagree.

/// Operand size of an instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sz {
    B,
    W,
    L,
}

impl Sz {
    #[inline(always)]
    pub(crate) const fn bytes(self) -> u32 {
        match self {
            Sz::B => 1,
            Sz::W => 2,
            Sz::L => 4,
        }
    }

    #[inline(always)]
    pub(crate) const fn mask(self) -> u32 {
        match self {
            Sz::B => 0xFF,
            Sz::W => 0xFFFF,
            Sz::L => 0xFFFF_FFFF,
        }
    }

    /// The number of the sign bit (7, 15 or 31).
    #[inline(always)]
    pub(crate) const fn sign_bit(self) -> u32 {
        match self {
            Sz::B => 7,
            Sz::W => 15,
            Sz::L => 31,
        }
    }

    #[inline(always)]
    pub(crate) const fn msb(self) -> u32 {
        match self {
            Sz::B => 0x80,
            Sz::W => 0x8000,
            Sz::L => 0x8000_0000,
        }
    }
}

/// The operation of the ADD and SUB families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Alu {
    Add,
    Sub,
}

/// The logical operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Logic {
    And,
    Or,
    Eor,
}

/// The shift and rotate families, in their encoding order (bits 4-3, or 10-9 for memory).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shift {
    As,
    Ls,
    Rox,
    Ro,
}

/// What an opcode word decodes to; the handler reads registers and modes from the word itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    Illegal,
    Nop,
    Move(Sz),
    Movea(Sz),
    Moveq,
    Lea,
    Pea,
    Clr(Sz),
    Tst(Sz),
    Exg,
    Swap,
    Ext(Sz),
    Arith(Alu, Sz),
    ArithMem(Alu, Sz),
    ArithA(Alu, Sz),
    ArithX(Alu, Sz),
    ArithI(Alu, Sz),
    ArithQ(Alu, Sz),
    Cmp(Sz),
    Cmpa(Sz),
    Cmpm(Sz),
    Cmpi(Sz),
    Neg(Sz),
    Negx(Sz),
    Logic(Logic, Sz),
    LogicMem(Logic, Sz),
    LogicI(Logic, Sz),
    Not(Sz),
    Shift(Shift, Sz),
    ShiftMem(Shift),
    Bcc,
    Dbcc,
    Scc,
    Jmp,
    Jsr,
    Rts,
    Rtr,
    Rte,
    Link,
    Unlk,
    LogicSr(Logic, bool),
    MoveToSr(bool),
    MoveFromSr,
    MoveUsp,
    Reset,
    MovemToMem(Sz),
    MovemToReg(Sz),
    Movep,
    Bit(bool),
    Tas,
    Mul(bool),
    Div(bool),
    Bcd(bool),
    Nbcd,
    Chk,
    Trap,
    Trapv,
    Stop,
}

/// A set of effective-address modes, one bit per mode in `EaSet::*` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EaSet(pub u16);

impl EaSet {
    pub const NONE: Self = Self(0);
    pub const DN: u16 = 1 << 0;
    pub const AN: u16 = 1 << 1;
    pub const IND: u16 = 1 << 2;
    pub const POSTINC: u16 = 1 << 3;
    pub const PREDEC: u16 = 1 << 4;
    pub const DISP: u16 = 1 << 5;
    pub const INDEX: u16 = 1 << 6;
    pub const ABS_W: u16 = 1 << 7;
    pub const ABS_L: u16 = 1 << 8;
    pub const PC_DISP: u16 = 1 << 9;
    pub const PC_INDEX: u16 = 1 << 10;
    pub const IMM: u16 = 1 << 11;

    /// PRM 2.2.6 categories.
    pub const ALL: Self = Self(0x0FFF);
    pub const DATA: Self = Self(0x0FFF & !Self::AN);
    pub const MEMORY: Self = Self(0x0FFF & !Self::AN & !Self::DN);
    pub const CONTROL: Self = Self(
        Self::IND
            | Self::DISP
            | Self::INDEX
            | Self::ABS_W
            | Self::ABS_L
            | Self::PC_DISP
            | Self::PC_INDEX,
    );
    pub const ALTERABLE: Self = Self(0x01FF);
    pub const DATA_ALT: Self = Self(0x01FF & !Self::AN);
    pub const MEMORY_ALT: Self = Self(0x01FF & !Self::AN & !Self::DN);
    pub const CONTROL_ALT: Self =
        Self(Self::IND | Self::DISP | Self::INDEX | Self::ABS_W | Self::ABS_L);

    const fn contains(self, mode: Option<u16>) -> bool {
        match mode {
            Some(m) => self.0 & m != 0,
            None => false,
        }
    }
}

/// The mode bit of an effective-address field (`mode`, `reg` as encoded), or `None` for an invalid one.
pub(crate) const fn ea_mode(mode: u16, reg: u16) -> Option<u16> {
    Some(match (mode, reg) {
        (0, _) => EaSet::DN,
        (1, _) => EaSet::AN,
        (2, _) => EaSet::IND,
        (3, _) => EaSet::POSTINC,
        (4, _) => EaSet::PREDEC,
        (5, _) => EaSet::DISP,
        (6, _) => EaSet::INDEX,
        (7, 0) => EaSet::ABS_W,
        (7, 1) => EaSet::ABS_L,
        (7, 2) => EaSet::PC_DISP,
        (7, 3) => EaSet::PC_INDEX,
        (7, 4) => EaSet::IMM,
        _ => return None,
    })
}

/// One instruction form.
pub struct OpPattern {
    pub mask: u16,
    pub bits: u16,
    pub mnemonic: &'static str,
    /// Modes accepted in bits 5-0 (`NONE`: that field is not an effective address).
    pub ea: EaSet,
    /// Modes accepted in MOVE's destination field, bits 11-6 (register 11-9, mode 8-6).
    pub ea2: EaSet,
    pub(crate) op: Op,
}

impl core::fmt::Debug for OpPattern {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("OpPattern")
            .field("mask", &self.mask)
            .field("bits", &self.bits)
            .field("mnemonic", &self.mnemonic)
            .finish_non_exhaustive()
    }
}

const fn p(
    mask: u16,
    bits: u16,
    mnemonic: &'static str,
    ea: EaSet,
    ea2: EaSet,
    op: Op,
) -> OpPattern {
    OpPattern {
        mask,
        bits,
        mnemonic,
        ea,
        ea2,
        op,
    }
}

const N: EaSet = EaSet::NONE;

pub static OPCODES: &[OpPattern] = &PATTERNS;

/// The patterns as a constant, so that each handler of the dispatch knows its operation when it is compiled.
const PATTERNS: [OpPattern; 164] = [
    p(0xFFFF, 0x4E71, "nop", N, N, Op::Nop),
    p(
        0xF000,
        0x1000,
        "move.b",
        EaSet::DATA,
        EaSet::DATA_ALT,
        Op::Move(Sz::B),
    ),
    p(
        0xF000,
        0x3000,
        "move.w",
        EaSet::ALL,
        EaSet::DATA_ALT,
        Op::Move(Sz::W),
    ),
    p(
        0xF000,
        0x2000,
        "move.l",
        EaSet::ALL,
        EaSet::DATA_ALT,
        Op::Move(Sz::L),
    ),
    p(0xF1C0, 0x3040, "movea.w", EaSet::ALL, N, Op::Movea(Sz::W)),
    p(0xF1C0, 0x2040, "movea.l", EaSet::ALL, N, Op::Movea(Sz::L)),
    p(0xF100, 0x7000, "moveq", N, N, Op::Moveq),
    p(0xF1C0, 0x41C0, "lea", EaSet::CONTROL, N, Op::Lea),
    p(0xFFC0, 0x4840, "pea", EaSet::CONTROL, N, Op::Pea),
    p(0xFFC0, 0x4200, "clr.b", EaSet::DATA_ALT, N, Op::Clr(Sz::B)),
    p(0xFFC0, 0x4240, "clr.w", EaSet::DATA_ALT, N, Op::Clr(Sz::W)),
    p(0xFFC0, 0x4280, "clr.l", EaSet::DATA_ALT, N, Op::Clr(Sz::L)),
    p(0xFFC0, 0x4A00, "tst.b", EaSet::DATA_ALT, N, Op::Tst(Sz::B)),
    p(0xFFC0, 0x4A40, "tst.w", EaSet::DATA_ALT, N, Op::Tst(Sz::W)),
    p(0xFFC0, 0x4A80, "tst.l", EaSet::DATA_ALT, N, Op::Tst(Sz::L)),
    p(0xF1F8, 0xC140, "exg", N, N, Op::Exg),
    p(0xF1F8, 0xC148, "exg", N, N, Op::Exg),
    p(0xF1F8, 0xC188, "exg", N, N, Op::Exg),
    p(0xFFF8, 0x4840, "swap", N, N, Op::Swap),
    p(0xFFF8, 0x4880, "ext.w", N, N, Op::Ext(Sz::W)),
    p(0xFFF8, 0x48C0, "ext.l", N, N, Op::Ext(Sz::L)),
    p(
        0xF1C0,
        0xD000,
        "add.b",
        EaSet::DATA,
        N,
        Op::Arith(Alu::Add, Sz::B),
    ),
    p(
        0xF1C0,
        0xD100,
        "add.b",
        EaSet::MEMORY_ALT,
        N,
        Op::ArithMem(Alu::Add, Sz::B),
    ),
    p(0xF1F0, 0xD100, "addx.b", N, N, Op::ArithX(Alu::Add, Sz::B)),
    p(
        0xF1C0,
        0xD040,
        "add.w",
        EaSet::ALL,
        N,
        Op::Arith(Alu::Add, Sz::W),
    ),
    p(
        0xF1C0,
        0xD140,
        "add.w",
        EaSet::MEMORY_ALT,
        N,
        Op::ArithMem(Alu::Add, Sz::W),
    ),
    p(0xF1F0, 0xD140, "addx.w", N, N, Op::ArithX(Alu::Add, Sz::W)),
    p(
        0xF1C0,
        0xD080,
        "add.l",
        EaSet::ALL,
        N,
        Op::Arith(Alu::Add, Sz::L),
    ),
    p(
        0xF1C0,
        0xD180,
        "add.l",
        EaSet::MEMORY_ALT,
        N,
        Op::ArithMem(Alu::Add, Sz::L),
    ),
    p(0xF1F0, 0xD180, "addx.l", N, N, Op::ArithX(Alu::Add, Sz::L)),
    p(
        0xF1C0,
        0xD0C0,
        "adda.w",
        EaSet::ALL,
        N,
        Op::ArithA(Alu::Add, Sz::W),
    ),
    p(
        0xF1C0,
        0xD1C0,
        "adda.l",
        EaSet::ALL,
        N,
        Op::ArithA(Alu::Add, Sz::L),
    ),
    p(
        0xF1C0,
        0x9000,
        "sub.b",
        EaSet::DATA,
        N,
        Op::Arith(Alu::Sub, Sz::B),
    ),
    p(
        0xF1C0,
        0x9100,
        "sub.b",
        EaSet::MEMORY_ALT,
        N,
        Op::ArithMem(Alu::Sub, Sz::B),
    ),
    p(0xF1F0, 0x9100, "subx.b", N, N, Op::ArithX(Alu::Sub, Sz::B)),
    p(
        0xF1C0,
        0x9040,
        "sub.w",
        EaSet::ALL,
        N,
        Op::Arith(Alu::Sub, Sz::W),
    ),
    p(
        0xF1C0,
        0x9140,
        "sub.w",
        EaSet::MEMORY_ALT,
        N,
        Op::ArithMem(Alu::Sub, Sz::W),
    ),
    p(0xF1F0, 0x9140, "subx.w", N, N, Op::ArithX(Alu::Sub, Sz::W)),
    p(
        0xF1C0,
        0x9080,
        "sub.l",
        EaSet::ALL,
        N,
        Op::Arith(Alu::Sub, Sz::L),
    ),
    p(
        0xF1C0,
        0x9180,
        "sub.l",
        EaSet::MEMORY_ALT,
        N,
        Op::ArithMem(Alu::Sub, Sz::L),
    ),
    p(0xF1F0, 0x9180, "subx.l", N, N, Op::ArithX(Alu::Sub, Sz::L)),
    p(
        0xF1C0,
        0x90C0,
        "suba.w",
        EaSet::ALL,
        N,
        Op::ArithA(Alu::Sub, Sz::W),
    ),
    p(
        0xF1C0,
        0x91C0,
        "suba.l",
        EaSet::ALL,
        N,
        Op::ArithA(Alu::Sub, Sz::L),
    ),
    p(
        0xFFC0,
        0x0600,
        "addi.b",
        EaSet::DATA_ALT,
        N,
        Op::ArithI(Alu::Add, Sz::B),
    ),
    p(
        0xFFC0,
        0x0640,
        "addi.w",
        EaSet::DATA_ALT,
        N,
        Op::ArithI(Alu::Add, Sz::W),
    ),
    p(
        0xFFC0,
        0x0680,
        "addi.l",
        EaSet::DATA_ALT,
        N,
        Op::ArithI(Alu::Add, Sz::L),
    ),
    p(
        0xFFC0,
        0x0400,
        "subi.b",
        EaSet::DATA_ALT,
        N,
        Op::ArithI(Alu::Sub, Sz::B),
    ),
    p(
        0xFFC0,
        0x0440,
        "subi.w",
        EaSet::DATA_ALT,
        N,
        Op::ArithI(Alu::Sub, Sz::W),
    ),
    p(
        0xFFC0,
        0x0480,
        "subi.l",
        EaSet::DATA_ALT,
        N,
        Op::ArithI(Alu::Sub, Sz::L),
    ),
    p(
        0xF1C0,
        0x5000,
        "addq.b",
        EaSet::DATA_ALT,
        N,
        Op::ArithQ(Alu::Add, Sz::B),
    ),
    p(
        0xF1C0,
        0x5040,
        "addq.w",
        EaSet::ALTERABLE,
        N,
        Op::ArithQ(Alu::Add, Sz::W),
    ),
    p(
        0xF1C0,
        0x5080,
        "addq.l",
        EaSet::ALTERABLE,
        N,
        Op::ArithQ(Alu::Add, Sz::L),
    ),
    p(
        0xF1C0,
        0x5100,
        "subq.b",
        EaSet::DATA_ALT,
        N,
        Op::ArithQ(Alu::Sub, Sz::B),
    ),
    p(
        0xF1C0,
        0x5140,
        "subq.w",
        EaSet::ALTERABLE,
        N,
        Op::ArithQ(Alu::Sub, Sz::W),
    ),
    p(
        0xF1C0,
        0x5180,
        "subq.l",
        EaSet::ALTERABLE,
        N,
        Op::ArithQ(Alu::Sub, Sz::L),
    ),
    p(0xF1C0, 0xB000, "cmp.b", EaSet::DATA, N, Op::Cmp(Sz::B)),
    p(0xF1F8, 0xB108, "cmpm.b", N, N, Op::Cmpm(Sz::B)),
    p(
        0xFFC0,
        0x0C00,
        "cmpi.b",
        EaSet::DATA_ALT,
        N,
        Op::Cmpi(Sz::B),
    ),
    p(0xFFC0, 0x4400, "neg.b", EaSet::DATA_ALT, N, Op::Neg(Sz::B)),
    p(
        0xFFC0,
        0x4000,
        "negx.b",
        EaSet::DATA_ALT,
        N,
        Op::Negx(Sz::B),
    ),
    p(0xF1C0, 0xB040, "cmp.w", EaSet::ALL, N, Op::Cmp(Sz::W)),
    p(0xF1F8, 0xB148, "cmpm.w", N, N, Op::Cmpm(Sz::W)),
    p(
        0xFFC0,
        0x0C40,
        "cmpi.w",
        EaSet::DATA_ALT,
        N,
        Op::Cmpi(Sz::W),
    ),
    p(0xFFC0, 0x4440, "neg.w", EaSet::DATA_ALT, N, Op::Neg(Sz::W)),
    p(
        0xFFC0,
        0x4040,
        "negx.w",
        EaSet::DATA_ALT,
        N,
        Op::Negx(Sz::W),
    ),
    p(0xF1C0, 0xB080, "cmp.l", EaSet::ALL, N, Op::Cmp(Sz::L)),
    p(0xF1F8, 0xB188, "cmpm.l", N, N, Op::Cmpm(Sz::L)),
    p(
        0xFFC0,
        0x0C80,
        "cmpi.l",
        EaSet::DATA_ALT,
        N,
        Op::Cmpi(Sz::L),
    ),
    p(0xFFC0, 0x4480, "neg.l", EaSet::DATA_ALT, N, Op::Neg(Sz::L)),
    p(
        0xFFC0,
        0x4080,
        "negx.l",
        EaSet::DATA_ALT,
        N,
        Op::Negx(Sz::L),
    ),
    p(
        0xF1C0,
        0xC000,
        "and.b",
        EaSet::DATA,
        N,
        Op::Logic(Logic::And, Sz::B),
    ),
    p(
        0xF1C0,
        0xC100,
        "and.b",
        EaSet::MEMORY_ALT,
        N,
        Op::LogicMem(Logic::And, Sz::B),
    ),
    p(
        0xF1C0,
        0x8000,
        "or.b",
        EaSet::DATA,
        N,
        Op::Logic(Logic::Or, Sz::B),
    ),
    p(
        0xF1C0,
        0x8100,
        "or.b",
        EaSet::MEMORY_ALT,
        N,
        Op::LogicMem(Logic::Or, Sz::B),
    ),
    p(
        0xF1C0,
        0xB100,
        "eor.b",
        EaSet::DATA_ALT,
        N,
        Op::LogicMem(Logic::Eor, Sz::B),
    ),
    p(
        0xFFC0,
        0x0200,
        "andi.b",
        EaSet::DATA_ALT,
        N,
        Op::LogicI(Logic::And, Sz::B),
    ),
    p(
        0xFFC0,
        0x0000,
        "ori.b",
        EaSet::DATA_ALT,
        N,
        Op::LogicI(Logic::Or, Sz::B),
    ),
    p(
        0xFFC0,
        0x0A00,
        "eori.b",
        EaSet::DATA_ALT,
        N,
        Op::LogicI(Logic::Eor, Sz::B),
    ),
    p(0xFFC0, 0x4600, "not.b", EaSet::DATA_ALT, N, Op::Not(Sz::B)),
    p(
        0xF1C0,
        0xC040,
        "and.w",
        EaSet::DATA,
        N,
        Op::Logic(Logic::And, Sz::W),
    ),
    p(
        0xF1C0,
        0xC140,
        "and.w",
        EaSet::MEMORY_ALT,
        N,
        Op::LogicMem(Logic::And, Sz::W),
    ),
    p(
        0xF1C0,
        0x8040,
        "or.w",
        EaSet::DATA,
        N,
        Op::Logic(Logic::Or, Sz::W),
    ),
    p(
        0xF1C0,
        0x8140,
        "or.w",
        EaSet::MEMORY_ALT,
        N,
        Op::LogicMem(Logic::Or, Sz::W),
    ),
    p(
        0xF1C0,
        0xB140,
        "eor.w",
        EaSet::DATA_ALT,
        N,
        Op::LogicMem(Logic::Eor, Sz::W),
    ),
    p(
        0xFFC0,
        0x0240,
        "andi.w",
        EaSet::DATA_ALT,
        N,
        Op::LogicI(Logic::And, Sz::W),
    ),
    p(
        0xFFC0,
        0x0040,
        "ori.w",
        EaSet::DATA_ALT,
        N,
        Op::LogicI(Logic::Or, Sz::W),
    ),
    p(
        0xFFC0,
        0x0A40,
        "eori.w",
        EaSet::DATA_ALT,
        N,
        Op::LogicI(Logic::Eor, Sz::W),
    ),
    p(0xFFC0, 0x4640, "not.w", EaSet::DATA_ALT, N, Op::Not(Sz::W)),
    p(
        0xF1C0,
        0xC080,
        "and.l",
        EaSet::DATA,
        N,
        Op::Logic(Logic::And, Sz::L),
    ),
    p(
        0xF1C0,
        0xC180,
        "and.l",
        EaSet::MEMORY_ALT,
        N,
        Op::LogicMem(Logic::And, Sz::L),
    ),
    p(
        0xF1C0,
        0x8080,
        "or.l",
        EaSet::DATA,
        N,
        Op::Logic(Logic::Or, Sz::L),
    ),
    p(
        0xF1C0,
        0x8180,
        "or.l",
        EaSet::MEMORY_ALT,
        N,
        Op::LogicMem(Logic::Or, Sz::L),
    ),
    p(
        0xF1C0,
        0xB180,
        "eor.l",
        EaSet::DATA_ALT,
        N,
        Op::LogicMem(Logic::Eor, Sz::L),
    ),
    p(
        0xFFC0,
        0x0280,
        "andi.l",
        EaSet::DATA_ALT,
        N,
        Op::LogicI(Logic::And, Sz::L),
    ),
    p(
        0xFFC0,
        0x0080,
        "ori.l",
        EaSet::DATA_ALT,
        N,
        Op::LogicI(Logic::Or, Sz::L),
    ),
    p(
        0xFFC0,
        0x0A80,
        "eori.l",
        EaSet::DATA_ALT,
        N,
        Op::LogicI(Logic::Eor, Sz::L),
    ),
    p(0xFFC0, 0x4680, "not.l", EaSet::DATA_ALT, N, Op::Not(Sz::L)),
    p(0xF0D8, 0xE000, "as.b", N, N, Op::Shift(Shift::As, Sz::B)),
    p(0xF0D8, 0xE040, "as.w", N, N, Op::Shift(Shift::As, Sz::W)),
    p(0xF0D8, 0xE080, "as.l", N, N, Op::Shift(Shift::As, Sz::L)),
    p(
        0xFEC0,
        0xE0C0,
        "as.w",
        EaSet::MEMORY_ALT,
        N,
        Op::ShiftMem(Shift::As),
    ),
    p(0xF0D8, 0xE008, "ls.b", N, N, Op::Shift(Shift::Ls, Sz::B)),
    p(0xF0D8, 0xE048, "ls.w", N, N, Op::Shift(Shift::Ls, Sz::W)),
    p(0xF0D8, 0xE088, "ls.l", N, N, Op::Shift(Shift::Ls, Sz::L)),
    p(
        0xFEC0,
        0xE2C0,
        "ls.w",
        EaSet::MEMORY_ALT,
        N,
        Op::ShiftMem(Shift::Ls),
    ),
    p(0xF0D8, 0xE010, "rox.b", N, N, Op::Shift(Shift::Rox, Sz::B)),
    p(0xF0D8, 0xE050, "rox.w", N, N, Op::Shift(Shift::Rox, Sz::W)),
    p(0xF0D8, 0xE090, "rox.l", N, N, Op::Shift(Shift::Rox, Sz::L)),
    p(
        0xFEC0,
        0xE4C0,
        "rox.w",
        EaSet::MEMORY_ALT,
        N,
        Op::ShiftMem(Shift::Rox),
    ),
    p(0xF0D8, 0xE018, "ro.b", N, N, Op::Shift(Shift::Ro, Sz::B)),
    p(0xF0D8, 0xE058, "ro.w", N, N, Op::Shift(Shift::Ro, Sz::W)),
    p(0xF0D8, 0xE098, "ro.l", N, N, Op::Shift(Shift::Ro, Sz::L)),
    p(
        0xFEC0,
        0xE6C0,
        "ro.w",
        EaSet::MEMORY_ALT,
        N,
        Op::ShiftMem(Shift::Ro),
    ),
    p(0xF000, 0x6000, "bcc", N, N, Op::Bcc),
    p(0xF0F8, 0x50C8, "dbcc", N, N, Op::Dbcc),
    p(0xF0C0, 0x50C0, "scc", EaSet::DATA_ALT, N, Op::Scc),
    p(0xFFC0, 0x4EC0, "jmp", EaSet::CONTROL, N, Op::Jmp),
    p(0xFFC0, 0x4E80, "jsr", EaSet::CONTROL, N, Op::Jsr),
    p(0xFFFF, 0x4E75, "rts", N, N, Op::Rts),
    p(0xFFFF, 0x4E77, "rtr", N, N, Op::Rtr),
    p(0xFFFF, 0x4E73, "rte", N, N, Op::Rte),
    p(0xFFF8, 0x4E50, "link", N, N, Op::Link),
    p(0xFFF8, 0x4E58, "unlk", N, N, Op::Unlk),
    p(0xFFFF, 0x003C, "ori", N, N, Op::LogicSr(Logic::Or, false)),
    p(0xFFFF, 0x007C, "ori", N, N, Op::LogicSr(Logic::Or, true)),
    p(0xFFFF, 0x023C, "andi", N, N, Op::LogicSr(Logic::And, false)),
    p(0xFFFF, 0x027C, "andi", N, N, Op::LogicSr(Logic::And, true)),
    p(0xFFFF, 0x0A3C, "eori", N, N, Op::LogicSr(Logic::Eor, false)),
    p(0xFFFF, 0x0A7C, "eori", N, N, Op::LogicSr(Logic::Eor, true)),
    p(0xFFC0, 0x44C0, "move", EaSet::DATA, N, Op::MoveToSr(false)),
    p(0xFFC0, 0x46C0, "move", EaSet::DATA, N, Op::MoveToSr(true)),
    p(0xFFC0, 0x40C0, "move", EaSet::DATA_ALT, N, Op::MoveFromSr),
    p(0xFFF0, 0x4E60, "move", N, N, Op::MoveUsp),
    p(0xFFFF, 0x4E70, "reset", N, N, Op::Reset),
    p(
        0xFFC0,
        0x4880,
        "movem.w",
        EaSet(EaSet::CONTROL_ALT.0 | EaSet::PREDEC),
        N,
        Op::MovemToMem(Sz::W),
    ),
    p(
        0xFFC0,
        0x48C0,
        "movem.l",
        EaSet(EaSet::CONTROL_ALT.0 | EaSet::PREDEC),
        N,
        Op::MovemToMem(Sz::L),
    ),
    p(
        0xFFC0,
        0x4C80,
        "movem.w",
        EaSet(EaSet::CONTROL.0 | EaSet::POSTINC),
        N,
        Op::MovemToReg(Sz::W),
    ),
    p(
        0xFFC0,
        0x4CC0,
        "movem.l",
        EaSet(EaSet::CONTROL.0 | EaSet::POSTINC),
        N,
        Op::MovemToReg(Sz::L),
    ),
    p(0xF1F8, 0x0108, "movep.w", N, N, Op::Movep),
    p(0xF1F8, 0x0148, "movep.l", N, N, Op::Movep),
    p(0xF1F8, 0x0188, "movep.w", N, N, Op::Movep),
    p(0xF1F8, 0x01C8, "movep.l", N, N, Op::Movep),
    p(0xF1C0, 0x0100, "btst", EaSet::DATA, N, Op::Bit(false)),
    p(0xF1C0, 0x0140, "bchg", EaSet::DATA_ALT, N, Op::Bit(false)),
    p(0xF1C0, 0x0180, "bclr", EaSet::DATA_ALT, N, Op::Bit(false)),
    p(0xF1C0, 0x01C0, "bset", EaSet::DATA_ALT, N, Op::Bit(false)),
    p(
        0xFFC0,
        0x0800,
        "btst",
        EaSet(EaSet::DATA.0 & !EaSet::IMM),
        N,
        Op::Bit(true),
    ),
    p(0xFFC0, 0x0840, "bchg", EaSet::DATA_ALT, N, Op::Bit(true)),
    p(0xFFC0, 0x0880, "bclr", EaSet::DATA_ALT, N, Op::Bit(true)),
    p(0xFFC0, 0x08C0, "bset", EaSet::DATA_ALT, N, Op::Bit(true)),
    p(0xFFC0, 0x4AC0, "tas", EaSet::DATA_ALT, N, Op::Tas),
    p(0xF1C0, 0xC0C0, "mulu", EaSet::DATA, N, Op::Mul(false)),
    p(0xF1C0, 0xC1C0, "muls", EaSet::DATA, N, Op::Mul(true)),
    p(0xF1C0, 0x80C0, "divu", EaSet::DATA, N, Op::Div(false)),
    p(0xF1C0, 0x81C0, "divs", EaSet::DATA, N, Op::Div(true)),
    p(0xF1F0, 0xC100, "abcd", N, N, Op::Bcd(true)),
    p(0xF1F0, 0x8100, "sbcd", N, N, Op::Bcd(false)),
    p(0xFFC0, 0x4800, "nbcd", EaSet::DATA_ALT, N, Op::Nbcd),
    p(0xF1C0, 0x4180, "chk", EaSet::DATA, N, Op::Chk),
    p(0xFFF0, 0x4E40, "trap", N, N, Op::Trap),
    p(0xFFFF, 0x4E76, "trapv", N, N, Op::Trapv),
    p(0xFFFF, 0x4E72, "stop", N, N, Op::Stop),
    p(0xF1C0, 0xB0C0, "cmpa.w", EaSet::ALL, N, Op::Cmpa(Sz::W)),
    p(0xF1C0, 0xB1C0, "cmpa.l", EaSet::ALL, N, Op::Cmpa(Sz::L)),
];

impl OpPattern {
    /// Whether `word` is this form, with legal effective-address fields.
    pub const fn matches(&self, word: u16) -> bool {
        if word & self.mask != self.bits {
            return false;
        }
        if self.ea.0 != N.0 && !self.ea.contains(ea_mode((word >> 3) & 7, word & 7)) {
            return false;
        }
        if self.ea2.0 != N.0 && !self.ea2.contains(ea_mode((word >> 6) & 7, (word >> 9) & 7)) {
            return false;
        }
        true
    }
}

/// The pattern `word` decodes to, if any.
pub fn find(word: u16) -> Option<&'static OpPattern> {
    OPCODES.iter().find(|p| p.matches(word))
}

/// What `word` decodes to.
#[cfg(test)]
pub(crate) fn decode(word: u16) -> Op {
    row_op(DECODE[word as usize] as usize >> 3)
}

/// How the dispatch specialises a handler on the operand fields of its opcode (the low 3 bits of a `DECODE` entry): the
/// handler then knows where its operand is when it is compiled (added to rc-m68k 0.4.2). An instruction specialised on
/// its effective address (bits 5-0) has one of the first eight classes; MOVE has its source's, plus `DST_MEM` in the rows
/// of the MOVEs to memory.
pub(crate) mod class {
    /// The effective address is a data register.
    pub(crate) const DN: u8 = 0;
    /// An address register.
    pub(crate) const AN: u8 = 1;
    /// An immediate operand.
    pub(crate) const IMM: u8 = 2;
    /// Classes 3 to 6: the memory modes of `OWN`.
    pub(crate) const FIRST_OWN: u8 = 3;
    /// Another memory mode: the handler reads which from the opcode.
    pub(crate) const MEM: u8 = 7;

    /// The memory modes with a class of their own, the most frequent in the 68000 chess programs (mode, register; 8
    /// for any register): `(An)`, `(An)+`, `(d16,An)`, `(d8,An,Xn)`.
    pub(crate) const OWN: [(u16, u16); 4] = [(2, 8), (3, 8), (5, 8), (6, 8)];

    /// The mode (and register) of class `c` (one of `OWN`'s) for register field `reg`.
    #[inline(always)]
    pub(crate) const fn mode_of(c: u8, reg: u16) -> (u16, u16) {
        let (mode, r) = OWN[(c - FIRST_OWN) as usize];
        (mode, if r == 8 { reg } else { r })
    }
    /// Not specialised: the handler reads every mode from the opcode.
    pub(crate) const ANY: u8 = 8;
    /// MOVE, added to its source's class: the destination (bits 11-6) is in memory, not a data register.
    pub(crate) const DST_MEM: u8 = 16;

    /// Bcc's classes: BRA, BSR or a conditional branch, plus `WORD_DISPLACEMENT` for a displacement in the next word;
    /// the handler of a conditional branch has its condition in the bits from `CONDITION_SHIFT` up.
    pub(crate) const BRA: u8 = 0;
    pub(crate) const BSR: u8 = 1;
    pub(crate) const BCC: u8 = 2;
    pub(crate) const WORD_DISPLACEMENT: u8 = 4;
    pub(crate) const CONDITION_SHIFT: u8 = 4;

    /// DBcc's classes: DBF (DBRA), whose condition never holds, or another condition.
    pub(crate) const DBF: u8 = 0;
    pub(crate) const DBCC: u8 = 1;
}

/// How an operation is specialised: not at all, on its effective address (bits 5-0) in the eight classes, on it in the
/// classes `DN`, `AN`, `IMM` and `MEM` only (the rarer operations: less code), as a branch, as DBcc.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spec {
    None,
    Source,
    Coarse,
    Branch,
    Dbcc,
}

/// The specialisation of pattern `p`'s handlers: the eight classes for what the 68000 chess programs run most (their
/// histograms of executed instructions), four for the rest.
const fn spec(p: &OpPattern) -> Spec {
    match p.op {
        Op::Bcc => Spec::Branch,
        Op::Dbcc => Spec::Dbcc,
        // BCHG, BCLR, BSET (BTST is bits 7-6 clear), and the operations on longs (MOVE, MOVEA, ADDQ, SUBQ, CMPA apart).
        Op::Bit(_) if p.bits & 0xC0 != 0 => Spec::Coarse,
        Op::Clr(Sz::L)
        | Op::Tst(Sz::L)
        | Op::Arith(_, Sz::L)
        | Op::ArithMem(_, Sz::L)
        | Op::ArithA(_, Sz::L)
        | Op::Cmp(Sz::L)
        | Op::Logic(_, Sz::L) => Spec::Coarse,
        Op::Move(_)
        | Op::Movea(_)
        | Op::Lea
        | Op::Clr(_)
        | Op::Tst(_)
        | Op::Arith(..)
        | Op::ArithMem(..)
        | Op::ArithA(..)
        | Op::ArithQ(..)
        | Op::Cmp(_)
        | Op::Cmpa(_)
        | Op::Logic(..)
        | Op::Bit(_) => Spec::Source,
        Op::ArithI(..)
        | Op::Cmpi(_)
        | Op::Neg(_)
        | Op::Negx(_)
        | Op::LogicMem(..)
        | Op::LogicI(..)
        | Op::Not(_)
        | Op::Scc
        | Op::Mul(_)
        | Op::Div(_) => Spec::Coarse,
        _ => Spec::None,
    }
}

/// The class of an effective-address field.
const fn field_class(mode: u16, reg: u16) -> u8 {
    match (mode, reg) {
        (0, _) => class::DN,
        (1, _) => class::AN,
        (7, 4) => class::IMM,
        _ => {
            let mut k = 0;
            while k < class::OWN.len() {
                let (m, r) = class::OWN[k];
                if m == mode && (r == 8 || r == reg) {
                    return class::FIRST_OWN + k as u8;
                }
                k += 1;
            }
            class::MEM
        }
    }
}

/// The `EaSet` bit of mode `mode` (register `reg` for mode 7).
const fn mode_bit(mode: u16, reg: u16) -> u16 {
    match ea_mode(mode, reg) {
        Some(bit) => bit,
        None => 0,
    }
}

/// The modes of class `c` (one of the first eight).
const fn class_modes(c: u8) -> u16 {
    match c {
        class::DN => EaSet::DN,
        class::AN => EaSet::AN,
        class::IMM => EaSet::IMM,
        class::MEM => {
            let mut modes = MEMORY_MODES;
            let mut k = 0;
            while k < class::OWN.len() {
                let (m, r) = class::OWN[k];
                modes &= !mode_bit(m, if r == 8 { 0 } else { r });
                k += 1;
            }
            modes
        }
        _ => {
            let (m, r) = class::OWN[(c - class::FIRST_OWN) as usize];
            mode_bit(m, if r == 8 { 0 } else { r })
        }
    }
}

/// The memory modes.
const MEMORY_MODES: u16 = EaSet::ALL.0 & !EaSet::DN & !EaSet::AN & !EaSet::IMM;

/// The indices of the MOVE patterns (byte, word, long), each with a second row for its moves to memory.
const MOVES: [usize; 3] = {
    let mut moves = [0; 3];
    let (mut i, mut k) = (0, 0);
    while i < PATTERNS.len() {
        if matches!(PATTERNS[i].op, Op::Move(_)) {
            moves[k] = i;
            k += 1;
        }
        i += 1;
    }
    assert!(k == 3);
    moves
};

/// The index of the Bcc pattern.
const BCC: usize = {
    let mut i = 0;
    while !matches!(PATTERNS[i].op, Op::Bcc) {
        i += 1;
    }
    i
};

/// The rows past the patterns': row `i + 1` is pattern `i`; row `MOVE_TO_MEMORY + k` is MOVE pattern `MOVES[k]` with a
/// destination in memory; row `CONDITIONAL + cc - 2` the conditional branches on condition `cc` (2-15), whose handlers
/// know their condition (the Bcc row keeps BRA and BSR); row 0 and the rows past these are illegal.
const MOVE_TO_MEMORY: usize = PATTERNS.len() + 1;
const CONDITIONAL: usize = MOVE_TO_MEMORY + MOVES.len();
const ROWS: usize = CONDITIONAL + 14;

/// The pattern of dispatch row `row`, if any.
const fn row_pattern(row: usize) -> Option<&'static OpPattern> {
    if row == 0 {
        None
    } else if row <= PATTERNS.len() {
        Some(&PATTERNS[row - 1])
    } else if row < CONDITIONAL {
        Some(&PATTERNS[MOVES[row - MOVE_TO_MEMORY]])
    } else if row < ROWS {
        Some(&PATTERNS[BCC])
    } else {
        None
    }
}

/// The operation of dispatch row `row`.
pub(crate) const fn row_op(row: usize) -> Op {
    match row_pattern(row) {
        Some(p) => p.op,
        None => Op::Illegal,
    }
}

/// Whether a word of row `row` (pattern `p`) can have class `c` (one of the first eight).
const fn class_occurs(row: usize, p: &OpPattern, c: u8) -> bool {
    match spec(p) {
        Spec::None => return false,
        Spec::Branch if row >= CONDITIONAL => return c & !class::WORD_DISPLACEMENT == class::BCC,
        Spec::Branch => return c & !class::WORD_DISPLACEMENT <= class::BSR,
        Spec::Dbcc => return c < 2,
        Spec::Coarse => {
            return match c {
                class::DN | class::AN | class::IMM => p.ea.0 & class_modes(c) != 0,
                class::MEM => p.ea.0 & MEMORY_MODES != 0,
                _ => false,
            };
        }
        Spec::Source => {}
    }
    if c >= 8 || p.ea.0 & class_modes(c) == 0 {
        return false;
    }
    if !matches!(p.op, Op::Move(_)) {
        return true;
    }
    if row >= MOVE_TO_MEMORY {
        p.ea2.0 & MEMORY_MODES != 0
    } else {
        p.ea2.0 & EaSet::DN != 0
    }
}

/// The class the handler of row `row` and class `c` is built for: `c` where it occurs (with `DST_MEM` in a row of MOVEs
/// to memory), `ANY` for a row that is not specialised, and for a class that cannot occur one that can (never
/// dispatched to: it only saves a handler).
pub(crate) const fn row_class(row: usize, c: u8) -> u8 {
    let Some(p) = row_pattern(row) else {
        return class::ANY;
    };
    if matches!(spec(p), Spec::None) {
        return class::ANY;
    }
    // The bits above the field's class: MOVE's destination in memory, a conditional branch's condition.
    let destination = if row >= CONDITIONAL {
        ((row - CONDITIONAL + 2) as u8) << class::CONDITION_SHIFT
    } else if row >= MOVE_TO_MEMORY {
        class::DST_MEM
    } else {
        0
    };
    if class_occurs(row, p, c) {
        return c | destination;
    }
    let mut k = 0;
    while k < 8 {
        if class_occurs(row, p, k) {
            return k | destination;
        }
        k += 1;
    }
    class::ANY
}

/// The dispatch entry of `word`, a word of pattern `i`: its row times 8 plus its class.
const fn entry(i: usize, word: u16) -> u16 {
    let p = &PATTERNS[i];
    let mut row = i + 1;
    if matches!(p.op, Op::Move(_)) && (word >> 6) & 7 != 0 {
        let mut k = 0;
        while MOVES[k] != i {
            k += 1;
        }
        row = MOVE_TO_MEMORY + k;
    }
    let cc = ((word >> 8) & 0xF) as usize;
    if matches!(p.op, Op::Bcc) && cc >= 2 {
        row = CONDITIONAL + cc - 2;
    }
    let class = match spec(p) {
        Spec::None => 0,
        Spec::Source => field_class((word >> 3) & 7, word & 7),
        Spec::Coarse => match field_class((word >> 3) & 7, word & 7) {
            class::DN => class::DN,
            class::AN => class::AN,
            class::IMM => class::IMM,
            _ => class::MEM,
        },
        Spec::Branch => {
            let kind = match (word >> 8) & 0xF {
                0 => class::BRA,
                1 => class::BSR,
                _ => class::BCC,
            };
            let displacement = if word & 0xFF == 0 {
                class::WORD_DISPLACEMENT
            } else {
                0
            };
            kind | displacement
        }
        Spec::Dbcc => {
            if (word >> 8) & 0xF == 1 {
                class::DBF
            } else {
                class::DBCC
            }
        }
    };
    (row as u16) << 3 | class as u16
}

/// The dispatch entry of every opcode word (`entry`; 0 for none), built when the crate is compiled (modified from
/// rc-m68k 0.4.2, which built a table of `Op` at the first instruction). Each pattern in order fills the words its
/// fixed bits allow and its modes accept, where no earlier one did: the first match, as `find`.
pub(crate) static DECODE: [u16; 0x10000] = {
    let mut table = [0u16; 0x10000];
    let mut filled = [false; 0x10000];
    let mut i = 0;
    while i < PATTERNS.len() {
        let pattern = &PATTERNS[i];
        let free = !pattern.mask;
        // Every subset of the free bits, from all of them down to none.
        let mut sub = free;
        loop {
            let word = pattern.bits | sub;
            if !filled[word as usize] && pattern.matches(word) {
                table[word as usize] = entry(i, word);
                filled[word as usize] = true;
            }
            if sub == 0 {
                break;
            }
            sub = (sub - 1) & free;
        }
        i += 1;
    }
    table
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[test]
    fn the_decode_table_is_the_first_match() {
        for w in 0..=u16::MAX {
            assert_eq!(decode(w), find(w).map_or(Op::Illegal, |p| p.op), "{w:04X}");
        }
    }

    #[test]
    fn every_word_goes_to_a_handler_built_for_its_class() {
        for w in 0..=u16::MAX {
            let e = DECODE[w as usize];
            let (row, c) = ((e >> 3) as usize, (e & 7) as u8);
            let built = row_class(row, c);
            let to_memory = matches!(row_op(row), Op::Move(_)) && (w >> 6) & 7 != 0;
            let cc = ((w >> 8) & 0xF) as u8;
            let conditional = matches!(row_op(row), Op::Bcc) && cc >= 2;
            let class = if to_memory {
                c | class::DST_MEM
            } else if conditional {
                c | cc << class::CONDITION_SHIFT
            } else {
                c
            };
            assert!(
                built == class || built == class::ANY,
                "{w:04X}: class {class}, handler {built}"
            );
            if built == class::ANY {
                let pattern = find(w);
                assert!(pattern.is_none_or(|p| spec(p) == Spec::None), "{w:04X}");
            }
        }
    }

    #[test]
    fn opcode_patterns_never_overlap() {
        for w in 0..=u16::MAX {
            let hits: Vec<_> = OPCODES
                .iter()
                .filter(|p| p.matches(w))
                .map(|p| p.mnemonic)
                .collect();
            assert!(hits.len() <= 1, "{w:04X} matches {hits:?}");
        }
    }
}
