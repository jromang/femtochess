//! A machine that thinks shows its best move so far, flashes its LEDs or drives them a rank at a
//! time: what it shows is its answer once it shows the same at a few looks.

/// The reading of a machine from look to look.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Steady<T> {
    /// The looks that must find what the one before them did.
    looks: u32,
    last: Option<T>,
    same: u32,
    /// The time of the first look that found the last reading.
    since: f64,
}

impl<T: Copy + PartialEq> Steady<T> {
    /// Nothing read yet, at `now` (seconds of the machine's time): a reading is steady once
    /// `looks` more looks find the same.
    pub(crate) fn new(looks: u32, now: f64) -> Steady<T> {
        Steady {
            looks,
            last: None,
            same: 0,
            since: now,
        }
    }

    /// A look at `now` that finds `shown`: the reading and the time since which it is shown, if
    /// it is steady.
    pub(crate) fn look(&mut self, shown: Option<T>, now: f64) -> Option<(T, f64)> {
        if shown.is_some() && shown == self.last {
            self.same += 1;
        } else {
            self.same = 0;
            self.since = now;
        }
        self.last = shown;
        shown
            .filter(|_| self.same >= self.looks)
            .map(|reading| (reading, self.since))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_is_steady_after_the_same_at_a_few_looks() {
        let mut steady = Steady::new(3, 0.0);
        let looks = [Some(1), Some(2), Some(2), None, Some(2), Some(2), Some(2)];
        for (i, shown) in looks.into_iter().enumerate() {
            assert_eq!(steady.look(shown, i as f64), None, "look {i}");
        }
        assert_eq!(steady.look(Some(2), 7.0), Some((2, 4.0)));
        assert_eq!(steady.look(Some(2), 8.0), Some((2, 4.0)));
        assert_eq!(steady.look(Some(3), 9.0), None);
    }

    #[test]
    fn nothing_is_never_steady() {
        let mut steady = Steady::<u8>::new(1, 0.0);
        assert!((0..9).all(|i| steady.look(None, f64::from(i)).is_none()));
    }
}
