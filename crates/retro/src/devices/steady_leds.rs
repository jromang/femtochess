//! LEDs of which some flash: the time each one was on, as a [`super::leds::LedMatrix`] counts it,
//! and which were on from one end of a look to the other. Fidelity's 68000 machines, Novag's
//! Diablo and the Sphinx 40 show a move's squares steadily and flash others at the same share of
//! the time, so that a threshold alone cannot tell them apart; it takes the time of each LED's
//! last gap, which the other machines need not pay for.

/// The time each LED of a multiplexed matrix was on: up to 16 rows (one or more selected at a
/// time) of 8 LEDs, and the segments each row showed last (for 7-segment digits).
#[derive(Clone, Debug)]
#[cfg_attr(any(test, feature = "rv32-bench"), derive(PartialEq, Eq))]
pub(crate) struct SteadyLeds {
    /// Cycles each LED was on since the last look: row × 8 + column.
    on: [u64; 128],
    /// When each LED was last seen on, and since when it has been on without a gap.
    last_on: [u64; 128],
    on_since: [u64; 128],
    /// A gap longer than this (cycles) between two times an LED is on breaks it: longer than
    /// the program's scan of its rows.
    gap: u64,
    /// The segments each row showed the longest at a time since the last look (the others are
    /// passing states, between the program's writes), and for how long.
    pub(crate) digits: [u8; 16],
    held: [u64; 16],
    /// When the on-times were last brought up to date, and the last look.
    since: u64,
    looked: u64,
}

/// An LED on for less than this share of a look is a ghost: the LEDs of the line before shown
/// for a moment on the next, between the program's writes.
const GHOST: f32 = 0.01;

/// What a look at the LEDs saw.
#[derive(Clone, Debug)]
pub(crate) struct Glow {
    /// The share of the look each LED was on (row × 8 + column).
    duty: [f32; 128],
    /// The LEDs on all through the look, without a gap.
    steady: [bool; 128],
}

impl Glow {
    /// The share of the look the LED of `row` and `column` was on.
    pub(crate) fn duty(&self, row: usize, column: usize) -> f32 {
        self.duty[(row * 8 + column) & 127]
    }

    /// Whether the LED of `row` and `column` was on all through the look.
    pub(crate) fn steady(&self, row: usize, column: usize) -> bool {
        self.steady[(row * 8 + column) & 127]
    }
}

impl SteadyLeds {
    /// An LED off for longer than `gap` cycles has gone off.
    pub(crate) fn new(gap: u64) -> Self {
        SteadyLeds {
            on: [0; 128],
            last_on: [0; 128],
            on_since: [0; 128],
            gap,
            digits: [0; 16],
            held: [0; 16],
            since: 0,
            looked: 0,
        }
    }

    /// Adds the time since the last change to the LEDs that were on: `rows` selected (a bit
    /// each), `leds` lit in them, `segments` shown on them; `now` in cycles.
    pub(crate) fn settle(&mut self, now: u64, rows: u16, leds: u8, segments: u8) {
        let since = self.since;
        let elapsed = now.saturating_sub(since);
        self.since = now;
        if elapsed == 0 {
            return;
        }
        let mut rest = rows;
        while rest != 0 {
            let row = rest.trailing_zeros() as usize & 15;
            rest &= rest - 1;
            if elapsed >= self.held[row] {
                self.digits[row] = segments;
                self.held[row] = elapsed;
            }
            if leds == 0 {
                continue;
            }
            for column in 0..8 {
                if leds & (1 << column) != 0 {
                    let i = row * 8 + column;
                    self.on[i] += elapsed;
                    if since.saturating_sub(self.last_on[i]) > self.gap {
                        self.on_since[i] = since;
                    }
                    self.last_on[i] = now;
                }
            }
        }
    }

    /// What the LEDs did since the last look, as of `now`; the next look starts.
    pub(crate) fn look(&mut self, now: u64) -> Glow {
        let start = self.looked;
        let span = now.saturating_sub(start).max(1) as f32;
        self.looked = now;
        self.held = [0; 16];
        let on = std::mem::replace(&mut self.on, [0; 128]);
        let duty = on.map(|t| t as f32 / span);
        let mut steady = [false; 128];
        for (i, s) in steady.iter_mut().enumerate() {
            *s = self.on_since[i] <= start
                && self.last_on[i] > start
                && now.saturating_sub(self.last_on[i]) <= self.gap
                && duty[i] > GHOST;
        }
        Glow { duty, steady }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eight rows scanned, 100 cycles each, from `start` for `scans` scans; row 2 lit as `lit`
    /// says of each scan.
    fn scan(leds: &mut SteadyLeds, start: u64, scans: u64, lit: impl Fn(u64) -> bool) -> u64 {
        let mut now = start;
        for scan in 0..scans {
            for row in 0..8 {
                now += 100;
                let columns = if row == 2 && lit(scan) { 0x10 } else { 0 };
                leds.settle(now, 1 << row, columns, 0x5b);
            }
        }
        now
    }

    #[test]
    fn a_flashing_led_is_not_steady() {
        let mut leds = SteadyLeds::new(1000);
        let now = scan(&mut leds, 0, 10, |_| true);
        leds.look(now);
        let now = scan(&mut leds, now, 10, |_| true);
        let glow = leds.look(now);
        assert!(glow.steady(2, 4));
        assert_eq!(glow.duty(2, 4), 0.125);
        assert!(!glow.steady(3, 4));
        let now = scan(&mut leds, now, 10, |scan| scan < 5);
        let glow = leds.look(now);
        assert!(!glow.steady(2, 4));
        assert_eq!(glow.duty(2, 4), 0.0625);
    }

    #[test]
    fn a_digit_is_the_pattern_held_longest() {
        let mut leds = SteadyLeds::new(1000);
        leds.settle(5, 1, 0, 0xff);
        leds.settle(100, 1, 0, 0x06);
        leds.settle(103, 1, 0, 0xff);
        assert_eq!(leds.digits[0], 0x06);
    }
}
