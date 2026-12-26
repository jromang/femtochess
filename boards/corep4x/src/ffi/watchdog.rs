//! The task watchdog on the application's thread, which draws the screen and answers the touches:
//! silent for
//! `CONFIG_ESP_TASK_WDT_TIMEOUT_S`, it is stuck, and the board restarts (#278).
//!
//! It alone is watched. The first core's idle task says no more: what starves it starves the
//! application's thread too, or is that thread at work, which says so here.
//!
//! The longest wait known is for an engine that is closed while it reads its network: 21 s for
//! Maia in f32 (`docs/book/board/memory.md`).

use std::marker::PhantomData;

use esp_idf_svc::sys::{EspError, esp, esp_task_wdt_add, esp_task_wdt_delete, esp_task_wdt_reset};
use log::warn;

/// The thread that made it is watched, until it is dropped: it stays on that thread.
#[derive(Debug)]
pub(crate) struct Watchdog(PhantomData<*const ()>);

impl Watchdog {
    pub(crate) fn watch() -> Result<Watchdog, EspError> {
        watch()?;
        Ok(Watchdog(PhantomData))
    }

    /// The thread is at work.
    pub(crate) fn feed(&self) {
        // SAFETY: the calling task, on the list as long as `self` is there.
        if let Err(e) = esp!(unsafe { esp_task_wdt_reset() }) {
            warn!("watchdog: not fed: {e}");
        }
    }

    /// Runs what takes as long as it needs (a diagnostic, the voice recorder's own loop),
    /// unwatched.
    pub(crate) fn paused<T>(&self, run: impl FnOnce() -> T) -> T {
        unwatch();
        let done = run();
        if let Err(e) = watch() {
            warn!("watchdog: off from here: {e}");
        }
        done
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        unwatch();
    }
}

fn watch() -> Result<(), EspError> {
    // SAFETY: the calling task (a null handle), which `unwatch` takes off the list before it ends.
    esp!(unsafe { esp_task_wdt_add(std::ptr::null_mut()) })
}

fn unwatch() {
    // SAFETY: the calling task, as above.
    if let Err(e) = esp!(unsafe { esp_task_wdt_delete(std::ptr::null_mut()) }) {
        warn!("watchdog: still on: {e}");
    }
}
