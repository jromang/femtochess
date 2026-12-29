//! The internal I2C bus (SDA GPIO 11, SCL GPIO 9, I2C port 0), configured as M5Stack's factory
//! firmware configures it: its `i2c_bus_tools` (`components/m5stack_tools`, MIT) over Espressif's
//! `i2c_bus` component, at 400 kHz, with the internal pull-ups, each chip a scan finds registered
//! at 400 kHz (the clock is one of them).
//!
//! Under it is ESP-IDF's I2C master bus (ESP-IDF v6 has no other), created once and never
//! deleted. The shim creates it before the tools query the port, so ESP-IDF sees an
//! initialised port even on the first lookup. [`Bus::handle`] lends its `i2c_master_bus_handle_t`
//! to the power and expander drivers, `esp_lcd_touch` and `esp_codec_dev`. Each adds its own
//! devices at its own clock. The driver locks the bus for each transaction across tasks.
//! `i2c_bus`'s transactions give up after its `CONFIG_I2C_MS_TO_WAIT` (200) divided by the tick
//! period, which it passes as milliseconds: 20 ms at this firmware's 100 Hz tick.

use std::ffi::c_int;
use std::sync::{Mutex, OnceLock};

use esp_idf_svc::sys::{EspError, esp, i2c_master_bus_handle_t};

/// The bus's pins, port and clock (`m5_corep4_pinmap.h`).
const SDA: c_int = 11;
const SCL: c_int = 9;
const PORT: c_int = 0;
const HZ: u32 = 400_000;

mod raw {
    use std::ffi::c_int;

    use esp_idf_svc::sys::{esp_err_t, i2c_master_bus_handle_t};

    // `components/m5stack_tools/shim.cpp`.
    unsafe extern "C" {
        pub(super) fn fc_i2c_tools_init(sda: c_int, scl: c_int, hz: u32, port: c_int) -> esp_err_t;
        pub(super) fn fc_i2c_tools_scan() -> esp_err_t;
        pub(super) fn fc_i2c_tools_found(addr: u8) -> bool;
        pub(super) fn fc_i2c_read_word(addr: u8, reg: u8, bytes: *mut u8) -> esp_err_t;
        pub(super) fn fc_i2c_tools_master() -> i2c_master_bus_handle_t;
    }
}

/// The factory firmware's tools (the bus's and the clock's, `clock.rs`): one lock for all their
/// calls, the tools not being thread-safe.
static TOOLS: Mutex<()> = Mutex::new(());

/// Runs `call` under [`TOOLS`] (a poisoned lock is taken all the same: the tools hold no Rust
/// state).
pub(crate) fn locked<T>(call: impl FnOnce() -> T) -> T {
    let _guard = TOOLS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    call()
}

/// The bus, once created.
static BUS: OnceLock<Bus> = OnceLock::new();

/// The internal I2C bus.
#[derive(Debug)]
pub(crate) struct Bus(i2c_master_bus_handle_t);

// SAFETY: the handle is ESP-IDF's master bus, never deleted; the driver serialises the
// transactions of its devices under the bus's lock, from any task.
unsafe impl Send for Bus {}
// SAFETY: as above: the handle is only passed to the driver's thread-safe functions.
unsafe impl Sync for Bus {}

impl Bus {
    pub(crate) fn read_word(&self, addr: u8, reg: u8) -> Result<u16, EspError> {
        let mut bytes = [0; 2];
        // SAFETY: the tools are locked and the synchronous read writes exactly two bytes.
        locked(|| unsafe { esp!(raw::fc_i2c_read_word(addr, reg, bytes.as_mut_ptr())) })?;
        Ok(u16::from_be_bytes(bytes))
    }

    /// The bus, created on the first call (`set_i2c_config()` and `init()` of the factory
    /// firmware's tools); the error if it could not be created.
    pub(crate) fn get() -> Result<&'static Bus, EspError> {
        if let Some(bus) = BUS.get() {
            return Ok(bus);
        }
        // SAFETY: the shim's functions, under the tools' lock.
        let handle = locked(|| unsafe {
            esp!(raw::fc_i2c_tools_init(SDA, SCL, HZ, PORT))?;
            Ok::<_, EspError>(raw::fc_i2c_tools_master())
        })?;
        if handle.is_null() {
            return Err(EspError::from_infallible::<{ esp_idf_svc::sys::ESP_FAIL }>());
        }
        Ok(BUS.get_or_init(|| Bus(handle)))
    }

    /// The bus's handle, for the C drivers: it stays valid for the program's life.
    pub(crate) fn handle(&self) -> i2c_master_bus_handle_t {
        self.0
    }

    /// Scans the bus as the factory firmware does (`scan_and_add_i2c_bus_devices()`: each chip
    /// that answers is registered); the addresses registered so far.
    pub(crate) fn scan(&self) -> Result<Vec<u8>, EspError> {
        // SAFETY: the shim's functions, under the tools' lock.
        locked(|| unsafe {
            esp!(raw::fc_i2c_tools_scan())?;
            Ok((1..0x7F).filter(|&a| raw::fc_i2c_tools_found(a)).collect())
        })
    }
}
