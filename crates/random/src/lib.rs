//! Chance. [`Xorshift64`] and [`Xorshift32`] (Marsaglia, 2003) draw from a seed: the same numbers
//! each time, for the engines' choices, the sounds and the tests. Anyone can tell what they draw
//! next, so what must not be guessed comes from [`secret`] (feature `secret`).
//!
//! The sequences are kept for good: games replayed from a seed, golden files and the tests' cases
//! follow from them.

#[cfg(feature = "secret")]
pub mod secret;

/// The generator of 64 bits (shifts 13, 7, 17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Xorshift64(u64);

impl Xorshift64 {
    /// A sequence for any seed: an even one gives the next odd one's, since from 0 nothing comes
    /// but 0.
    pub const fn new(seed: u64) -> Xorshift64 {
        Xorshift64(seed | 1)
    }

    /// The sequence that goes on after `last`, the number drawn before. Not from 0.
    pub const fn after(last: u64) -> Xorshift64 {
        Xorshift64(last)
    }

    /// The next number, never 0.
    pub const fn draw(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// The number drawn last, or the seed: [`Xorshift64::after`] it, the same sequence goes on.
    pub const fn last(self) -> u64 {
        self.0
    }

    /// The next number's bits 16 to 47: any 32 bits.
    pub const fn draw_u32(&mut self) -> u32 {
        (self.draw() >> 16) as u32
    }
}

/// The generator of 32 bits (shifts 13, 17, 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Xorshift32(u32);

impl Xorshift32 {
    /// The sequence that goes on after `last`, the number drawn before. Not from 0, after which
    /// nothing comes but 0.
    pub const fn after(last: u32) -> Xorshift32 {
        Xorshift32(last)
    }

    /// The next number, never 0.
    pub const fn draw(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sequence_of_64_bits() {
        let mut random = Xorshift64::new(0);
        let drawn = [random.draw(), random.draw(), random.draw()];
        assert_eq!(
            drawn,
            [
                1_082_269_761,
                1_152_992_998_833_853_505,
                11_177_516_664_432_764_457
            ]
        );
        assert_eq!(Xorshift64::after(drawn[0]).draw(), drawn[1]);
        assert_eq!(Xorshift64::new(0).draw_u32(), 1_082_269_761 >> 16);
    }

    /// The first number after the seed of Marsaglia's article.
    #[test]
    fn the_sequence_of_32_bits() {
        assert_eq!(Xorshift32::after(2_463_534_242).draw(), 723_471_715);
        let mut random = Xorshift32::after(1);
        assert_eq!([random.draw(), random.draw()], [270_369, 67_634_689]);
    }
}
