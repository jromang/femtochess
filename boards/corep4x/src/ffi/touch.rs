//! The touch panel's driver, through `components/m5stack_display/femtochess_display/shim.c`, which
//! refuses a call that comes before its set-up.

use std::ffi::c_int;

use esp_idf_svc::sys::{EspError, esp_err_t, i2c_master_bus_handle_t};

use super::i2c::Bus;

unsafe extern "C" {
    fn fc_touch_start(bus: i2c_master_bus_handle_t, timeout_ms: u32, step: *mut c_int)
    -> esp_err_t;
    fn fc_touch_interrupts() -> u32;
    fn fc_touch_interrupt_level() -> c_int;
    fn fc_touch_read(count: *mut u8, x: *mut u16, y: *mut u16) -> esp_err_t;
}

/// The set-up that failed, and at which of the shim's steps.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StartError {
    pub step: c_int,
    pub error: EspError,
}

/// Sets the panel on `bus` up, once.
pub(crate) fn start(bus: &Bus, timeout_ms: u32) -> Result<(), StartError> {
    let mut step = 0;
    // SAFETY: the bus handle is ESP-IDF's master bus, valid for the program's life; the shim
    // writes `step`, and refuses a second call.
    let code = unsafe { fc_touch_start(bus.handle(), timeout_ms, &raw mut step) };
    EspError::convert(code).map_err(|error| StartError { step, error })
}

/// The interrupts counted so far.
pub(crate) fn interrupts() -> u32 {
    // SAFETY: an atomic read of the shim's counter.
    unsafe { fc_touch_interrupts() }
}

/// Its interrupt line's level: high when idle.
pub(crate) fn interrupt_level() -> bool {
    // SAFETY: reads a GPIO's level.
    unsafe { fc_touch_interrupt_level() != 0 }
}

/// What the panel reports: how many fingers, and where the first is.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Report {
    pub fingers: u8,
    pub x: u16,
    pub y: u16,
}

pub(crate) fn read() -> Result<Report, EspError> {
    let mut report = Report::default();
    // SAFETY: the shim writes the three values, valid for the call; it checks that the panel was
    // set up.
    let code = unsafe {
        fc_touch_read(
            &raw mut report.fingers,
            &raw mut report.x,
            &raw mut report.y,
        )
    };
    EspError::convert(code).map(|()| report)
}
