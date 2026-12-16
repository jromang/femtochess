//! The firmware's threads (FreeRTOS tasks under std's threads): the application's on the first
//! core, the engines' and the voice's on the second, each with its stack in internal RAM but the
//! voice's, in PSRAM; and what the board must tell of them, their stacks' high-water marks and
//! the free heap.
//!
//! | Thread | Core | Priority | Stack |
//! |---|---|---|---|
//! | `app` (the screen, the session, the card) | 0 | 5 (ESP-IDF's default for threads) | [`APP_STACK`] |
//! | `engine` (each engine, the analysing Gaia) | 1 | 1 (above the idle task only) | [`ENGINE_STACK`] |
//! | `voice` (the voice's clips decoded, `femtochess_audio::player`) | 1 | [`VOICE_PRIORITY`] | [`VOICE_STACK`], in PSRAM |
//! | `board-reader` (the e-board's link, `usb.rs`; a Bluetooth board's, `ble.rs`) | 0 | 6 | 16 KB |
//! | `sound` (the samples to the codec, the amplifier, `audio.rs`) | 0 | 7 | 8 KB |
//! | `radio` (the C6 module, Wi-Fi and Bluetooth LE brought up, `net.rs`, `ble.rs`; ends after) | 0 | 5 | 12 KB |
//! | `improv` (Improv Serial on the USB console, `improv.rs`) | 0 | 4 | 8 KB |
//!
//! The sizes are guesses until the board reports its high-water marks ([`report`]: ours by name,
//! then every task's, ESP-IDF's and the drivers' among them).
//!
//! Not started here: NimBLE's host task (`nimble_host`, by ESP-IDF's NimBLE port at the bring-up's
//! step 19: the first core, priority 21, `CONFIG_BT_NIMBLE_HOST_TASK_STACK_SIZE`); Gaia's own
//! search threads, which `gaiachess` starts when Gaia is built (on the application's thread, so
//! with ESP-IDF's defaults: no core, its own stack sizes); and the
//! services' threads (Lichess and each of its streams, Wi-Fi, the set-up page's clients, the
//! computers), which std starts without a size: ESP-IDF's default for threads,
//! `CONFIG_PTHREAD_TASK_STACK_SIZE_DEFAULT` (16 KB, for TLS), named `pthread` among the tasks.

use std::ffi::CStr;
use std::sync::Mutex;
use std::thread::JoinHandle;

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::task::thread::{MallocCap, ThreadSpawnConfiguration};
use esp_idf_svc::sys::{
    MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM, TaskHandle_t, TaskStatus_t, heap_caps_get_free_size,
    heap_caps_get_largest_free_block, heap_caps_get_minimum_free_size, uxTaskGetNumberOfTasks,
    uxTaskGetStackHighWaterMark, uxTaskGetSystemState, xTaskGetCurrentTaskHandle,
};
use femtochess_platform::{Threads, VOICE_THREAD};
use log::info;

/// The application's stack: Slint's drawing, the session, the engines built (a Maia read, a
/// machine's ROM unpacked).
pub const APP_STACK: usize = 96 * 1024;
/// An engine's stack: Maia's inference (its buffers are on the heap), a vintage machine's
/// emulation and its snapshots.
pub const ENGINE_STACK: usize = 64 * 1024;
/// The voice's stack: `opus-pure`'s decoder keeps its buffers on the stack, 37 KB deep on the PC
/// with the firmware's optimisation (`opt-level = "s"`, fat LTO; 41 to 53 KB with others), and
/// a margin. In PSRAM, where it costs nothing of the scarce internal RAM: the thread reads the
/// card and decodes, never writes the flash (which turns the caches off), as ESP-IDF requires of
/// a stack there (`CONFIG_FREERTOS_TASK_CREATE_ALLOW_EXT_MEM`, on by default).
pub const VOICE_STACK: usize = 64 * 1024;
/// The voice's priority on the second core: above the engines and the threads ESP-IDF places on
/// either core at 5 (Gaia's search, the services'), which it holds up while it decodes a
/// sentence (some 0.2 s), so that a search does not hold the voice up; the first core, the
/// application's, is left alone.
pub const VOICE_PRIORITY: u8 = 6;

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
    spawn_in(name, core, priority, stack, MallocCap::Internal, run)
}

/// The same, with the stack in PSRAM: for a thread that never writes the flash.
pub fn spawn_in_psram(
    name: &'static CStr,
    core: Core,
    priority: u8,
    stack: usize,
    run: Box<dyn FnOnce() + Send>,
) -> std::io::Result<JoinHandle<()>> {
    spawn_in(name, core, priority, stack, MallocCap::Spiram, run)
}

fn spawn_in(
    name: &'static CStr,
    core: Core,
    priority: u8,
    stack: usize,
    memory: MallocCap,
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
        stack_alloc_caps: memory | MallocCap::Cap8bit,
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

/// The application's threads, by their name: the voice's on the second core above the engines,
/// its stack in PSRAM; an engine's on the second core, under everything else.
#[derive(Debug)]
pub struct AppThreads;

impl Threads for AppThreads {
    fn spawn(&self, name: &str, run: Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>> {
        if name == VOICE_THREAD {
            spawn_in_psram(c"voice", Core::Core1, VOICE_PRIORITY, VOICE_STACK, run)
        } else {
            spawn(c"engine", Core::Core1, 1, ENGINE_STACK, run)
        }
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
    drop(running);
    every_task(when);
}

/// Logs every task's stack high-water mark, in bytes never used: ESP-IDF's (IDLE0 and 1, ipc,
/// esp_timer, sys_evt, tiT for lwIP), the drivers' (usb_host, ESP-Hosted's sdio_* and rpc_*,
/// mdns), ours, the services' (`pthread`).
fn every_task(when: &str) {
    // SAFETY: a count of the scheduler's.
    let count = unsafe { uxTaskGetNumberOfTasks() } as usize;
    // Room for tasks started meanwhile.
    let mut tasks = vec![TaskStatus_t::default(); count + 4];
    // SAFETY: the scheduler fills at most `tasks.len()` entries, each with its task's name (a
    // string of the task's, alive while it is: read at once, below) and high-water mark.
    let filled = unsafe {
        uxTaskGetSystemState(tasks.as_mut_ptr(), tasks.len() as u32, std::ptr::null_mut())
    };
    let mut list: Vec<(String, u32)> = tasks[..(filled as usize).min(tasks.len())]
        .iter()
        .map(|task| {
            let name = if task.pcTaskName.is_null() {
                "?".to_string()
            } else {
                // SAFETY: a task's name, zero-ended, alive as the task is.
                unsafe { CStr::from_ptr(task.pcTaskName) }
                    .to_string_lossy()
                    .into_owned()
            };
            (name, task.usStackHighWaterMark)
        })
        .collect();
    list.sort();
    let text: Vec<String> = list
        .iter()
        .map(|(name, left)| format!("{name} {left}"))
        .collect();
    info!(
        "{when}: {} tasks' stacks, bytes never used: {}",
        list.len(),
        text.join(", ")
    );
}

/// The heap free now, in bytes: internal RAM, PSRAM.
pub fn heap() -> (usize, usize) {
    // SAFETY: read-only queries of ESP-IDF's heap, callable from any task at any time.
    unsafe {
        (
            heap_caps_get_free_size(MALLOC_CAP_INTERNAL),
            heap_caps_get_free_size(MALLOC_CAP_SPIRAM),
        )
    }
}

/// The PSRAM free for the engines now, in bytes.
pub fn free_psram() -> usize {
    // SAFETY: a read-only query of ESP-IDF's heap, callable from any task at any time.
    unsafe { heap_caps_get_free_size(MALLOC_CAP_SPIRAM) }
}
