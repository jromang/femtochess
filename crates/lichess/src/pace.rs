//! When to ask Lichess again: the waits its servers ask for, and the waits between the tries of
//! a request that failed. Nothing here reads the clock or talks to the network: the time comes
//! in as an argument.
//!
//! Lichess's rules (<https://lichess.org/api>): one request at a time; after a 429, a minute
//! without any request is enough in most cases, and some limits need longer.

use std::num::NonZeroU32;
use std::time::Duration;

use crate::Error;

/// The wait after a 429 that does not name a longer one.
pub const SLOW_DOWN: Duration = Duration::from_secs(60);

/// The longest wait taken from a server: a wrong header must not shut Lichess off for days.
pub const LONGEST_WAIT: Duration = Duration::from_hours(1);

/// How long to leave a server alone after a 429 with this `Retry-After`: what it says when that
/// is longer than [`SLOW_DOWN`], up to [`LONGEST_WAIT`]. The header's other form, a date, counts
/// as none: the device's clock may not be set.
pub fn slow_down(retry_after: Option<&str>) -> Duration {
    let asked = retry_after.and_then(|value| value.trim().parse().ok());
    asked.map_or(SLOW_DOWN, |seconds| {
        Duration::from_secs(seconds).clamp(SLOW_DOWN, LONGEST_WAIT)
    })
}

/// Lichess's servers, each with its own limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Server {
    /// lichess.org: the account, the games, the cloud evaluations.
    Site,
    Tablebase,
    Explorer,
}

/// The servers that asked to be left alone, and until when.
#[derive(Clone, Debug, Default)]
pub struct Limits {
    site: Duration,
    tablebase: Duration,
    explorer: Duration,
}

impl Limits {
    fn until(&mut self, server: Server) -> &mut Duration {
        match server {
            Server::Site => &mut self.site,
            Server::Tablebase => &mut self.tablebase,
            Server::Explorer => &mut self.explorer,
        }
    }

    /// `server` asked at `now` to be left alone for `wait`.
    pub fn close(&mut self, server: Server, now: Duration, wait: Duration) {
        let until = self.until(server);
        *until = (*until).max(now + wait);
    }

    /// How long `server` is still to be left alone, if it is.
    pub fn closed_for(&mut self, server: Server, now: Duration) -> Option<Duration> {
        let left = self.until(server).saturating_sub(now);
        (!left.is_zero()).then_some(left)
    }
}

/// How a request that failed is tried again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    /// The wait after the first failure; each one after doubles it.
    pub first: Duration,
    /// The longest wait between two tries, unless the server asks for more.
    pub last: Duration,
    /// How many times to try in all; none: as long as the request is wanted.
    pub tries: Option<NonZeroU32>,
}

impl Policy {
    /// A stream the board needs open.
    pub const STREAM: Policy = Policy {
        first: Duration::from_secs(1),
        last: Duration::from_secs(30),
        tries: None,
    };

    /// A move, or another action of the game in progress.
    pub const ACTION: Policy = Policy {
        first: Duration::from_secs(1),
        last: Duration::from_secs(8),
        tries: NonZeroU32::new(6),
    };
}

/// The tries of one request.
#[derive(Clone, Debug)]
pub struct Backoff {
    policy: Policy,
    failures: u32,
}

impl Backoff {
    pub fn new(policy: Policy) -> Backoff {
        Backoff {
            policy,
            failures: 0,
        }
    }

    /// The request worked: the next failure is a first one.
    pub fn reset(&mut self) {
        self.failures = 0;
    }

    /// How long to wait after `error` before the next try; none when another try is no use.
    /// `luck`, drawn at random, adds up to a quarter of the policy's wait, so that the boards a
    /// failure cut off together do not all come back together.
    pub fn after(&mut self, error: &Error, luck: u8) -> Option<Duration> {
        self.failures = self.failures.saturating_add(1);
        if !error.passing() || self.policy.tries.is_some_and(|t| self.failures >= t.get()) {
            return None;
        }
        let doubled = 1u32
            .checked_shl(self.failures - 1)
            .and_then(|times| self.policy.first.checked_mul(times));
        let step = doubled.map_or(self.policy.last, |step| step.min(self.policy.last));
        let asked = match error {
            Error::Limited { wait } => *wait,
            _ => Duration::ZERO,
        };
        Some(step.max(asked) + step * u32::from(luck) / 1024)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    fn network() -> Error {
        Error::Io(std::io::ErrorKind::ConnectionReset.into())
    }

    #[test]
    fn a_server_is_left_alone_as_long_as_it_asks() {
        assert_eq!(slow_down(Some("120")), seconds(120));
        assert_eq!(slow_down(Some(" 90 ")), seconds(90));
        // A minute at least, by Lichess's rules; and never for days.
        assert_eq!(slow_down(Some("5")), seconds(60));
        assert_eq!(slow_down(Some("99999999")), LONGEST_WAIT);
        for unclear in [
            None,
            Some(""),
            Some("-1"),
            Some("Fri, 25 Dec 2026 10:00:00 GMT"),
        ] {
            assert_eq!(slow_down(unclear), seconds(60));
        }
    }

    #[test]
    fn a_limit_holds_for_its_server_alone() {
        let mut limits = Limits::default();
        limits.close(Server::Site, seconds(10), seconds(60));
        assert_eq!(
            limits.closed_for(Server::Site, seconds(30)),
            Some(seconds(40))
        );
        assert_eq!(limits.closed_for(Server::Tablebase, seconds(30)), None);
        // A shorter wait does not bring the end closer.
        limits.close(Server::Site, seconds(11), seconds(1));
        assert_eq!(
            limits.closed_for(Server::Site, seconds(69)),
            Some(seconds(1))
        );
        assert_eq!(limits.closed_for(Server::Site, seconds(70)), None);
    }

    #[test]
    fn waits_double_up_to_the_last_and_start_again() {
        let mut backoff = Backoff::new(Policy::STREAM);
        let waits: Vec<_> = (0..7)
            .filter_map(|_| backoff.after(&network(), 0))
            .collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 30, 30].map(seconds));
        for _ in 0..100 {
            assert_eq!(backoff.after(&network(), 0), Some(seconds(30)));
        }
        backoff.reset();
        assert_eq!(backoff.after(&network(), 0), Some(seconds(1)));
    }

    #[test]
    fn luck_adds_a_quarter_at_most() {
        let wait = |luck| Backoff::new(Policy::STREAM).after(&network(), luck);
        assert_eq!(wait(128), Some(Duration::from_millis(1125)));
        assert!(wait(255) < Some(Duration::from_millis(1250)));
    }

    #[test]
    fn a_limit_is_waited_out_whatever_the_try() {
        let limited = Error::Limited { wait: seconds(120) };
        let mut backoff = Backoff::new(Policy::ACTION);
        assert_eq!(backoff.after(&limited, 0), Some(seconds(120)));
        assert!(backoff.after(&limited, 255) > Some(seconds(120)));
    }

    #[test]
    fn gives_up_after_the_last_try_or_when_refused() {
        let mut backoff = Backoff::new(Policy::ACTION);
        let tries = std::iter::from_fn(|| backoff.after(&network(), 0)).count();
        assert_eq!(tries, 5, "then the sixth try is the last");
        let refused = Error::Refused {
            status: 400,
            message: "Not your turn".into(),
        };
        assert_eq!(Backoff::new(Policy::STREAM).after(&refused, 0), None);
        assert_eq!(
            Backoff::new(Policy::STREAM).after(&Error::Unauthorized, 0),
            None
        );
    }
}
