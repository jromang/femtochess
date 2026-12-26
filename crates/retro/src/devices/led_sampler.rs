//! The LEDs of a matrix (or the segments of a display) looked at now and then, at a pace that is
//! not the program's: how often each one was found lit. It costs nothing between two looks, where
//! a [`super::leds::LedMatrix`] counts at each change: for the programs that change their LEDs
//! often and are asked little about them.

use shakmaty::Bitboard;

/// The share of the looks, one in as many, that finds a board's LED lit: eight ranks share the
/// time, and a move's square may flash.
pub(crate) const BOARD_SHARE: u16 = 50;

/// `N` LEDs in rows of `WIDTH`, 16 rows of 32 at most.
#[derive(Clone, Debug)]
pub(crate) struct LedSampler<const WIDTH: usize, const N: usize> {
    /// The looks since the last reading; it stops looking when they no longer fit.
    looks: u16,
    /// The looks that found each LED lit: row × `WIDTH` + column.
    lit: [u16; N],
}

impl<const WIDTH: usize, const N: usize> Default for LedSampler<WIDTH, N> {
    fn default() -> Self {
        LedSampler {
            looks: 0,
            lit: [0; N],
        }
    }
}

impl<const WIDTH: usize, const N: usize> LedSampler<WIDTH, N> {
    /// A look: `rows` (bit n for row n) driven with `columns` (bit n for column n).
    #[inline]
    pub(crate) fn sample(&mut self, rows: u32, columns: u32) {
        let Some(looks) = self.looks.checked_add(1) else {
            return;
        };
        self.looks = looks;
        if columns == 0 {
            return;
        }
        let mut rows = rows;
        while rows != 0 {
            let base = rows.trailing_zeros() as usize * WIDTH;
            rows &= rows - 1;
            let mut columns = columns;
            while columns != 0 {
                let at = base + columns.trailing_zeros() as usize;
                if let Some(count) = self.lit.get_mut(at) {
                    *count += 1;
                }
                columns &= columns - 1;
            }
        }
    }

    /// The LEDs found lit at one look in `share` or more since the last reading (one lit only
    /// while the program goes from a row to the next is not); the counts start again.
    pub(crate) fn take(&mut self, share: u16) -> Lit {
        self.at_least(self.looks / share.max(1))
    }

    /// As [`LedSampler::take`], the LEDs lit at fewer looks than one in `dim` of the brightest
    /// one's left out.
    pub(crate) fn take_bright(&mut self, share: u16, dim: u16) -> Lit {
        let most = self.lit.iter().copied().max().unwrap_or(0);
        self.at_least((self.looks / share.max(1)).max(most.div_ceil(dim.max(1))))
    }

    fn at_least(&mut self, least: u16) -> Lit {
        let mut rows = [0u32; 16];
        for (row, counts) in rows.iter_mut().zip(self.lit.chunks(WIDTH)) {
            for (column, &count) in counts.iter().enumerate() {
                if count >= least.max(1) {
                    *row |= 1 << column;
                }
            }
        }
        *self = LedSampler::default();
        Lit { rows }
    }
}

/// The LEDs lit at a reading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Lit {
    rows: [u32; 16],
}

impl Lit {
    /// The columns lit in `row` (bit n for column n).
    pub(crate) fn row(&self, row: usize) -> u32 {
        self.rows[row & 15]
    }

    /// Whether the LED of `row` and `column` was lit.
    pub(crate) fn on(&self, row: usize, column: usize) -> bool {
        self.row(row) >> (column & 31) & 1 != 0
    }

    /// The squares lit on a board whose rows are its ranks from the first, its columns the files
    /// from a.
    pub(crate) fn squares(&self) -> Bitboard {
        super::leds::squares(|file, rank| self.on(rank, file))
    }
}

#[cfg(test)]
mod tests {
    use shakmaty::Square;

    use super::*;

    #[test]
    fn a_passing_glimmer_is_not_lit() {
        let mut leds = LedSampler::<8, 64>::default();
        for look in 0..100 {
            let glimmer = if look == 0 { 0x81 } else { 0x80 };
            leds.sample(1 << (look % 8), glimmer);
        }
        let lit = leds.take(16);
        assert_eq!(lit.row(0), 0x80);
        assert!(lit.on(7, 7));
        assert!(!lit.on(0, 0));
        assert!(lit.squares().contains(Square::H1));
        assert_eq!(lit.squares().count(), 8);
        assert_eq!(leds.take(16), Lit::default());
    }

    #[test]
    fn an_led_found_once_in_a_few_looks_is_lit() {
        let mut leds = LedSampler::<32, 64>::default();
        leds.sample(2, 1 << 31);
        leds.sample(1, 0);
        assert_eq!(leds.take(50).row(1), 1 << 31);
    }

    #[test]
    fn a_dim_led_is_left_out_beside_a_bright_one() {
        let mut leds = LedSampler::<8, 8>::default();
        for look in 0..100 {
            leds.sample(1, if look < 10 { 3 } else { 1 });
        }
        assert_eq!(leds.clone().take_bright(50, 20).row(0), 3);
        assert_eq!(leds.take_bright(50, 4).row(0), 1);
    }

    #[test]
    fn a_long_rest_keeps_the_shares() {
        let mut leds = LedSampler::<8, 8>::default();
        for look in 0..200_000 {
            leds.sample(1, 1 | u32::from(look % 100 == 0) << 1);
        }
        assert_eq!(leds.take(50).row(0), 1);
    }
}
