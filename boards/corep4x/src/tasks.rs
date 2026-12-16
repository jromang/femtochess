//! The firmware's threads (FreeRTOS tasks under std's threads): the application's on the first
//! core, the engines' on the second, each with its stack in internal RAM; and what the board
//! must tell of them, their stacks' high-water marks and the free heap.
//!
//! | Thread | Core | Priority | Stack |
//! |---|---|---|---|
//! | `app` (the screen, the session, the card) | 0 | 5 (ESP-IDF's default for threads) | [`APP_STACK`] |
//! | `engine` (each engine, the analysing Gaia) | 1 | 1 (above the idle task only) | [`ENGINE_STACK`] |
//! | `board-reader` (the e-board's link, `usb.rs`) | 0 | 6 | 12 KB |
//! | `sound` (the samples to the codec, the amplifier, `audio.rs`) | 0 | 7 | 8 KB |
//!
//! The sizes are guesses until the board reports its high-water marks ([`report`]).
//!
//! Not covered: Gaia's own search threads, which `gaiachess` starts when Gaia is built (on the
//! application's thread, so with ESP-IDF's defaults: no core, its own stack sizes); and the
//! services' threads (Lichess, Wi-Fi, the computers), started only with Wi-Fi (#50).

use std::ffi::CStr;
use std::sync::Mutex;
use std::thread::JoinHandle;

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::task::thread::{MallocCap, ThreadSpawnConfiguration};
use esp_idf_svc::sys::{
    MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM, TaskHandle_t, heap_caps_get_free_size,
    heap_caps_get_largest_free_block, heap_caps_get_minimum_free_size, uxTaskGetStackHighWaterMark,
    xTaskGetCurrentTaskHandle,
};
use femtochess_platform::Threads;
use log::info;

/// The application's stack: Slint's drawing, the session, the engines built (a Maia read, a
/// machine's ROM unpacked).
pub const APP_STACK: usize = 96 * 1024;
/// An engine's stack: Maia's inference (its buffers are on the heap), a vintage machine's
/// emulation and its snapshots.
pub const ENGINE_STACK: usize = 64 * 1024;

/// The threads started here, by their FreeRTOS task, while they run.
static RUNNING: Mutex<Vec<(&'static str, usize)>> = Mutex::new(Vec::new());

/// Takes a thread off [`RUNNING`] as it ends.
struct Registered(usize);

impl Drop for Registered {
    fn drop(&mut self) {
        if let Ok(mut running) = RUNNING.lock() {
            running.retain(|&(_, task)| task != self.0);
        }
    }
}

/// The FreeRTOS task running this code.
fn current_task() -> TaskHandle_t {
    // SAFETY: a query of the scheduler about the calling task, from that task.
    unsafe { xTaskGetCurrentTaskHandle() }
}

/// Starts `run` on a thread named `name`, on `core`, at `priority`, with a stack of `stack`
/// bytes in internal RAM, kept in [`RUNNING`] while it runs.
pub fn spawn(
    name: &'static CStr,
    core: Core,
    priority: u8,
    stack: usize,
    run: Box<dyn FnOnce() + Send>,
) -> std::io::Result<JoinHandle<()>> {
    let label = name.to_str().unwrap_or("thread");
    // ESP-IDF's settings for the threads this one starts next; set back afterwards.
    let before = ThreadSpawnConfiguration::get();
    ThreadSpawnConfiguration {
        name: Some(name),
        stack_size: stack,
        priority,
        inherit: false,
        pin_to_core: Some(core),
        stack_alloc_caps: MallocCap::Internal | MallocCap::Cap8bit,
    }
    .set()
    .map_err(|e| std::io::Error::other(e.to_string()))?;
    let spawned = std::thread::Builder::new()
        .name(label.into())
        .stack_size(stack)
        .spawn(move || {
            let task = current_task() as usize;
            if let Ok(mut running) = RUNNING.lock() {
                running.push((label, task));
            }
            let _registered = Registered(task);
            run();
        });
    let restored = before.unwrap_or_default().set();
    if let Err(e) = restored {
        log::warn!("threads' settings not restored: {e}");
    }
    spawned
}

/// The engines' threads: on the second core, under everything else.
#[derive(Debug)]
pub struct EngineThreads;

impl Threads for EngineThreads {
    fn spawn(&self, _name: &str, run: Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>> {
        spawn(c"engine", Core::Core1, 1, ENGINE_STACK, run)
    }
}

/// Logs the free heap (internal RAM and PSRAM: now, at its lowest since the boot, its largest
/// block) and the stacks' high-water marks: the calling task's and the threads' started here.
pub fn report(when: &str) {
    let heap = |caps: u32| {
        // SAFETY: read-only queries of ESP-IDF's heap, callable from any task at any time.
        unsafe {
            (
                heap_caps_get_free_size(caps) / 1024,
                heap_caps_get_minimum_free_size(caps) / 1024,
                heap_caps_get_largest_free_block(caps) / 1024,
            )
        }
    };
    let (free, lowest, largest) = heap(MALLOC_CAP_INTERNAL);
    info!("{when}: internal RAM {free} KB free (lowest {lowest} KB, largest block {largest} KB)");
    let (free, lowest, largest) = heap(MALLOC_CAP_SPIRAM);
    info!("{when}: PSRAM {free} KB free (lowest {lowest} KB, largest block {largest} KB)");
    let Ok(running) = RUNNING.lock() else {
        return;
    };
    if !running
        .iter()
        .any(|&(_, task)| task == current_task() as usize)
    {
        // SAFETY: the high-water mark of the calling task (a null handle), which is running.
        let left = unsafe { uxTaskGetStackHighWaterMark(std::ptr::null_mut()) };
        let name = std::thread::current().name().unwrap_or("main").to_string();
        info!("{when}: stack of {name}: {left} bytes never used");
    }
    for &(name, task) in running.iter() {
        // SAFETY: a task in RUNNING is alive: it takes itself off the list, under this lock,
        // before it ends.
        let left = unsafe { uxTaskGetStackHighWaterMark(task as TaskHandle_t) };
        info!("{when}: stack of {name}: {left} bytes never used");
    }
}

/// The PSRAM free for the engines now, in bytes.
pub fn free_psram() -> usize {
    // SAFETY: a read-only query of ESP-IDF's heap, callable from any task at any time.
    unsafe { heap_caps_get_free_size(MALLOC_CAP_SPIRAM) }
}
