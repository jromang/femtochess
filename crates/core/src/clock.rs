//! A chess clock driven by explicit timestamps (`now` is the time since an arbitrary start), so
//! that it can be tested without waiting.

use std::time::Duration;

use shakmaty::{ByColor, Color};

/// Base time and increment per move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeControl {
    pub base: Duration,
    pub increment: Duration,
}

impl TimeControl {
    /// Reads "15+10" (minutes + increment in seconds).
    pub fn parse(text: &str) -> Option<TimeControl> {
        let (minutes, increment) = text.trim().split_once('+')?;
        Some(TimeControl::fischer(
            minutes.trim().parse().ok()?,
            increment.trim().parse().ok()?,
        ))
    }

    /// "15+10".
    pub fn label(&self) -> String {
        format!("{}+{}", self.base.as_secs() / 60, self.increment.as_secs())
    }

    /// `minutes` + `increment_seconds`, as written on a time control ("15+10").
    pub const fn fischer(minutes: u64, increment_seconds: u64) -> TimeControl {
        TimeControl {
            base: Duration::from_secs(minutes * 60),
            increment: Duration::from_secs(increment_seconds),
        }
    }
}

/// Two clocks, at most one running.
#[derive(Clone, Debug)]
pub struct ChessClock {
    remaining: ByColor<Duration>,
    increment: Duration,
    running: Option<(Color, Duration)>,
}

impl ChessClock {
    pub fn new(control: TimeControl) -> ChessClock {
        ChessClock {
            remaining: ByColor {
                white: control.base,
                black: control.base,
            },
            increment: control.increment,
            running: None,
        }
    }

    /// Time left for `color` at `now`.
    pub fn remaining(&self, color: Color, now: Duration) -> Duration {
        let left = *self.remaining.get(color);
        match self.running {
            Some((running, since)) if running == color => {
                left.saturating_sub(now.saturating_sub(since))
            }
            _ => left,
        }
    }

    /// The side whose clock runs.
    pub fn running(&self) -> Option<Color> {
        self.running.map(|(color, _)| color)
    }

    /// Starts `color`'s clock, stopping the other one without increment.
    pub fn start(&mut self, color: Color, now: Duration) {
        self.stop(now);
        self.running = Some((color, now));
    }

    /// Stops the running clock without increment.
    pub fn stop(&mut self, now: Duration) {
        if let Some((color, _)) = self.running {
            *self.remaining.get_mut(color) = self.remaining(color, now);
            self.running = None;
        }
    }

    /// The running side has moved: its clock stops and gains the increment.
    pub fn complete_move(&mut self, now: Duration) {
        if let Some((color, _)) = self.running {
            self.stop(now);
            *self.remaining.get_mut(color) += self.increment;
        }
    }

    /// Sets both clocks (an online game: the server's times); a running clock goes on from
    /// `now`.
    pub fn set(&mut self, white: Duration, black: Duration, now: Duration) {
        self.remaining = ByColor { white, black };
        if let Some((color, _)) = self.running {
            self.running = Some((color, now));
        }
    }

    /// The side whose time ran out, if any.
    pub fn flagged(&self, now: Duration) -> Option<Color> {
        self.running()
            .filter(|&color| self.remaining(color, now).is_zero())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn runs_one_side_with_increment() {
        let mut clock = ChessClock::new(TimeControl::fischer(1, 2));
        clock.start(Color::White, S(10));
        assert_eq!(clock.remaining(Color::White, S(25)), S(45));
        clock.complete_move(S(25));
        assert_eq!(clock.remaining(Color::White, S(100)), S(47));
        clock.start(Color::Black, S(25));
        clock.stop(S(30));
        assert_eq!(clock.remaining(Color::Black, S(100)), S(55));
        assert_eq!(clock.running(), None);
    }

    #[test]
    fn flags_at_zero() {
        let mut clock = ChessClock::new(TimeControl::fischer(1, 0));
        clock.start(Color::Black, S(0));
        assert_eq!(clock.flagged(S(59)), None);
        assert_eq!(clock.flagged(S(61)), Some(Color::Black));
        assert_eq!(clock.remaining(Color::Black, S(61)), Duration::ZERO);
    }
}
