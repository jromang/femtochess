//! A matrix of LEDs a program drives a few rows at a time, as MAME's PWM display models it: the
//! time each LED is lit is counted, and a look reads the share of its time each one was on, so
//! a multiplexed or flashing LED reads as lit and a glimpse between two writes does not.

/// `N` LEDs in rows of `cols`; rows and columns chosen by bit masks.
#[derive(Clone, Debug)]
pub(crate) struct Matrix<const N: usize> {
    cols: u32,
    /// The rows driven, and the columns lit in them.
    rows: u32,
    data: u32,
    /// The cycle the on-times were last brought up to.
    since: u64,
    /// When the last look was.
    looked: u64,
    /// Cycles each LED was on since the last look: row × `cols` + column.
    on: [u32; N],
}

impl<const N: usize> Matrix<N> {
    /// All LEDs off, in rows of `cols`.
    pub(crate) fn new(cols: u32) -> Self {
        Matrix {
            cols,
            rows: 0,
            data: 0,
            since: 0,
            looked: 0,
            on: [0; N],
        }
    }

    /// Adds the time since the last change to the LEDs that were on.
    #[inline]
    fn settle(&mut self, now: u64) {
        let elapsed = now.wrapping_sub(self.since) as u32;
        self.since = now;
        if self.rows == 0 || self.data == 0 || elapsed == 0 {
            return;
        }
        // Bits walked by shifts: the target has no count-trailing-zeros instruction.
        let (mut rows, mut base) = (self.rows, 0u32);
        while rows != 0 {
            if rows & 1 != 0 {
                let (mut data, mut at) = (self.data, base);
                while data != 0 {
                    if data & 1 != 0
                        && let Some(t) = self.on.get_mut(at as usize)
                    {
                        *t = t.saturating_add(elapsed);
                    }
                    data >>= 1;
                    at += 1;
                }
            }
            rows >>= 1;
            base += self.cols;
        }
    }

    /// From cycle `now`, the rows `rows` drive the columns `data`.
    #[inline]
    pub(crate) fn set(&mut self, now: u64, rows: u32, data: u32) {
        if rows != self.rows || data != self.data {
            self.settle(now);
            self.rows = rows;
            self.data = data;
        }
    }

    /// The share of the time since the last look each LED was on, at cycle `now`.
    pub(crate) fn look(&mut self, now: u64) -> Duty<N> {
        self.settle(now);
        let span = now.saturating_sub(self.looked).max(1) as f32;
        self.looked = now;
        let on = std::mem::replace(&mut self.on, [0; N]);
        Duty {
            cols: self.cols,
            share: on.map(|t| t as f32 / span),
        }
    }
}

/// The LEDs over a look: the share of the time each was on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Duty<const N: usize> {
    cols: u32,
    share: [f32; N],
}

impl<const N: usize> Duty<N> {
    /// The share of the look the LED of `row` and `col` was on.
    pub(crate) fn share(&self, row: u32, col: u32) -> f32 {
        self.share
            .get((row * self.cols + col) as usize)
            .copied()
            .unwrap_or(0.0)
    }

    /// Whether the LED of `row` and `col` was on for more than `least` of the look.
    pub(crate) fn lit(&self, row: u32, col: u32, least: f32) -> bool {
        self.share(row, col) > least
    }
}
