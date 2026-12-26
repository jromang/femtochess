//! The reader's clock in its tests: a desk's, moved by hand, on the thread that has one; the
//! system's on the others.

use std::time::Duration;

use super::desk;

/// In the place of [`std::time::Instant`].
#[derive(Clone, Copy, Debug)]
pub(crate) enum Instant {
    System(std::time::Instant),
    Desk(Duration),
}

impl Instant {
    pub(crate) fn now() -> Instant {
        desk::now().map_or_else(|| Instant::System(std::time::Instant::now()), Instant::Desk)
    }

    pub(crate) fn elapsed(&self) -> Duration {
        match self {
            Instant::System(since) => since.elapsed(),
            Instant::Desk(since) => desk::now().unwrap_or_default().saturating_sub(*since),
        }
    }
}

/// In the place of [`std::thread`].
pub(crate) mod thread {
    use std::time::Duration;

    pub(crate) use std::thread::Builder;

    pub(crate) fn sleep(wait: Duration) {
        if !super::desk::sleep(wait) {
            std::thread::sleep(wait);
        }
    }
}
