//! What comes back at a regular pace: a timer's tick, a look at the LEDs, the pulse of a 555 or of
//! a divided clock on an interrupt line. Time is the machine's, in whole cycles; the fraction of a
//! cycle that a period does not hold is carried to the next, so that the pace is exact.

/// An event every `cycles / per` cycles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Periodic {
    /// The cycle of the next one.
    at: u64,
    whole: u64,
    /// The rest of the period, over `per`, and what is carried of it.
    rest: u32,
    per: u32,
    carried: u32,
}

impl Periodic {
    /// Every `cycles` exactly, the first after as many.
    pub(crate) fn every(cycles: u64) -> Periodic {
        Periodic::new(cycles, 1)
    }

    /// Every `cycles / per` cycles, the n-th at `n × cycles / per` (rounded down): `per` times a
    /// second on a clock of `cycles` Hz.
    pub(crate) fn new(cycles: u64, per: u32) -> Periodic {
        let per = per.max(1);
        // Never twice in a cycle.
        let whole = (cycles / u64::from(per)).max(1);
        let rest = (cycles % u64::from(per)) as u32;
        Periodic {
            at: whole,
            whole,
            rest,
            per,
            carried: rest,
        }
    }

    /// As [`Periodic::new`], the fraction counted from the first one on: each comes at most a
    /// cycle sooner. A cycle matters to the programs that choose their opening by a count of
    /// their time, so each machine keeps the phase its games were recorded with.
    pub(crate) fn from_first(cycles: u64, per: u32) -> Periodic {
        Periodic {
            carried: 0,
            ..Periodic::new(cycles, per)
        }
    }

    /// The cycle of the next one.
    #[inline]
    pub(crate) fn at(&self) -> u64 {
        self.at
    }

    /// Whether one is due at `now`; the next one scheduled if so.
    #[inline]
    pub(crate) fn due(&mut self, now: u64) -> bool {
        if now < self.at {
            return false;
        }
        self.at += self.whole;
        self.carried += self.rest;
        if self.carried >= self.per {
            self.carried -= self.per;
            self.at += 1;
        }
        true
    }
}

/// A line that goes high at each period, for some cycles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pulse {
    rise: Periodic,
    width: u64,
    /// The CPU misses a pulse that ends before the instruction under way.
    fleeting: bool,
    /// When it goes low again, while it is high.
    falls: Option<u64>,
}

impl Pulse {
    /// High at each `rise`, for `width` cycles, and for an instruction at least, however late the
    /// one before ended: the CPU sees every pulse, as it does an edge.
    pub(crate) fn new(rise: Periodic, width: u64) -> Pulse {
        Pulse {
            rise,
            width,
            fleeting: false,
            falls: None,
        }
    }

    /// As [`Pulse::new`], for a line whose level the CPU looks at between two instructions: a
    /// 68000 misses a pulse of a few microseconds that comes and goes while it moves its registers.
    pub(crate) fn fleeting(rise: Periodic, width: u64) -> Pulse {
        Pulse {
            fleeting: true,
            ..Pulse::new(rise, width)
        }
    }

    /// Whether the line is high.
    #[inline]
    pub(crate) fn high(&self) -> bool {
        self.falls.is_some()
    }

    /// The next time the line changes.
    #[inline]
    pub(crate) fn at(&self) -> u64 {
        self.falls.unwrap_or(self.rise.at())
    }

    /// The line's change due at `now`, if any: its level.
    #[inline]
    pub(crate) fn update(&mut self, now: u64) -> Option<bool> {
        if let Some(falls) = self.falls {
            if now < falls {
                return None;
            }
            self.falls = None;
            return Some(false);
        }
        let rise = self.rise.at();
        if !self.rise.due(now) {
            return None;
        }
        let falls = rise + self.width;
        if self.fleeting && now >= falls {
            return None;
        }
        self.falls = Some(falls.max(now + 1));
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fraction_of_a_cycle_is_carried() {
        // 482.5 times a second on a clock of 3.6864 MHz.
        let cycles = 2 * 3_686_400;
        let mut tick = Periodic::new(cycles, 965);
        let mut from_first = Periodic::from_first(cycles, 965);
        for n in 1..=2000 {
            assert_eq!(tick.at(), n * cycles / 965);
            assert_eq!(from_first.at(), cycles / 965 + (n - 1) * cycles / 965);
            assert!(!tick.due(tick.at() - 1));
            assert!(tick.due(tick.at()));
            assert!(from_first.due(from_first.at()));
        }
    }

    #[test]
    fn a_late_look_does_not_shift_the_next_ones() {
        let mut tick = Periodic::every(100);
        assert!(tick.due(130));
        assert_eq!(tick.at(), 200);
        assert!(!tick.due(199));
        assert!(tick.due(200));
    }

    #[test]
    fn a_pulse_rises_and_falls() {
        let mut line = Pulse::new(Periodic::every(100), 10);
        assert_eq!((line.at(), line.high()), (100, false));
        assert_eq!(line.update(99), None);
        assert_eq!(line.update(103), Some(true));
        assert_eq!((line.at(), line.high()), (110, true));
        assert_eq!(line.update(109), None);
        assert_eq!(line.update(110), Some(false));
        assert_eq!(line.at(), 200);
    }

    #[test]
    fn a_pulse_shorter_than_an_instruction_is_seen() {
        let mut line = Pulse::new(Periodic::every(100), 1);
        assert_eq!(line.update(107), Some(true));
        assert_eq!(line.at(), 108);
        assert_eq!(line.update(108), Some(false));
    }

    #[test]
    fn a_fleeting_pulse_can_be_missed() {
        let mut line = Pulse::fleeting(Periodic::every(100), 10);
        assert_eq!(line.update(110), None);
        assert_eq!((line.at(), line.high()), (200, false));
        assert_eq!(line.update(209), Some(true));
        assert_eq!(line.at(), 210);
    }
}
