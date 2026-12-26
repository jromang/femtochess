//! FreeRTOS runs the application on the first core and the engines and voice on the second.
//! Gaia, voice and update threads use PSRAM stacks. The default 256 KiB L2 also moves the
//! engine's stack to PSRAM. The board reports stack high-water marks and the free heap.
//!
//! | Thread | Core | Priority | Stack |
//! |---|---|---|---|
//! | `app` (the screen, the session, the card, the small engines built) | 0 | 5 (ESP-IDF's default for threads) | [`APP_STACK`] |
//! | `engine` (Maia read and playing, a vintage machine, the provisional engine) | 1 | 1 (above the idle task only) | [`ENGINE_STACK`] |
//! | `gaia` (Gaia built and searching, the opponent's or the analysing one's) | 1 | 1 | [`GAIA_STACK`], in PSRAM |
//! | `gaia-helper` (started from `gaia`: each search's helper, gaiachess's reporter) | 1 | 1 | theirs: 32 KB and 64 KB, in PSRAM |
//! | `load` (the openings' names read during the start, then gone) | 1 | 2 | [`LOAD_STACK`], in PSRAM |
//! | `assets` (the fonts and tables unpacked while the drivers start, then gone) | 1 | 5 | 32 KB |
//! | `voice` (the voice's clips decoded, `femtochess_audio::player`) | 1 | [`VOICE_PRIORITY`] | [`VOICE_STACK`], in PSRAM |
//! | `board-reader` (the e-board's link, `usb.rs`; a Bluetooth board's, `ble.rs`) | 0 | 6 | 16 KB |
//! | `touch` (the touch panel read, its touches queued for `app`, `touch.rs`) | 0 | 6 | 6 KB |
//! | `sound` (the samples to the codec, the amplifier, `audio.rs`) | 0 | 7 | 8 KB |
//! | `radio` (the C6 module, Wi-Fi and Bluetooth LE brought up, `net.rs`, `ble.rs`; ends after) | 0 | 5 | 12 KB |
//! | `improv` (Improv Serial on the USB console, `improv.rs`) | 0 | 4 | 8 KB |
//! | `web` (the local browser service, `femtochess_web`) | 0 | 5 | 48 KB, in PSRAM |
//! | `update` (the releases checked and downloaded, `femtochess_update`) | 0 | 5 | [`UPDATE_STACK`], in PSRAM |
//!
//! The sizes are guesses until the board reports its high-water marks ([`report`]: ours by name,
//! then every task's, ESP-IDF's and the drivers' among them).
//!
//! The engines' second core is theirs: an engine at work keeps it busy, and its idle task does not
//! run then; the task watchdog does not watch that core's idle task
//! (`CONFIG_ESP_TASK_WDT_CHECK_IDLE_TASK_CPU1=n`, `sdkconfig.defaults`).
//!
//! Not started here: NimBLE's host task (`nimble_host`, by ESP-IDF's NimBLE port at the bring-up's
//! step 19: the first core, priority 21, `CONFIG_BT_NIMBLE_HOST_TASK_STACK_SIZE`); the threads
//! Gaia starts from its own (`gaia-helper`: each search's helper, `femtochess_gaia::HELPER_STACK`;
//! gaiachess's reporter, 64 KB), which take the settings `gaia` leaves them; and the services'
//! threads (Lichess and each of its streams, Wi-Fi, the set-up page's clients, the computers),
//! which std starts without a size: ESP-IDF's default for threads,
//! `CONFIG_PTHREAD_TASK_STACK_SIZE_DEFAULT` (16 KB, for TLS), named `pthread` among the tasks.

use std::ffi::CStr;
use std::thread::JoinHandle;

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::task::thread::{MallocCap, ThreadSpawnConfiguration};
use femtochess_platform::{GAIA_THREAD, LOAD_THREAD, Threads, UPDATE_THREAD, VOICE_THREAD};
use log::info;

use crate::ffi::heap::Memory;
use crate::ffi::scheduler::{self, Stacks};

/// The application's stack: Slint's drawing, the session, the small engines built (a machine's
/// ROM unpacked).
pub(crate) const APP_STACK: usize = 96 * 1024;
/// An engine's stack: Maia's weights read and its inference (its buffers are on the heap: 5 KB of
/// stack on the PC with the firmware's optimisation), a vintage machine's emulation and its
/// snapshots. With a 256 KiB L2 the Ethernet DMA buffers leave too little
/// contiguous internal RAM for this stack. Like Gaia, the engine can read
/// the card and compute from PSRAM. Flash updates run on the app thread.
pub(crate) const ENGINE_STACK: usize = 64 * 1024;
/// Gaia's stack: Gaia's construction (its per-thread data built on the stack) and its searches
/// (`femtochess_gaia::STACK`: 466 KB and up to 320 KB measured, 735 KB for the deepest search
/// it allows), and the endgame tables' probes before them (130 KB, on the PC with the firmware's
/// optimisation). In PSRAM, where Gaia's 15 MB are, and only while Gaia is there; the thread
/// never writes the flash.
pub(crate) const GAIA_STACK: usize = femtochess_gaia::STACK;
/// The settings of the threads `gaia` starts (each search's helper, gaiachess's reporter), which
/// they pass on: Gaia's core and priority, their stacks (their own sizes) in PSRAM.
const GAIA_CHILDREN: &CStr = c"gaia-helper";
/// The voice's stack: `opus-pure`'s decoder keeps its buffers on the stack, 37 KB deep on the PC
/// with the firmware's optimisation (`opt-level = "s"`, fat LTO; 41 to 53 KB with others), and
/// a margin. In PSRAM, where it costs nothing of the scarce internal RAM: the thread reads the
/// card and decodes, never writes the flash (which turns the caches off), as ESP-IDF requires of
/// a stack there (`CONFIG_FREERTOS_TASK_CREATE_ALLOW_EXT_MEM`, on by default).
pub(crate) const VOICE_STACK: usize = 64 * 1024;
/// The start's reading thread, in PSRAM too: gone once the start is over.
const LOAD_STACK: usize = 64 * 1024;
/// The voice's priority on the second core: above the engines and the threads ESP-IDF places on
/// either core at 5 (Gaia's search, the services'), which it holds up while it decodes a
/// sentence (some 0.2 s), so that a search does not hold the voice up; the first core, the
/// application's, is left alone.
pub(crate) const VOICE_PRIORITY: u8 = 6;

/// The updates' stack: a release's manifest checked (its Ed25519 signature, its JSON), each file
/// streamed to the card with its SHA-256, over HTTPS on the board (the HTTP client runs on this
/// thread: mbedTLS's handshake, some 6 KB more). Under esp-emu, over plain HTTP, 12.8 KB of 16 KB
/// were used (#58); twice that, in PSRAM, where it costs no internal RAM: the thread reads the
/// network and writes the card, never the flash (which turns the caches off).
pub(crate) const UPDATE_STACK: usize = 32 * 1024;

/// Starts `run` on a thread named `name`, on `core`, at `priority`, with a stack of `stack`
/// bytes in internal RAM, told of by [`report`] while it runs.
pub(crate) fn spawn(
    name: &'static CStr,
    core: Core,
    priority: u8,
    stack: usize,
    run: Box<dyn FnOnce() + Send>,
) -> std::io::Result<JoinHandle<()>> {
    spawn_in(name, core, priority, stack, MallocCap::Internal, None, run)
}

/// The same, with the stack in PSRAM: for a thread that never writes the flash.
pub(crate) fn spawn_in_psram(
    name: &'static CStr,
    core: Core,
    priority: u8,
    stack: usize,
    run: Box<dyn FnOnce() + Send>,
) -> std::io::Result<JoinHandle<()>> {
    spawn_in(name, core, priority, stack, MallocCap::Spiram, None, run)
}

/// Starts `run` with its stack in `memory`; the threads it starts (`children`: their name), if
/// any, on its core at its priority with their stacks in the same memory, and so on down.
fn spawn_in(
    name: &'static CStr,
    core: Core,
    priority: u8,
    stack: usize,
    memory: MallocCap,
    children: Option<&'static CStr>,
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
            if let Some(children) = children {
                // This thread's settings for the threads it starts, which they inherit. Their
                // sizes are theirs (std always gives ESP-IDF one).
                let settings = ThreadSpawnConfiguration {
                    name: Some(children),
                    stack_size: CHILD_STACK,
                    priority,
                    inherit: true,
                    pin_to_core: Some(core),
                    stack_alloc_caps: memory | MallocCap::Cap8bit,
                };
                if let Err(e) = settings.set() {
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

/// The stack ESP-IDF's settings name for a child thread: std gives every thread its own size, so
/// it only has to be one ESP-IDF accepts.
const CHILD_STACK: usize = 16 * 1024;

/// The application's threads, by their name: the voice's on the second core above the engines,
/// its stack in PSRAM; Gaia's on the second core, under everything else, its stack and its
/// threads' in PSRAM; the updates' on the first core, with the network's services, its stack in
/// PSRAM; another
/// engine's on the second core, under everything else.
#[derive(Debug)]
pub(crate) struct AppThreads;

impl Threads for AppThreads {
    fn spawn(&self, name: &str, run: Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>> {
        match name {
            VOICE_THREAD => spawn_in_psram(c"voice", Core::Core1, VOICE_PRIORITY, VOICE_STACK, run),
            LOAD_THREAD => spawn_in_psram(c"load", Core::Core1, 2, LOAD_STACK, run),
            femtochess_platform::WEB_THREAD => {
                spawn_in_psram(c"web", Core::Core0, 5, 48 * 1024, run)
            }
            UPDATE_THREAD => spawn_in_psram(c"update", Core::Core0, 5, UPDATE_STACK, run),
            GAIA_THREAD => spawn_in(
                c"gaia",
                Core::Core1,
                1,
                GAIA_STACK,
                MallocCap::Spiram,
                Some(GAIA_CHILDREN),
                run,
            ),
            #[cfg(esp_idf_cache_l2_cache_256kb)]
            femtochess_platform::ENGINE_THREAD => {
                spawn_in_psram(c"engine", Core::Core1, 1, ENGINE_STACK, run)
            }
            _ => spawn(c"engine", Core::Core1, 1, ENGINE_STACK, run),
        }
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
    for (what, memory) in [("internal RAM", Memory::Internal), ("PSRAM", Memory::Psram)] {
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
        internal: Memory::Internal.free(),
        psram: Memory::Psram.free(),
    }
}

/// The PSRAM free for the engines now, in bytes.
pub(crate) fn free_psram() -> usize {
    Memory::Psram.free()
}
