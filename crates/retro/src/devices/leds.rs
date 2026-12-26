//! The LEDs of a matrix (or the segments of a display) that a program drives a few rows at a time,
//! as MAME's PWM display models them (`src/devices/video/pwm.cpp`, BSD-3-Clause, copyright hap):
//! the time each LED is lit is counted, and a look reads the share of its time each one was on, so
//! a multiplexed or flashing LED reads as lit and a glimpse between two writes does not.
//!
//! How long an LED must be on to read as lit is the machine's: it depends on how many rows share
//! the time, and on what flashes.

use shakmaty::{Bitboard, File, Rank, Square};

/// `N` LEDs in rows of `columns`; rows and columns chosen by bit masks.
#[derive(Clone, Debug)]
pub(crate) struct LedMatrix<const N: usize> {
    /// LEDs in a row.
    width: u32,
    /// The rows driven, and the columns lit in them.
    rows: u32,
    columns: u32,
    /// The cycle the on-times were last brought up to.
    since: u64,
    /// When the last look was.
    looked: u64,
    /// Cycles each LED was on since the last look: row × `width` + column.
    on: [u32; N],
}

impl<const N: usize> LedMatrix<N> {
    /// All LEDs off, in rows of `width`.
    pub(crate) fn new(width: u32) -> Self {
        LedMatrix {
            width,
            rows: 0,
            columns: 0,
            since: 0,
            looked: 0,
            on: [0; N],
        }
    }

    /// Adds the time since the last change to the LEDs that were on.
    #[inline]
    fn settle(&mut self, now: u64) {
        let elapsed = u32::try_from(now.saturating_sub(self.since)).unwrap_or(u32::MAX);
        self.since = now;
        if self.rows == 0 || self.columns == 0 || elapsed == 0 {
            return;
        }
        // Zbb CTZ on the P4. Only visit driven rows and lit columns.
        let mut rows = self.rows;
        while rows != 0 {
            let base = rows.trailing_zeros() * self.width;
            rows &= rows - 1;
            let mut columns = self.columns;
            while columns != 0 {
                let at = base + columns.trailing_zeros();
                if let Some(t) = self.on.get_mut(at as usize) {
                    *t = t.saturating_add(elapsed);
                }
                columns &= columns - 1;
            }
        }
    }

    /// From cycle `now`, the rows `rows` (bit n for row n) drive the columns `columns`.
    #[inline]
    pub(crate) fn drive(&mut self, now: u64, rows: u32, columns: u32) {
        if rows != self.rows || columns != self.columns {
            self.settle(now);
            self.rows = rows;
            self.columns = columns;
        }
    }

    /// The share of the time since the last look each LED was on, at cycle `now`.
    pub(crate) fn look(&mut self, now: u64) -> Duty<N> {
        self.settle(now);
        let span = now.saturating_sub(self.looked).max(1) as f32;
        self.looked = now;
        let on = std::mem::replace(&mut self.on, [0; N]);
        Duty {
            width: self.width as usize,
            share: on.map(|t| t as f32 / span),
        }
    }
}

/// The LEDs over a look: the share of the time each was on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duty<const N: usize> {
    width: usize,
    share: [f32; N],
}

impl<const N: usize> Duty<N> {
    /// The share of the look the LED of `row` and `column` was on.
    pub fn duty(&self, row: usize, column: usize) -> f32 {
        let at = row * self.width + column;
        self.share.get(at).copied().unwrap_or(0.0)
    }

    /// Whether the LED of `row` and `column` was on for more than `least` of the look.
    pub fn lit(&self, row: usize, column: usize, least: f32) -> bool {
        self.duty(row, column) > least
    }

    /// The first eight columns of `row` on for more than `least` of the look: bit n for
    /// column n (a digit's segments, on most machines).
    pub fn row(&self, row: usize, least: f32) -> u8 {
        eight(|column| column < self.width && self.lit(row, column, least))
    }

    /// The first sixteen columns of `row` on for more than `least` of the look.
    pub fn wide_row(&self, row: usize, least: f32) -> u16 {
        (0..16)
            .filter(|&column| column < self.width && self.lit(row, column, least))
            .fold(0, |bits, column| bits | 1 << column)
    }

    /// The segments lit on each of the first `D` rows of a display (bit n for column n): those on
    /// for at least a third of the time of the brightest one, whatever share of the time the
    /// multiplexing leaves a digit.
    pub(crate) fn brightest<const D: usize>(&self) -> [u8; D] {
        let brightest = (0..D)
            .flat_map(|row| (0..8).map(move |column| self.duty(row, column)))
            .fold(0.0, f32::max);
        if brightest <= 0.0 {
            return [0; D];
        }
        std::array::from_fn(|row| eight(|column| self.duty(row, column) * 3.0 >= brightest))
    }
}

/// Eight LEDs as a byte: bit n if `lit` says so of the LED n.
pub(crate) fn eight(lit: impl Fn(usize) -> bool) -> u8 {
    (0..8).fold(0, |bits, n| bits | u8::from(lit(n)) << n)
}

/// The squares lit on a board with an LED for each, `lit` asked for a file and a rank (0 to 7).
pub(crate) fn squares(lit: impl Fn(usize, usize) -> bool) -> Bitboard {
    Square::ALL
        .into_iter()
        .filter(|&square| lit(usize::from(square.file()), usize::from(square.rank())))
        .collect()
}

/// The square shown by the LEDs beside and below a board, where the one file lit and the one rank
/// lit meet (bit 0 for the a-file, for the first rank); `None` if there are none or several.
pub(crate) fn crossing(files: u8, ranks: u8) -> Option<Square> {
    (files.is_power_of_two() && ranks.is_power_of_two()).then(|| {
        Square::from_coords(
            File::new(files.trailing_zeros()),
            Rank::new(ranks.trailing_zeros()),
        )
    })
}

/// As [`crossing`], from the shares of a look the LEDs of the files and of the ranks were on: those
/// on for at least a third of the time of the brightest one are lit.
pub(crate) fn brightest_crossing(files: [f32; 8], ranks: [f32; 8]) -> Option<Square> {
    let brightest = files.into_iter().chain(ranks).fold(0.0, f32::max);
    if brightest <= 0.0 {
        return None;
    }
    let lit = |line: [f32; 8]| eight(|n| line[n] * 3.0 >= brightest);
    crossing(lit(files), lit(ranks))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_multiplexed_led_reads_the_share_of_its_row() {
        let mut leds = LedMatrix::<16>::new(8);
        // Row 0 a quarter of the time, row 1 the rest; column 2 lit on both, column 7 on row 1.
        for start in (0..400).step_by(100) {
            leds.drive(start, 1, 0x04);
            leds.drive(start + 25, 2, 0x84);
        }
        let duty = leds.look(400);
        assert_eq!(duty.duty(0, 2), 0.25);
        assert_eq!(duty.duty(1, 2), 0.75);
        assert_eq!(duty.duty(0, 7), 0.0);
        assert!(duty.lit(1, 7, 0.7));
        assert!(!duty.lit(1, 7, 0.75));
        assert_eq!(duty.row(1, 0.5), 0x84);
    }

    #[test]
    fn a_look_starts_where_the_last_one_ended() {
        let mut leds = LedMatrix::<8>::new(8);
        leds.drive(0, 1, 1);
        assert_eq!(leds.look(50).duty(0, 0), 1.0);
        leds.drive(75, 1, 0);
        assert_eq!(leds.look(150).duty(0, 0), 0.25);
        assert_eq!(leds.look(150).duty(0, 0), 0.0);
    }

    #[test]
    fn an_led_beyond_the_matrix_is_dark() {
        let mut leds = LedMatrix::<8>::new(4);
        leds.drive(0, 0xffff_ffff, 0xf);
        let duty = leds.look(10);
        assert_eq!(duty.duty(1, 3), 1.0);
        assert_eq!(duty.duty(2, 0), 0.0);
    }

    #[test]
    fn a_look_after_a_long_rest_does_not_wrap() {
        let mut leds = LedMatrix::<1>::new(1);
        leds.drive(0, 1, 1);
        assert!(leds.look((1 << 32) + 1).lit(0, 0, 0.9));
    }

    #[test]
    fn a_dim_digit_reads_as_a_bright_one() {
        let mut leds = LedMatrix::<16>::new(8);
        leds.drive(0, 1, 0x06);
        leds.drive(10, 2, 0x5b);
        leds.drive(15, 2, 0xff);
        leds.drive(16, 0, 0);
        let duty = leds.look(1000);
        assert_eq!(duty.brightest(), [0x06, 0x5b]);
        assert_eq!(leds.look(2000).brightest(), [0, 0]);
    }

    #[test]
    fn squares_are_read_by_file_and_rank() {
        assert_eq!(
            squares(|file, rank| file == 4 && rank >= 6),
            Bitboard::from(Square::E7) | Bitboard::from(Square::E8)
        );
        assert_eq!(crossing(1 << 4, 1 << 3), Some(Square::E4));
        assert_eq!(crossing(0, 1), None);
        assert_eq!(crossing(3, 1), None);
        let (mut files, ranks) = ([0.0; 8], [0.0, 0.02, 0.0, 0.05, 0.01, 0.0, 0.0, 0.0]);
        assert_eq!(brightest_crossing(files, [0.0; 8]), None);
        files[4] = 0.06;
        assert_eq!(
            brightest_crossing(files, [0.0, 0.0, 0.0, 0.03, 0.01, 0.0, 0.0, 0.0]),
            Some(Square::E4)
        );
        assert_eq!(brightest_crossing(files, ranks), None);
    }
}
