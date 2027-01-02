//! FreeRTOS runs the application on the first core and the engines and voice on the second: a
//! thread is one of the application's ([`ThreadClass`]) or of the board's own ([`Driver`]), and one
//! table has the core, the priority and the stack of each (`femtochess_board_logic::threads`). The
//! board reports the stacks' high-water marks and the free heap.
//!
//! The engines' second core is theirs: the task watchdog does not watch that core's idle task
//! (`CONFIG_ESP_TASK_WDT_CHECK_IDLE_TASK_CPU1=n`, `sdkconfig.defaults`).
//!
//! Not started here: NimBLE's host task (`nimble_host`, by ESP-IDF's NimBLE port at the bring-up's
//! step 19: the first core, priority 21, `CONFIG_BT_NIMBLE_HOST_TASK_STACK_SIZE`); the threads
//! Gaia starts from its own (`gaia-helper`: each search's helper, `femtochess_gaia::HELPER_STACK`;
//! gaiachess's reporter, 64 KB), which take the settings `gaia` leaves them.

use std::thread::JoinHandle;

use esp_idf_svc::hal::cpu;
use esp_idf_svc::hal::task::thread::{MallocCap, ThreadSpawnConfiguration};
pub(crate) use femtochess_board_logic::threads::Driver;
use femtochess_board_logic::threads::{Build, Core, Memory, Settings};
use femtochess_platform::{ThreadClass, Threads};
use log::{info, warn};

use crate::ffi::heap;
use crate::ffi::scheduler::{self, Stacks};

/// Gaia starts a thread per search. A leaked thread handle gradually exhausts the internal
/// RAM shared with the DMA buffers, even when the thread's own stack is in PSRAM.
#[cfg(any(feature = "emu", feature = "board-bench"))]
pub(crate) fn check_threads() {
    const FINISHED: usize = 40;
    let run = || match AppThreads.spawn(ThreadClass::LichessAnalysis, Box::new(|| ())) {
        Ok(thread) => thread.join().is_ok(),
        Err(error) => {
            warn!("thread probe: {error}");
            false
        }
    };
    // Warm up the scheduler before taking the baseline.
    let first = run();
    let before = heap::Memory::Internal.free();
    let dma = heap::Memory::Dma.free();
    let all = first && (0..FINISHED).all(|_| run());
    let left = before.saturating_sub(heap::Memory::Internal.free());
    info!("threads: {FINISHED} ended ({all}), {left} bytes of internal RAM not given back");
    info!("threads: DMA free {dma} -> {}", heap::Memory::Dma.free());
}

const BUILD: Build = Build {
    gaia_stack: femtochess_gaia::STACK,
    large_l2: cfg!(esp_idf_cache_l2_cache_256kb),
};

const _: () = assert!(
    BUILD.keeps_the_flash_reachable(),
    "a thread that may write the flash has its stack in internal RAM"
);

/// Starts `run` on a thread of the board's own.
pub(crate) fn spawn(
    driver: Driver,
    run: Box<dyn FnOnce() + Send>,
) -> std::io::Result<JoinHandle<()>> {
    start(BUILD.driver(driver), run)
}

/// Starts `run` on a thread with `settings`, told of by [`report`] while it runs.
fn start(settings: Settings, run: Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>> {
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
        pin_to_core: settings.core.map(|core| match core {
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

/// What the DMA of the drivers needs at the least, in bytes: some 45 KB are left while the board
/// works (`docs/book/board/memory.md`).
const DMA_LOW: usize = 16 * 1024;

/// The application's threads, by their class.
#[derive(Debug)]
pub(crate) struct AppThreads;

pub(crate) const HASH_MIB: usize = if cfg!(packed_assets) {
    1
} else {
    femtochess_gaia::HASH_MB
};

impl femtochess_platform::EngineMemory for AppThreads {
    fn admit(
        &self,
        load: femtochess_platform::EngineLoad,
    ) -> Result<(), femtochess_platform::Shortage> {
        let ram = heap::Memory::Psram;
        femtochess_board_logic::heap::admit_engine(load, HASH_MIB, ram.free(), ram.largest())
    }
}

impl Threads for AppThreads {
    fn spawn(
        &self,
        class: ThreadClass,
        run: Box<dyn FnOnce() + Send>,
    ) -> std::io::Result<JoinHandle<()>> {
        start(BUILD.application(class), run)
    }
}

/// On the dual-core P4, uxTaskGetSystemState scans the stacks with the
/// kernel critical section held. The LCD needs an interrupt to restart
/// DMA every 16 ms. Keep that scan and the heap walk out of the UI loop and startup screen.
pub(crate) fn report_live(when: &str) {
    let free = heap();
    let dma = heap::Memory::Dma.free();
    femtochess_app::diagnostics::memory(free.internal, dma, free.psram);
    if cfg!(any(feature = "emu", feature = "stack-report")) {
        report(when);
    } else {
        if dma < DMA_LOW {
            warn!(
                "{when}: little internal RAM is left for the DMA: Wi-Fi, the card or the sound may fail"
            );
        }
        info!(
            "{when}: internal RAM {} KB free, {} KB of it for the DMA (lowest {} KB), PSRAM {} KB free",
            free.internal / 1024,
            dma / 1024,
            heap::Memory::Dma.lowest() / 1024,
            free.psram / 1024
        );
    }
}

/// Logs the free heap (internal RAM and PSRAM: now, at its lowest since the boot, its largest
/// block) and the stacks' high-water marks: the calling task's and the threads' started here.
pub(crate) fn report(when: &str) {
    for (what, memory) in [
        ("internal RAM", heap::Memory::Internal),
        ("internal RAM for the DMA", heap::Memory::Dma),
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
