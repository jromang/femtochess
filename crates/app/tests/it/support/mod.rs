//! A device in memory, for the application's tests: its card is a folder of its own, its clocks
//! are the test's, its engines and its network stand-ins. What a test does, a host or a player
//! does: pieces on the e-board, touches, the browser's requests, time that passes. What it checks
//! can be seen from outside: the view, the lights, the card's files, the store, the answers, what
//! the stand-ins were asked.
//!
//! No test sleeps. Time is a number that [`Device::tick`] moves on, and [`Cast`] waits for what
//! the engines' threads were asked.

mod card;
mod cast;
mod device;
mod engines;
mod lichess;
mod network;
mod releases;

pub(crate) use card::{Card, TreeGame};
pub(crate) use cast::Cast;
pub(crate) use device::{Device, Setup, capabilities};
pub(crate) use engines::{Failing, Human, Plain, Policied, Scripted, Seer};
pub(crate) use lichess::Lichess;
pub(crate) use network::{Radio, Silent, network_of, silent_network};
pub(crate) use releases::{FakeUpdate, IMAGE, NOTES, Releases, connected, updating};

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use femtochess_platform::{Secrets, Store, TimeSource, Uptime, WallClock};

/// How long a test waits for a thread before it gives up: a guard against a hang, which no test
/// that passes comes near.
pub(crate) const HANG: Duration = Duration::from_secs(120);

/// 2026-12-15 23:30:05 UTC: 00:30 on the 16th in Paris.
pub(crate) const DEC_15_2330: u64 = 1_797_377_405;

pub(crate) fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The time since the device started: it passes when the test says so.
#[derive(Clone, Debug, Default)]
pub(crate) struct Time(Arc<Mutex<Duration>>);

impl Time {
    pub(crate) fn pass(&self, duration: Duration) {
        *locked(&self.0) += duration;
    }
}

impl Uptime for Time {
    fn elapsed(&self) -> Duration {
        *locked(&self.0)
    }
}

/// A wall clock that stands still at its time (none: not known), shared by its copies; set by
/// hand, it says so.
#[derive(Clone, Debug)]
pub(crate) struct TestClock(Arc<Mutex<(Option<u64>, Option<TimeSource>)>>);

impl TestClock {
    pub(crate) fn at(seconds: Option<u64>) -> TestClock {
        let source = seconds.map(|_| TimeSource::Network);
        TestClock(Arc::new(Mutex::new((seconds, source))))
    }
}

impl WallClock for TestClock {
    fn now(&self) -> Option<u64> {
        locked(&self.0).0
    }

    fn source(&self) -> Option<TimeSource> {
        locked(&self.0).1
    }

    fn set(&mut self, seconds: u64) -> std::io::Result<()> {
        *locked(&self.0) = (Some(seconds), Some(TimeSource::Hand));
        Ok(())
    }
}

/// A store in memory, shared by the applications of a test (a board switched off and on).
#[derive(Clone, Debug, Default)]
pub(crate) struct SharedStore(Arc<Mutex<HashMap<String, Vec<u8>>>>);

impl Store for SharedStore {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        locked(&self.0).get(key).cloned()
    }

    fn set(&mut self, key: &str, value: &[u8]) -> std::io::Result<()> {
        locked(&self.0).insert(key.to_string(), value.to_vec());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> std::io::Result<()> {
        locked(&self.0).remove(key);
        Ok(())
    }
}

/// Secrets shared by the applications of a test.
#[derive(Clone, Debug, Default)]
pub(crate) struct SharedSecrets(Arc<Mutex<HashMap<String, String>>>);

impl Secrets for SharedSecrets {
    fn get(&self, key: &str) -> Option<String> {
        locked(&self.0).get(key).cloned()
    }

    fn set(&mut self, key: &str, value: &str) -> std::io::Result<()> {
        locked(&self.0).insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> std::io::Result<()> {
        locked(&self.0).remove(key);
        Ok(())
    }
}
