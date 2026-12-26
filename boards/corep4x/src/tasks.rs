//! FreeRTOS runs the application on the first core and the engines and voice on the second: a
//! thread is started by its class ([`Class`], `femtochess_board_logic::threads`), which tells its
//! core, its priority, its stack and where that is. The board reports the stacks' high-water marks
//! and the free heap.
//!
//! The engines' second core is theirs: the task watchdog does not watch that core's idle task
//! (`CONFIG_ESP_TASK_WDT_CHECK_IDLE_TASK_CPU1=n`, `sdkconfig.defaults`).
//!
//! Not started here: NimBLE's host task (`nimble_host`, by ESP-IDF's NimBLE port at the bring-up's
//! step 19: the first core, priority 21, `CONFIG_BT_NIMBLE_HOST_TASK_STACK_SIZE`); the threads
//! Gaia starts from its own (`gaia-helper`: each search's helper, `femtochess_gaia::HELPER_STACK`;
//! gaiachess's reporter, 64 KB), which take the settings `gaia` leaves them; and the services'
//! threads (Lichess and each of its streams, Wi-Fi, the set-up page's clients, the computers),
//! which std starts without a size: ESP-IDF's default for threads,
//! `CONFIG_PTHREAD_TASK_STACK_SIZE_DEFAULT` (16 KB, for TLS), named `pthread` among the tasks.

use std::thread::JoinHandle;

use esp_idf_svc::hal::cpu;
use esp_idf_svc::hal::task::thread::{MallocCap, ThreadSpawnConfiguration};
pub(crate) use femtochess_board_logic::threads::Class;
use femtochess_board_logic::threads::{Build, Core, Memory, Settings};
use femtochess_platform::Threads;
use log::info;

use crate::ffi::heap;
use crate::ffi::scheduler::{self, Stacks};

const BUILD: Build = Build {
    gaia_stack: femtochess_gaia::STACK,
    large_l2: cfg!(esp_idf_cache_l2_cache_256kb),
};

/// Starts `run` on a thread of `class`, told of by [`report`] while it runs.
pub(crate) fn spawn(
    class: Class,
    run: Box<dyn FnOnce() + Send>,
) -> std::io::Result<JoinHandle<()>> {
    let settings = class.settings(&BUILD);
    let label = settings.name.to_str().unwrap_or("thread");
    // ESP-IDF's settings for the threads this one starts next; set back afterwards.
    let before = ThreadSpawnConfiguration::get();
    ThreadSpawnConfiguration {
        name: Some(settings.name),
        stack_size: settings.stack,
        inherit: false,
        ..placed(&settings)
    }
    .set()
    .map_err(|e| std::io::Error::other(e.to_string()))?;
    let spawned = std::thread::Builder::new()
        .name(label.into())
        .stack_size(settings.stack)
        .spawn(move || {
            if let Some(children) = settings.children {
                // This thread's settings for the threads it starts, which they inherit. Their
                // sizes are theirs (std always gives ESP-IDF one).
                let theirs = ThreadSpawnConfiguration {
                    name: Some(children),
                    stack_size: CHILD_STACK,
                    inherit: true,
                    ..placed(&settings)
                };
                if let Err(e) = theirs.set() {
                    log::warn!("{label}: its threads' settings not set: {e}");
                }
            }
            scheduler::registered(label, run);
        });
    let restored = before.unwrap_or_default().set();
    if let Err(e) = restored {
        log::warn!("threads' settings not restored: {e}");
    }
    spawned
}

/// The core, the priority and the stack's memory of `settings`, for ESP-IDF.
fn placed(settings: &Settings) -> ThreadSpawnConfiguration {
    ThreadSpawnConfiguration {
        priority: settings.priority,
        pin_to_core: Some(match settings.core {
            Core::First => cpu::Core::Core0,
            Core::Second => cpu::Core::Core1,
        }),
        stack_alloc_caps: match settings.memory {
            Memory::Internal => MallocCap::Internal,
            Memory::Psram => MallocCap::Spiram,
        } | MallocCap::Cap8bit,
        ..ThreadSpawnConfiguration::default()
    }
}

/// The stack ESP-IDF's settings name for a child thread: std gives every thread its own size, so
/// it only has to be one ESP-IDF accepts.
const CHILD_STACK: usize = 16 * 1024;

/// The application's threads, by their name; one that has no class of its own is an engine's.
#[derive(Debug)]
pub(crate) struct AppThreads;

impl Threads for AppThreads {
    fn spawn(&self, name: &str, run: Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>> {
        spawn(Class::named(name).unwrap_or(Class::Engine), run)
    }
}

/// On the dual-core P4, uxTaskGetSystemState scans the stacks with the
/// kernel critical section held. The LCD needs an interrupt to restart
/// DMA every 16 ms. Keep that scan and the heap walk out of the UI loop and startup screen.
pub(crate) fn report_live(when: &str) {
    if cfg!(any(feature = "emu", feature = "stack-report")) {
        report(when);
    } else {
        let free = heap();
        info!(
            "{when}: internal RAM {} KB free, PSRAM {} KB free",
            free.internal / 1024,
            free.psram / 1024
        );
    }
}

/// Logs the free heap (internal RAM and PSRAM: now, at its lowest since the boot, its largest
/// block) and the stacks' high-water marks: the calling task's and the threads' started here.
pub(crate) fn report(when: &str) {
    for (what, memory) in [
        ("internal RAM", heap::Memory::Internal),
        ("PSRAM", heap::Memory::Psram),
    ] {
        let (free, lowest, largest) = (
            memory.free() / 1024,
            memory.lowest() / 1024,
            memory.largest() / 1024,
        );
        info!("{when}: {what} {free} KB free (lowest {lowest} KB, largest block {largest} KB)");
    }
    let Some(Stacks {
        calling,
        registered,
    }) = scheduler::stacks()
    else {
        return;
    };
    if let Some(left) = calling {
        let name = std::thread::current().name().unwrap_or("main").to_string();
        info!("{when}: stack of {name}: {left} bytes never used");
    }
    for (name, left) in registered {
        info!("{when}: stack of {name}: {left} bytes never used");
    }
    every_task(when);
}

/// Logs every task's stack high-water mark, in bytes never used: ESP-IDF's (IDLE0 and 1, ipc,
/// esp_timer, sys_evt, tiT for lwIP), the drivers' (usb_host, ESP-Hosted's sdio_* and rpc_*,
/// mdns), ours, the services' (`pthread`).
fn every_task(when: &str) {
    let mut list = scheduler::every_stack();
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

/// The heap free now, in bytes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Heap {
    pub internal: usize,
    pub psram: usize,
}

pub(crate) fn heap() -> Heap {
    Heap {
        internal: heap::Memory::Internal.free(),
        psram: heap::Memory::Psram.free(),
    }
}

/// The PSRAM free for the engines now, in bytes.
pub(crate) fn free_psram() -> usize {
    heap::Memory::Psram.free()
}
