//! What watches a machine as the follower takes it through a game. A game has nobody to watch it;
//! the benchmarks and the survey of the keys each have their [`Probe`], chosen by their feature.

use super::{Press, Speed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    /// The machine is switched on.
    Boot,
    /// The other side's move is made on its board.
    Input,
    Search,
}

pub(super) trait Probe: Sized {
    /// Whether a game is played again to be timed, each search from the guest's exact memory.
    const REPLAYS: bool = false;

    fn begin(phase: Phase, speed: Speed) -> Self;

    /// The phase lasted `_guest` seconds of the machine's time.
    fn end(self, _guest: f64) {}

    /// The machine showed its move so long after it was asked (seconds of its time).
    fn thought(_seconds: f64) {}

    /// Its key was pressed so long after that (seconds of its time).
    fn hurried(_press: Press, _seconds: f64) {}
}

#[cfg(feature = "board-bench")]
pub(super) use super::bench::Timed as Watch;
#[cfg(all(
    feature = "key-survey",
    not(any(feature = "board-bench", feature = "rv32-bench"))
))]
pub(super) use super::survey::Survey as Watch;
#[cfg(all(feature = "rv32-bench", not(feature = "board-bench")))]
pub(super) use marks::Marked as Watch;
#[cfg(not(any(
    feature = "board-bench",
    feature = "rv32-bench",
    feature = "key-survey",
    all(feature = "m68k-jit", target_os = "espidf")
)))]
pub(super) use nobody::Unwatched as Watch;
#[cfg(all(
    feature = "m68k-jit",
    target_os = "espidf",
    not(any(
        feature = "board-bench",
        feature = "rv32-bench",
        feature = "key-survey"
    ))
))]
pub(super) use speed::Logged as Watch;

#[cfg(not(any(
    feature = "board-bench",
    feature = "rv32-bench",
    feature = "key-survey",
    all(feature = "m68k-jit", target_os = "espidf")
)))]
mod nobody {
    use super::{Phase, Probe};
    use crate::follow::Speed;

    pub(in crate::follow) struct Unwatched;

    impl Probe for Unwatched {
        fn begin(_: Phase, _: Speed) -> Self {
            Self
        }
    }
}

/// The lines by which `tools/vintage/rv32` cuts a run of the interpreter of RISC-V.
#[cfg(all(feature = "rv32-bench", not(feature = "board-bench")))]
mod marks {
    use super::{Phase, Probe};
    use crate::follow::Speed;

    pub(in crate::follow) struct Marked;

    impl Probe for Marked {
        const REPLAYS: bool = super::REPLAYS;

        fn begin(phase: Phase, _: Speed) -> Self {
            let name = match phase {
                Phase::Boot => "boot",
                Phase::Input => "input",
                Phase::Search => "reply",
            };
            println!("start {name}");
            Self
        }

        fn end(self, guest: f64) {
            println!("end {guest}");
        }
    }
}

#[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
pub(super) const REPLAYS: bool = matches!(option_env!("FEMTOCHESS_BENCH_REPLAY"), Some(value) if matches!(value.as_bytes(), b"1"));

/// The speed of a search, in the board's log.
#[cfg(all(
    feature = "m68k-jit",
    target_os = "espidf",
    not(any(
        feature = "board-bench",
        feature = "rv32-bench",
        feature = "key-survey"
    ))
))]
mod speed {
    use std::time::Instant;

    use super::{Phase, Probe};
    use crate::follow::Speed;

    pub(in crate::follow) struct Logged(Option<Instant>);

    impl Probe for Logged {
        fn begin(phase: Phase, speed: Speed) -> Self {
            Self((phase == Phase::Search && speed == Speed::Fast).then(Instant::now))
        }

        fn end(self, guest: f64) {
            let Some(started) = self.0 else {
                return;
            };
            let elapsed = started.elapsed().as_secs_f64();
            if elapsed > 0.0 {
                println!(
                    "vintage search: {guest:.3} guest s in {elapsed:.3} s, {:.2}x",
                    guest / elapsed
                );
            }
        }
    }
}
