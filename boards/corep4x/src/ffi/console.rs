//! The USB console (USB-Serial-JTAG), read and written through ESP-IDF's driver.

use std::time::Duration;

use esp_idf_svc::sys::{self, EspError, esp};

/// The console's driver, installed: for ever.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Console(());

impl Console {
    /// Installs the driver, once, with buffers of `send` and `receive` bytes, and has the console's
    /// output go through it.
    pub(crate) fn install(send: u32, receive: u32) -> Result<Console, EspError> {
        let mut config = sys::usb_serial_jtag_driver_config_t {
            tx_buffer_size: send,
            rx_buffer_size: receive,
        };
        // SAFETY: a complete configuration, read during the call; ESP-IDF refuses a second driver.
        esp!(unsafe { sys::usb_serial_jtag_driver_install(&raw mut config) })?;
        // SAFETY: switches the console's USB-Serial-JTAG output to the driver just installed.
        unsafe { sys::usb_serial_jtag_vfs_use_driver() };
        Ok(Console(()))
    }

    /// What came, into `buf`, waiting at most `wait`: its length, 0 when nothing came.
    pub(crate) fn read(self, buf: &mut [u8], wait: Duration) -> usize {
        // SAFETY: the driver is installed (`self`); it writes at most `buf.len()` bytes.
        let n = unsafe {
            sys::usb_serial_jtag_read_bytes(buf.as_mut_ptr().cast(), buf.len() as u32, ticks(wait))
        };
        usize::try_from(n).unwrap_or(0).min(buf.len())
    }

    /// Writes `bytes` whole, or not at all when the driver's buffer has no room within `wait`.
    pub(crate) fn write(self, bytes: &[u8], wait: Duration) {
        // SAFETY: the driver is installed (`self`); it copies `bytes` into its buffer.
        unsafe {
            sys::usb_serial_jtag_write_bytes(bytes.as_ptr().cast(), bytes.len(), ticks(wait))
        };
    }
}

/// `duration` in FreeRTOS ticks (at least one).
fn ticks(duration: Duration) -> u32 {
    (duration.as_millis() as u32 * sys::configTICK_RATE_HZ / 1000).max(1)
}
