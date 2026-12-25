//! The members of the family.

use std::fmt;

/// A member of the family: its instruction set and timing, by MAME's tables.
pub trait Model: Clone + Copy + fmt::Debug + PartialEq + Eq + Default + 'static {
    /// MAME's device.
    const NAME: &'static str;
    /// A CMOS 65C02: its instructions, NOPs for the undefined opcodes, its read-modify-write
    /// cycles, its decimal mode, D cleared by interrupts.
    const CMOS: bool;
    /// RMB, SMB, BBR, BBS.
    const BIT_INSTRUCTIONS: bool;
    /// WAI and STP.
    const WAIT_STOP: bool;
    /// The W65C02S's dummy accesses (an indexed mode's extra cycle reads the last operand byte
    /// again) and its read-modify-write `abs,X` in 6 cycles plus a page crossing.
    const WDC: bool;
    /// The address lines.
    const ADDRESS_MASK: u16;
}

/// MOS Technology's NMOS 6502 (MAME's `m6502`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct M6502;

impl Model for M6502 {
    const NAME: &'static str = "m6502";
    const CMOS: bool = false;
    const BIT_INSTRUCTIONS: bool = false;
    const WAIT_STOP: bool = false;
    const WDC: bool = false;
    const ADDRESS_MASK: u16 = 0xffff;
}

/// The 6504: a 6502 with 13 address lines (and no NMI or SO pin), MAME's `m6504`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct M6504;

impl Model for M6504 {
    const NAME: &'static str = "m6504";
    const CMOS: bool = false;
    const BIT_INSTRUCTIONS: bool = false;
    const WAIT_STOP: bool = false;
    const WDC: bool = false;
    const ADDRESS_MASK: u16 = 0x1fff;
}

/// GTE's G65SC02 (and G65SC102): MAME's `g65sc02`, the `w65c02` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct G65sc02;

impl Model for G65sc02 {
    const NAME: &'static str = "g65sc02";
    const CMOS: bool = true;
    const BIT_INSTRUCTIONS: bool = false;
    const WAIT_STOP: bool = false;
    const WDC: bool = false;
    const ADDRESS_MASK: u16 = 0xffff;
}

/// WDC's W65C02 as MAME has it (`w65c02`): the CMOS instructions without the bit instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct W65c02;

impl Model for W65c02 {
    const NAME: &'static str = "w65c02";
    const CMOS: bool = true;
    const BIT_INSTRUCTIONS: bool = false;
    const WAIT_STOP: bool = false;
    const WDC: bool = false;
    const ADDRESS_MASK: u16 = 0xffff;
}

/// Rockwell's R65C02 (and R65C102, R65C112): MAME's `r65c02`, with the bit instructions and WAI
/// and STP.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct R65c02;

impl Model for R65c02 {
    const NAME: &'static str = "r65c02";
    const CMOS: bool = true;
    const BIT_INSTRUCTIONS: bool = true;
    const WAIT_STOP: bool = true;
    const WDC: bool = false;
    const ADDRESS_MASK: u16 = 0xffff;
}

/// WDC's W65C02S: MAME's `w65c02s`, the R65C02's instructions with WDC's dummy accesses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct W65c02s;

impl Model for W65c02s {
    const NAME: &'static str = "w65c02s";
    const CMOS: bool = true;
    const BIT_INSTRUCTIONS: bool = true;
    const WAIT_STOP: bool = true;
    const WDC: bool = true;
    const ADDRESS_MASK: u16 = 0xffff;
}
