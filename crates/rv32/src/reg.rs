//! The registers, and the runs of them that hold a guest's.

/// One of the 32 integer registers.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Reg(u8);

impl Reg {
    /// Reads as zero, and forgets what is written to it.
    pub const ZERO: Self = Self(0);
    /// Where a call leaves its return address.
    pub const RA: Self = Self(1);
    /// The stack pointer.
    pub const SP: Self = Self(2);

    /// Register x`number`, for constants: a number over 31 does not compile there.
    pub const fn new(number: u8) -> Self {
        assert!(number < 32, "RV32 has 32 integer registers");
        Self(number)
    }

    /// The registers of some numbers, for constants.
    pub const fn all<const N: usize>(numbers: [u8; N]) -> [Self; N] {
        let mut registers = [Self::ZERO; N];
        let mut i = 0;
        while i < N {
            registers[i] = Self::new(numbers[i]);
            i += 1;
        }
        registers
    }

    /// The field of an instruction whose lowest bit is `shift`.
    #[inline]
    pub(crate) const fn field(word: u32, shift: u32) -> Self {
        Self((word >> shift).to_le_bytes()[0] & 31)
    }

    /// Its number, as a place in what has one for each register.
    #[inline]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    #[inline]
    pub(crate) const fn number(self) -> u32 {
        self.0 as u32
    }

    /// The register as a member of a set of registers, a bit for each.
    #[inline]
    pub const fn bit(self) -> u32 {
        1 << self.0
    }

    /// One of the eight registers that most compressed instructions can name.
    #[inline]
    pub(crate) const fn is_compact(self) -> bool {
        self.0 & 0x18 == 8
    }
}

impl std::fmt::Debug for Reg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "x{}", self.0)
    }
}

/// Consecutive registers that hold those of a guest, a power of two of them.
#[derive(Clone, Copy, Debug)]
pub struct Bank {
    first: u8,
    count: u8,
}

impl Bank {
    pub const fn new(first: Reg, count: u8) -> Self {
        assert!(
            count.is_power_of_two() && first.0 + count <= 32,
            "a power of two of registers, all of them real"
        );
        Self {
            first: first.0,
            count,
        }
    }

    /// The register of the guest's register `number`. Only the bits that number the bank count, as
    /// in the guest's instructions: a field can be given with what stands above it.
    #[inline]
    pub const fn at(self, number: u32) -> Reg {
        Reg(self.first + (number.to_le_bytes()[0] & (self.count - 1)))
    }

    pub const fn contains(self, reg: Reg) -> bool {
        self.first <= reg.0 && reg.0 < self.first + self.count
    }

    /// The registers with their numbers in the bank, in order.
    pub fn iter(self) -> impl Iterator<Item = (u32, Reg)> {
        (0..u32::from(self.count)).map(move |number| (number, self.at(number)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bank_numbers_its_registers_as_the_guest_does() {
        const BANK: Bank = Bank::new(Reg::new(16), 8);
        assert_eq!(BANK.at(0), Reg::new(16));
        assert_eq!(BANK.at(0x4e77), Reg::new(23));
        assert!(BANK.contains(Reg::new(16)) && BANK.contains(Reg::new(23)));
        assert!(!BANK.contains(Reg::new(15)) && !BANK.contains(Reg::new(24)));
        let all: Vec<_> = BANK.iter().collect();
        assert_eq!((all.len(), all[7]), (8, (7, Reg::new(23))));
    }
}
