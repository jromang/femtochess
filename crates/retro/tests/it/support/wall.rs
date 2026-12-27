//! The wall clock of the machines in real time, in the tests' hands.

use std::sync::{Mutex, MutexGuard, PoisonError};

use femtochess_retro::follow::Time;

/// A wall clock that moves only when told: a wait takes no time, the clock jumps to its end.
#[derive(Debug, Default)]
pub(crate) struct Fake {
    now: Mutex<f64>,
}

impl Fake {
    fn lock(&self) -> MutexGuard<'_, f64> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn advance(&self, seconds: f64) {
        *self.lock() += seconds;
    }
}

impl Time for Fake {
    fn now(&self) -> f64 {
        *self.lock()
    }

    fn wait_until(&self, until: f64, stop: &dyn Fn() -> bool) -> bool {
        if stop() {
            return false;
        }
        let mut now = self.lock();
        *now = now.max(until);
        true
    }
}
