//! The board bench's measure of the V5's two processors, in cycles of the host: what each thread
//! spends in translated code, waiting for the other one there and in Rust, and in the interpreter.

static CLOCK: std::sync::OnceLock<fn() -> u32> = std::sync::OnceLock::new();

/// Gives the counts their clock: the cycles of the core that reads it.
pub fn install_clock(read: fn() -> u32) {
    let _ = CLOCK.set(read);
}

pub(crate) fn stamp() -> u32 {
    CLOCK.get().map_or(0, |read| read())
}

thread_local! {
    static LOCAL: std::cell::Cell<[u64; 4]> = const { std::cell::Cell::new([0; 4]) };
}

static WAITS: std::sync::Mutex<[[u64; 4]; 2]> = std::sync::Mutex::new([[0; 4]; 2]);

/// The counts, whole even after a panic: they are only added to.
fn waits() -> std::sync::MutexGuard<'static, [[u64; 4]; 2]> {
    WAITS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn reset() {
    LOCAL.set([0; 4]);
}

pub(crate) fn record(index: usize, start: u32, wait: u32) {
    let elapsed = stamp().wrapping_sub(start);
    let mut totals = LOCAL.get();
    totals[index] += u64::from(elapsed.saturating_sub(wait));
    totals[1] += u64::from(wait);
    LOCAL.set(totals);
}

pub(crate) fn collect(role: usize) {
    let sample = LOCAL.replace([0; 4]);
    for (total, value) in waits()[role].iter_mut().zip(sample) {
        *total += value;
    }
}

pub(crate) fn clear() {
    *waits() = [[0; 4]; 2];
}

/// What the first processor's thread took, and the second one's.
pub(crate) fn totals() -> [[u64; 4]; 2] {
    *waits()
}
