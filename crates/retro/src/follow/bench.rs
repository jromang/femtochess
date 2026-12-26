//! What the benchmarks print of each phase of a game, and what they count.

use std::time::Instant;

use super::Speed;
use super::probe::{Phase, Probe, REPLAYS};

static COUNTERS: std::sync::OnceLock<fn(bool) -> [u64; 15]> = std::sync::OnceLock::new();

/// A phase of a game, timed.
pub(super) struct Timed {
    phase: Phase,
    started: (Instant, Option<[u64; 15]>),
}

impl Probe for Timed {
    const REPLAYS: bool = REPLAYS;

    fn begin(phase: Phase, _: Speed) -> Self {
        Self {
            phase,
            started: start_time(),
        }
    }

    fn end(self, guest: f64) {
        let phase = match self.phase {
            Phase::Boot => "boot",
            Phase::Input => "input",
            Phase::Search => "search",
        };
        report_time(phase, self.started, guest);
    }
}

#[cfg(feature = "bench-waits")]
static CLOCK: std::sync::OnceLock<fn() -> u32> = std::sync::OnceLock::new();

#[cfg(feature = "bench-waits")]
pub fn install_clock(read: fn() -> u32) {
    let _ = CLOCK.set(read);
}

#[cfg(feature = "bench-waits")]
pub(crate) fn stamp() -> u32 {
    CLOCK.get().map_or(0, |read| read())
}

#[cfg(feature = "bench-waits")]
thread_local! {
    static LINKED: std::cell::Cell<[u64; 3]> = const { std::cell::Cell::new([0; 3]) };
    static LOCAL: std::cell::Cell<[u64; 4]> = const { std::cell::Cell::new([0; 4]) };
}

// One engine thread for the 68040 and SPARClite. Count actual native
// calls separately from interpreter steps and specialized Rust shortcuts.
#[cfg(feature = "bench-waits")]
pub(crate) fn linked_entry(early: bool) {
    let mut counts = LINKED.get();
    counts[0] += 1;
    counts[1] += u64::from(early);
    LINKED.set(counts);
}

#[cfg(feature = "bench-waits")]
pub(crate) fn linked_step() {
    let mut counts = LINKED.get();
    counts[2] += 1;
    LINKED.set(counts);
}

#[cfg(feature = "bench-waits")]
static WAITS: std::sync::Mutex<[[u64; 4]; 2]> = std::sync::Mutex::new([[0; 4]; 2]);

#[cfg(feature = "bench-waits")]
pub(crate) fn reset_cycles() {
    LOCAL.set([0; 4]);
}

#[cfg(feature = "bench-waits")]
pub(crate) fn record_cycles(index: usize, start: u32, wait: u32) {
    let elapsed = stamp().wrapping_sub(start);
    let mut totals = LOCAL.get();
    totals[index] += u64::from(elapsed.saturating_sub(wait));
    totals[1] += u64::from(wait);
    LOCAL.set(totals);
}

#[cfg(feature = "bench-waits")]
pub(crate) fn collect_cycles(role: usize) {
    let sample = LOCAL.replace([0; 4]);
    for (total, value) in WAITS.lock().unwrap()[role].iter_mut().zip(sample) {
        *total += value;
    }
}

/// Engine cycles, both cores' L1 misses and core 1 cache traffic.
/// The array order matches femto_bench_cache_sample on CoreP4X.
pub fn install_counters(sample: fn(bool) -> [u64; 15]) {
    let _ = COUNTERS.set(sample);
}

pub(crate) fn start_time() -> (Instant, Option<[u64; 15]>) {
    #[cfg(feature = "bench-waits")]
    {
        LINKED.set([0; 3]);
        *WAITS.lock().unwrap() = [[0; 4]; 2];
    }
    (Instant::now(), COUNTERS.get().map(|sample| sample(true)))
}

/// Both clocks in microseconds, sampled before any serial output.
pub(crate) fn report_time(
    phase: &str,
    (started, before): (Instant, Option<[u64; 15]>),
    guest: f64,
) {
    let wall = started.elapsed().as_micros();
    if let (Some(before), Some(sample)) = (before, COUNTERS.get()) {
        let now = sample(false);
        let counts: [u64; 15] = std::array::from_fn(|i| now[i].wrapping_sub(before[i]));
        let [
            cycles,
            i0,
            i1,
            d0,
            d1,
            ih,
            ic,
            ir,
            lh,
            lm,
            lr,
            dr,
            dw,
            er,
            ew,
        ] = counts;
        println!("P4COUNTERS {phase} {cycles} {i0} {i1} {d0} {d1}");
        println!("P4CACHE {phase} {ih} {ic} {ir} {lh} {lm} {lr} {dr} {dw} {er} {ew}");
    }
    #[cfg(feature = "bench-waits")]
    {
        let [entries, early, steps] = LINKED.get();
        if entries != 0 || steps != 0 {
            println!("P4LINKED {phase} {entries} {early} {steps}");
        }
        let samples = *WAITS.lock().unwrap();
        if samples != [[0; 4]; 2] {
            for (role, [work, native, rust, fallback]) in
                ["primary", "secondary"].into_iter().zip(samples)
            {
                println!("P4WAIT {phase} {role} {work} {native} {rust} {fallback}");
            }
        }
    }
    println!("BOARDTEST PHASE {phase} {:.0} {wall}", guest * 1e6);
}
