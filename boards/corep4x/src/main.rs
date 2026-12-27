//! FemtoChess on the M5Stack CoreP4X: the whole application (`femtochess-app`, the simulator's)
//! and the board's drivers.
//!
//! At boot: Improv Serial on the USB console (`improv.rs`), then the application's thread, whose
//! stages are `start.rs`'s: the engines' kernels installed; the board's bring-up (`board.rs`: the
//! I2C bus, the power management chip and the I/O expander, the rails, the SD card, the clock and
//! the system's time from it, the LCD and the touch panel), each step logged, the C6 module and
//! Wi-Fi started on a thread of their own once their rail is on (`net.rs`); the install mode
//! (`install.rs`, #58), when the application asked for a new firmware's install or the starts before
//! this one crashed: the radio then waits, and the new firmware is written over the running one, the
//! board restarting; the first screen, then the backlight (`display.rs`); the USB host for the
//! e-board and the e-board's reader (`usb.rs`); the sound's codec (`audio.rs`, and its thread when
//! the application opens the loudspeaker); the C6 module's outcome (step 18: Wi-Fi, HTTPS, the local
//! network, SNTP) and Bluetooth LE's on the same module (step 19, `ble.rs`: the Pegasus emulation for
//! phone apps, Chessnut boards for the e-board's reader); then the application: the card read, the
//! engine of the preferences built, the game in progress from the NVS, the network's services. The
//! interface's loop (`interface.rs`) then gives it the touches (read on a thread of their own,
//! `touch.rs`), a turn, and the screen when it changed.
//!
//! What the board lacks is declared absent (`start.rs`, its capabilities), and the application does
//! without. The microphones serve the voice recorder (`recorder.rs`, #104), which runs in the
//! application's place when the settings asked for it, the board restarted. What it has but did not
//! start is declared failed, and the screens grey what needs it with the reason (the radio module or
//! the sound chip that did not start…); the preferences that need it are kept for the next start.
//! Without the C6 module (its link or Wi-Fi failed), Ethernet still serves the network. Without
//! Bluetooth (its firmware without it, or NimBLE not in sync with it) no Pegasus emulation and no
//! Bluetooth boards. Without the USB host (its start failed) there is no e-board link, neither on the
//! USB port nor over Bluetooth: the board is lost from the start. Without the LCD (its set-up failed)
//! the screen is drawn into memory, and without the touch panel no touch reaches it; without the
//! codec (its set-up failed) the application is silent; without the card (none in the slot, or it
//! failed to mount), the provisional engine plays with the default preferences and nothing is saved.
//!
//! The calls to ESP-IDF and to C are `ffi`'s; the drivers over them decide what to call and what to
//! say of it.

#![cfg_attr(
    feature = "emu",
    expect(
        dead_code,
        reason = "the USB e-board's reader and the Bluetooth boards it looks for (`emu.rs`)"
    )
)]

mod assets;
mod audio;
mod ble;
mod board;
#[cfg(feature = "board-bench")]
mod board_bench;
mod clock;
mod crash;
mod display;
#[cfg(feature = "emu")]
mod emu;
#[cfg(any(feature = "emu", feature = "faults"))]
mod fault;
#[expect(
    unsafe_code,
    reason = "the calls to ESP-IDF, to our C components and to the assembly"
)]
mod ffi;
mod hosted;
mod https;
mod improv;
mod install;
mod interface;
#[expect(unsafe_code, reason = "the entry into the code that the JITs publish")]
mod jit;
mod localnet;
mod net;
mod nvs;
#[cfg(feature = "pie-check")]
mod pie_check;
mod recorder;
mod sdcard;
mod sha;
mod start;
mod tasks;
mod touch;
mod update;
mod usb;
mod wifi;

use log::{error, info, warn};

use crate::ffi::heap::PsramFirst;
use crate::ffi::system::{self, DataCache};
use crate::tasks::Driver;

/// Where the SD card is mounted.
const SD: &str = "/sdcard";

type Error = Box<dyn std::error::Error>;

/// Rust's allocations in PSRAM first, the internal RAM left to the stacks and the drivers.
#[global_allocator]
static HEAP: PsramFirst = PsramFirst;

fn main() {
    esp_idf_svc::sys::link_patches();
    use esp_idf_svc::log::{EspIdfLogFilter, EspLogger};
    use femtochess_app::diagnostics::{self, Console};
    static LOGGER: Console<EspLogger> = Console(EspLogger::new(EspIdfLogFilter::new()));
    diagnostics::start();
    match log::set_logger(&LOGGER) {
        Ok(()) => LOGGER.0.filter().initialize(),
        Err(error) => eprintln!("console logger unavailable: {error}"),
    }
    match system::start_data_cache() {
        DataCache::Watched => {
            info!("L1 data cache: boot mode 0, mode 2 with both stall monitors enabled");
        }
        DataCache::Mode0 => info!("L1 data cache: staying in mode 0"),
        DataCache::Unexpected => warn!("L1 data cache: unexpected boot mode, requested mode 0"),
    }
    info!("FemtoChess {} on the CoreP4X", update::VERSION);
    #[cfg(any(feature = "emu", feature = "faults"))]
    fault::announce();
    let (last_crash, progress) = crash::open();
    ffi::heap::log_failures();
    // The installer's questions over USB answered from the start.
    let console = improv::start();
    tasks::report("boot");
    // With a stack of its own size (the main task's is set by ESP-IDF's configuration).
    let app = tasks::spawn(
        Driver::App,
        Box::new(move || {
            // Without the application the screen would stay as it is until the power goes: a crash
            // tells why, and the next start may do better.
            let Err(e) = start::run(console, last_crash, progress);
            crash::stop(&e);
        }),
    );
    match app {
        Ok(thread) => {
            let _ = thread.join();
        }
        Err(e) => error!("no thread for the application: {e}"),
    }
}
