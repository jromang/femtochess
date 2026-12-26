//! UART1, which the emulator bridges to a socket of the PC's (the `emu` feature).

use std::io;
use std::time::Duration;

use esp_idf_svc::sys::{
    self, EspError, esp, uart_config_t, uart_hw_flowcontrol_t_UART_HW_FLOWCTRL_DISABLE,
    uart_parity_t_UART_PARITY_DISABLE, uart_port_t, uart_stop_bits_t_UART_STOP_BITS_1,
    uart_word_length_t_UART_DATA_8_BITS,
};

const PORT: uart_port_t = 1;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pins {
    pub tx: i32,
    pub rx: i32,
}

/// UART1's driver, installed: for ever.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Uart(());

impl Uart {
    /// Installs the driver, once, at `baud` 8N1, with a receive buffer of `receive` bytes.
    pub(crate) fn install(pins: Pins, baud: i32, receive: i32) -> Result<Uart, EspError> {
        let config = uart_config_t {
            baud_rate: baud,
            data_bits: uart_word_length_t_UART_DATA_8_BITS,
            parity: uart_parity_t_UART_PARITY_DISABLE,
            stop_bits: uart_stop_bits_t_UART_STOP_BITS_1,
            flow_ctrl: uart_hw_flowcontrol_t_UART_HW_FLOWCTRL_DISABLE,
            ..Default::default()
        };
        // SAFETY: UART1, which nothing else uses: its parameters (a valid configuration), its
        // pins, then its driver with a receive buffer and no queue. ESP-IDF refuses a second one.
        unsafe {
            esp!(sys::uart_param_config(PORT, &raw const config))?;
            // `uart_set_pin` is a macro of ESP-IDF v6's, for this function: no RTS, CTS, DTR, DSR.
            esp!(sys::_uart_set_pin6(PORT, pins.tx, pins.rx, -1, -1, -1, -1))?;
            esp!(sys::uart_driver_install(
                PORT,
                receive,
                0,
                0,
                std::ptr::null_mut(),
                0
            ))?;
        }
        Ok(Uart(()))
    }

    /// Writes `bytes` and waits for them to be sent, `timeout` at most.
    pub(crate) fn write(self, bytes: &[u8], timeout: Duration) -> io::Result<()> {
        // SAFETY: the driver copies `bytes`, valid for the call, into its transmit FIFO.
        let written = unsafe { sys::uart_write_bytes(PORT, bytes.as_ptr().cast(), bytes.len()) };
        if usize::try_from(written).ok() != Some(bytes.len()) {
            let of = bytes.len();
            return Err(io::Error::other(format!("{written} of {of} bytes written")));
        }
        // SAFETY: a wait on the driver, installed (`self`).
        esp!(unsafe { sys::uart_wait_tx_done(PORT, ticks(timeout)) }).map_err(io::Error::other)
    }

    /// What came, into `buf`: one byte waited for, `timeout` at most, then what came with it (the
    /// driver's read would wait for the whole buffer).
    pub(crate) fn read(self, buf: &mut [u8], timeout: Duration) -> usize {
        let Some((first, rest)) = buf.split_first_mut() else {
            return 0;
        };
        // SAFETY: the driver, installed (`self`), writes at most one byte into `first`.
        let read =
            unsafe { sys::uart_read_bytes(PORT, (&raw mut *first).cast(), 1, ticks(timeout)) };
        if read <= 0 {
            return 0;
        }
        let mut more = 0;
        // SAFETY: a query of the driver, written into `more`.
        unsafe { sys::uart_get_buffered_data_len(PORT, &raw mut more) };
        let more = more.min(rest.len());
        if more == 0 {
            return 1;
        }
        // SAFETY: the driver writes at most `more` bytes, within `rest`.
        let read = unsafe { sys::uart_read_bytes(PORT, rest.as_mut_ptr().cast(), more as u32, 0) };
        1 + usize::try_from(read).unwrap_or(0)
    }
}

/// FreeRTOS ticks for a duration, at least one.
fn ticks(duration: Duration) -> u32 {
    let ms = u32::try_from(duration.as_millis()).unwrap_or(u32::MAX);
    (ms / (1000 / sys::configTICK_RATE_HZ)).max(1)
}
