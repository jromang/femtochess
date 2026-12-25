//! The time, for the threads that talk to Lichess: the system's, or a test's.

use std::time::{Duration, Instant};

/// A clock that never goes back, and the waits on it.
pub trait Clock: Send + Sync {
    /// The time since a moment of the clock's own.
    fn now(&self) -> Duration;

    /// Holds the calling thread for `wait`.
    fn sleep(&self, wait: Duration);
}

/// The system's clock.
#[derive(Clone, Copy, Debug)]
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    pub fn new() -> SystemClock {
        SystemClock {
            start: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> SystemClock {
        SystemClock::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn sleep(&self, wait: Duration) {
        std::thread::sleep(wait);
    }
}
