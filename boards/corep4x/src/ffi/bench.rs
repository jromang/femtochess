//! What the benchmark reads of the chip (`components/femtochess_jit/arenas.c`).

unsafe extern "C" {
    fn femto_bench_cache_sample(out: *mut u64, start: bool);
    fn femto_bench_l2_bytes() -> u32;
}

/// The caches' counters, set to zero first at a measurement's `start`.
pub(crate) fn cache_sample(start: bool) -> [u64; 15] {
    let mut sample = [0; 15];
    // SAFETY: the C side writes exactly fifteen u64 counters synchronously.
    unsafe { femto_bench_cache_sample(sample.as_mut_ptr(), start) };
    sample
}

/// The L2 cache's size.
pub(crate) fn l2_bytes() -> u32 {
    // SAFETY: returns the L2 size configured in the linked SDK.
    unsafe { femto_bench_l2_bytes() }
}

/// The calling core's cycle counter.
#[cfg(feature = "bench-waits")]
pub(crate) fn cycles() -> u32 {
    let value: u32;
    // SAFETY: read the calling core’s cycle counter without changing any CSR.
    unsafe { core::arch::asm!("rdcycle {}", out(reg) value, options(nostack)) };
    value
}
