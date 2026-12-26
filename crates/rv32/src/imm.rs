//! The constants that an instruction can hold. Each is checked as it is made: one out of its range
//! is an [`Error`], never another constant.

use crate::Error;

/// A constant as an emitter has it: the 32 bits that a register would hold, signed or not.
pub trait Constant: Copy {
    fn bits(self) -> u32;
}

impl Constant for u32 {
    #[inline]
    fn bits(self) -> u32 {
        self
    }
}

impl Constant for i32 {
    #[inline]
    fn bits(self) -> u32 {
        self.cast_unsigned()
    }
}

/// Twelve bits, which the instruction extends with their sign: -2048 to 2047.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Imm(i32);

impl Imm {
    pub const ZERO: Self = Self(0);

    #[inline]
    pub fn new(value: impl Constant) -> Result<Self, Error> {
        let value = value.bits().cast_signed();
        if Self::holds(value) {
            Ok(Self(value))
        } else {
            Err(Error::Immediate(value))
        }
    }

    /// For constants: one that does not fit does not compile.
    pub const fn constant(value: i32) -> Self {
        assert!(Self::holds(value), "-2048 to 2047");
        Self(value)
    }

    #[inline]
    const fn holds(value: i32) -> bool {
        -2048 <= value && value < 2048
    }

    /// Whether `value` can be one.
    #[inline]
    pub fn fits(value: impl Constant) -> bool {
        Self::holds(value.bits().cast_signed())
    }

    /// The lowest twelve bits of `value`, which with [`Upper::nearest`] make it up.
    #[inline]
    pub(crate) const fn lowest(value: u32) -> Self {
        Self((value << 20).cast_signed() >> 20)
    }

    #[inline]
    pub const fn value(self) -> i32 {
        self.0
    }

    #[inline]
    pub(crate) const fn encode(self) -> u32 {
        self.0.cast_unsigned() << 20
    }

    #[inline]
    pub(crate) const fn encode_store(self) -> u32 {
        let bits = self.0.cast_unsigned();
        (bits & 0xfe0) << 20 | (bits & 31) << 7
    }

    #[inline]
    pub(crate) const fn decode(word: u32) -> Self {
        Self(word.cast_signed() >> 20)
    }

    #[inline]
    pub(crate) const fn decode_store(word: u32) -> Self {
        Self((word.cast_signed() >> 25) << 5 | (word >> 7 & 31).cast_signed())
    }
}

/// The distance of a shift, or the number of a bit: 0 to 31.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Amount(u32);

impl Amount {
    /// The size of half a register.
    pub(crate) const HALF: Self = Self(16);

    #[inline]
    pub const fn new(value: u32) -> Result<Self, Error> {
        if value < 32 {
            Ok(Self(value))
        } else {
            Err(Error::Amount(value))
        }
    }

    #[inline]
    pub const fn value(self) -> u32 {
        self.0
    }

    #[inline]
    pub(crate) const fn decode(word: u32) -> Self {
        Self(word >> 20 & 31)
    }
}

/// The upper twenty bits of a register, with zeros below them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Upper(u32);

impl Upper {
    pub const ZERO: Self = Self(0);

    #[inline]
    pub const fn new(value: u32) -> Result<Self, Error> {
        if value & 0xfff == 0 {
            Ok(Self(value))
        } else {
            Err(Error::Upper(value))
        }
    }

    /// The one from which an [`Imm`] reaches `value`.
    #[inline]
    pub(crate) const fn nearest(value: u32) -> Self {
        Self(value.wrapping_add(2048) & !0xfff)
    }

    #[inline]
    pub const fn value(self) -> u32 {
        self.0
    }

    #[inline]
    pub(crate) const fn decode(word: u32) -> Self {
        Self(word & !0xfff)
    }
}

/// How far a conditional branch goes, in bytes: an even number, 4 KiB either way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BranchOffset(i32);

impl BranchOffset {
    /// To itself: a branch whose destination is still to come.
    pub const ZERO: Self = Self(0);

    #[inline]
    pub const fn new(bytes: i32) -> Result<Self, Error> {
        if bytes & 1 == 0 && -0x1000 <= bytes && bytes < 0x1000 {
            Ok(Self(bytes))
        } else {
            Err(Error::Branch(bytes))
        }
    }

    #[inline]
    pub const fn bytes(self) -> i32 {
        self.0
    }

    #[inline]
    pub(crate) const fn encode(self) -> u32 {
        let bits = self.0.cast_unsigned();
        (bits & 0x1000) << 19 | (bits & 0x7e0) << 20 | (bits & 30) << 7 | (bits & 0x800) >> 4
    }

    #[inline]
    pub(crate) const fn decode(word: u32) -> Self {
        let low = word << 4 & 0x800 | word >> 20 & 0x7e0 | word >> 7 & 30;
        Self((word.cast_signed() >> 31) << 12 | low.cast_signed())
    }
}

/// How far a direct jump goes, in bytes: an even number, 1 MiB either way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct JumpOffset(i32);

impl JumpOffset {
    #[inline]
    pub const fn new(bytes: i32) -> Result<Self, Error> {
        if bytes & 1 == 0 && -0x10_0000 <= bytes && bytes < 0x10_0000 {
            Ok(Self(bytes))
        } else {
            Err(Error::Jump(bytes))
        }
    }

    #[inline]
    pub const fn bytes(self) -> i32 {
        self.0
    }

    #[inline]
    pub(crate) const fn encode(self) -> u32 {
        let bits = self.0.cast_unsigned();
        (bits & 0x10_0000) << 11 | (bits & 0x7fe) << 20 | (bits & 0x800) << 9 | bits & 0xf_f000
    }

    #[inline]
    pub(crate) const fn decode(word: u32) -> Self {
        let low = word & 0xf_f000 | word >> 9 & 0x800 | word >> 20 & 0x7fe;
        Self((word.cast_signed() >> 31) << 20 | low.cast_signed())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_constant_out_of_range_is_an_error() {
        assert_eq!(Imm::new(2047).map(Imm::value), Ok(2047));
        assert_eq!(Imm::new(0xffff_f800u32).map(Imm::value), Ok(-2048));
        for value in [2048, -2049, i32::MIN, i32::MAX] {
            assert_eq!(Imm::new(value), Err(Error::Immediate(value)));
        }
        assert_eq!(Amount::new(31).map(Amount::value), Ok(31));
        assert_eq!(Amount::new(32), Err(Error::Amount(32)));
        assert_eq!(Upper::new(0xffff_f000).map(Upper::value), Ok(0xffff_f000));
        assert_eq!(Upper::new(0x1800), Err(Error::Upper(0x1800)));
    }

    #[test]
    fn a_destination_out_of_reach_is_an_error() {
        for bytes in [-4096, -2, 0, 2, 4094] {
            assert_eq!(BranchOffset::new(bytes).map(BranchOffset::bytes), Ok(bytes));
        }
        for bytes in [-4098, 4096, 1, i32::MIN] {
            assert_eq!(BranchOffset::new(bytes), Err(Error::Branch(bytes)));
        }
        for bytes in [-0x10_0000, 0xf_fffe] {
            assert_eq!(JumpOffset::new(bytes).map(JumpOffset::bytes), Ok(bytes));
        }
        for bytes in [-0x10_0002, 0x10_0000, 3, i32::MAX] {
            assert_eq!(JumpOffset::new(bytes), Err(Error::Jump(bytes)));
        }
    }

    #[test]
    fn two_parts_make_up_any_constant() {
        for value in [
            0,
            1,
            2047,
            2048,
            4095,
            4096,
            0x7fff_ffff,
            0x8000_0000,
            u32::MAX,
        ] {
            let low = Imm::lowest(value).value();
            let high = Upper::nearest(value).value();
            assert_eq!(high.wrapping_add_signed(low), value);
        }
    }
}
