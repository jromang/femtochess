//! The chip and ESP-IDF's system: the reset, the data cache, the timer, the running task's name,
//! the deep sleep.

use std::ffi::CStr;

use esp_idf_svc::sys::{
    esp_deep_sleep_start, esp_reset_reason, esp_reset_reason_t, esp_timer_get_time, pcTaskGetName,
};

unsafe extern "C" {
    // `components/femtochess_cache/arbiter.c`.
    fn femto_cache_start() -> i32;
}

/// How the L1 data cache arbitrates between the two cores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DataCache {
    /// Mode 2, both cores' stalls watched.
    Watched,
    /// The mode of the start: the watch is not there.
    Mode0,
    /// It was in neither: mode 0 asked for.
    Unexpected,
}

/// Hands the L1 data cache over from the mode of the start to the watched one.
pub(crate) fn start_data_cache() -> DataCache {
    // SAFETY: the scheduler runs on both cores, and a task calls this; the function only reads the
    // monitors' registers and writes the cache's mode, which holds for any access under way.
    match unsafe { femto_cache_start() } {
        2 => DataCache::Watched,
        0 => DataCache::Mode0,
        _ => DataCache::Unexpected,
    }
}

/// What ESP-IDF found of the last reset.
pub(crate) fn reset_reason() -> esp_reset_reason_t {
    // SAFETY: a read of what ESP-IDF found at the start.
    unsafe { esp_reset_reason() }
}

/// The time since the start, in microseconds.
pub(crate) fn uptime_us() -> i64 {
    // SAFETY: a read of the system's timer, started before `main`, allowed anywhere.
    unsafe { esp_timer_get_time() }
}

/// Gives the running task's name to `with`.
pub(crate) fn with_task_name<T>(with: impl FnOnce(&CStr) -> T) -> T {
    // SAFETY: the calling task's name, a string that lives as long as the task, which runs `with`.
    with(unsafe { CStr::from_ptr(pcTaskGetName(std::ptr::null_mut())) })
}

/// The chip asleep, with nothing to wake it but the board's buttons.
pub(crate) fn deep_sleep() -> ! {
    // SAFETY: ESP-IDF's deep sleep, from a task, with no wake-up source set: it does not return.
    unsafe { esp_deep_sleep_start() }
}

/// Executes an instruction that is none: ESP-IDF's panic handler ends the firmware.
#[cfg(any(feature = "emu", feature = "faults"))]
pub(crate) fn illegal_instruction() {
    // SAFETY: the instruction only raises the exception that ends the firmware.
    unsafe { std::arch::asm!("unimp") }
}
