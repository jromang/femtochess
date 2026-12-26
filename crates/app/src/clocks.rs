//! The device's two clocks: the wall's, which may not know the time, and the monotonic one, which
//! the games and the screens go by.

use std::time::Duration;

use femtochess_platform::{KNOWN_FROM, TimeSource, Uptime, WallClock};

pub(crate) struct Clocks {
    /// The time shown and the games' dates (UTC).
    wall: Box<dyn WallClock>,
    uptime: Box<dyn Uptime>,
    /// What `uptime` said once the application was ready.
    ready: Duration,
}

impl Clocks {
    /// The clocks of an application ready now.
    pub(crate) fn ready(wall: Box<dyn WallClock>, uptime: Box<dyn Uptime>) -> Clocks {
        Clocks {
            wall,
            ready: uptime.elapsed(),
            uptime,
        }
    }

    /// The time since the application was ready: the session's clock.
    pub(crate) fn now(&self) -> Duration {
        self.uptime.elapsed().saturating_sub(self.ready)
    }

    /// The wall clock's time as it says it, and where it comes from: for the screens.
    pub(crate) fn wall(&self) -> (Option<u64>, Option<TimeSource>) {
        (self.wall.now(), self.wall.source())
    }

    /// The seconds since 1970, when the wall clock knows them.
    pub(crate) fn utc(&self) -> Option<u64> {
        self.wall.now().filter(|&seconds| seconds >= KNOWN_FROM)
    }

    /// Sets the wall clock.
    pub(crate) fn set(&mut self, seconds: u64) -> std::io::Result<()> {
        self.wall.set(seconds)
    }
}
