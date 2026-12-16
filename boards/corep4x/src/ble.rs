//! Bluetooth LE (#51): NimBLE's host on the P4, the C6 module's controller through ESP-Hosted's
//! HCI transport over the same SDIO link as Wi-Fi; the bring-up's step 19. Through our C interface
//! to NimBLE, `components/femtochess_ble/shim.c`.
//!
//! - [`bring_up`], on the radio's thread once the module's link is up (step 18): the module's
//!   controller initialised and enabled by ESP-Hosted's requests, NimBLE's host started with the
//!   Pegasus's service and in sync with the controller, our address and the controller's version.
//!   [`finish`], on the application's thread: advertising started, step 19 logged.
//! - [`Uart`]: the platform's [`BleUart`], the Pegasus emulation for phone apps (the Nordic UART
//!   service, the name and the UUIDs of `femtochess_eboard_proto::pegasus`).
//!
//! `esp32-nimble` (crates.io, 0.14) is not used: it does not fit a host-only stack. Its
//! `BLEDevice::init()` calls the controller's own functions (`esp_bt_controller_mem_release()`,
//! and `esp_ble_tx_power_set()` for its power levels), which ESP-IDF declares in the controller's
//! `esp_bt.h`, absent for the ESP32-P4 (it has no radio); it never starts the C6's controller
//! (ESP-Hosted's requests); it waits for the sync for ever, which would block the boot when the
//! module has no Bluetooth; and it initialises the NVS itself, erasing it on some errors, where
//! the game in progress and the secrets live. esp-idf-svc's own NimBLE wrapper is left out of
//! builds for the ESP32-P4 for the same reason (its `ble` module needs the chip's modem).

use std::ffi::{CString, c_int};
use std::fmt;
use std::time::{Duration, Instant};

use esp_idf_svc::sys::{
    ESP_ERR_INVALID_STATE, ESP_OK, EspError, MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM,
    heap_caps_get_free_size,
};
use femtochess_eboard_proto::pegasus;
use femtochess_platform::{BleEvent, BleUart};
use log::{debug, warn};

use crate::board;

/// The bring-up's step.
pub const STEP: u8 = 19;
pub const WHAT: &str = "Bluetooth LE (NimBLE, the C6 module's controller over ESP-Hosted's HCI)";

/// How long NimBLE may take to sync with the controller once its host runs (it sends the
/// controller a dozen commands: a fraction of a second over SDIO).
const SYNC_WAIT: Duration = Duration::from_secs(5);

/// The largest message of the shim's (`FC_BLE_MESSAGE`: ATT's largest value).
const MESSAGE: usize = 512;

/// The phone's events, as `shim.c` numbers them (each message's first byte).
mod uart {
    pub const CONNECTED: u8 = 1;
    pub const DISCONNECTED: u8 = 2;
    pub const RECEIVED: u8 = 3;
}

mod ffi {
    use std::ffi::{c_char, c_int};

    use esp_idf_svc::sys::esp_err_t;

    /// The controller (`fc_ble_info_t`).
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Info {
        pub address: [u8; 6],
        pub address_type: u8,
        pub hci_version: u8,
        pub hci_revision: u16,
        pub lmp_version: u8,
        pub manufacturer: u16,
        pub lmp_subversion: u16,
        pub preferred_mtu: u16,
    }

    // `components/femtochess_ble/shim.c`.
    unsafe extern "C" {
        pub fn fc_ble_controller_start(step: *mut c_int) -> esp_err_t;
        pub fn fc_ble_host_start(
            name: *const c_char,
            service: *const c_char,
            rx: *const c_char,
            tx: *const c_char,
            sync_ms: u32,
            step: *mut c_int,
            resets: *mut c_int,
            reason: *mut c_int,
        ) -> esp_err_t;
        pub fn fc_ble_info(info: *mut Info) -> esp_err_t;
        pub fn fc_ble_dropped() -> u32;
        pub fn fc_ble_uart_advertise(rc: *mut c_int) -> esp_err_t;
        pub fn fc_ble_uart_poll(buf: *mut u8, cap: usize) -> usize;
        pub fn fc_ble_uart_notify(
            data: *const u8,
            len: usize,
            mtu: *mut u16,
            rc: *mut c_int,
        ) -> esp_err_t;
    }
}

/// NimBLE's reset reason for a controller that does not answer (`BLE_HS_ETIMEOUT_HCI`).
const HCI_TIMEOUT: c_int = 19;

/// What the radio's thread brought up.
pub struct Up {
    info: Result<ffi::Info, EspError>,
    /// From the controller's start to NimBLE's sync.
    synced: Duration,
    took: Duration,
    /// Internal RAM and PSRAM taken meanwhile, in bytes (other threads allocate too: roughly).
    internal: isize,
    psram: isize,
}

impl fmt::Debug for Up {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Up")
            .field("took", &self.took)
            .finish_non_exhaustive()
    }
}

/// Bluetooth LE ready for the application: the Pegasus emulation.
pub struct Ready {
    pub uart: Uart,
}

fn free(caps: u32) -> isize {
    // SAFETY: a read-only query of ESP-IDF's heap, callable from any task.
    unsafe { heap_caps_get_free_size(caps) as isize }
}

/// The C6 module's controller and NimBLE's host, on the radio's thread once the module's link is
/// up: the controller initialised and enabled (ESP-Hosted's requests), NimBLE's port, the Pegasus's
/// service and the name, the host's task, its sync with the controller (up to [`SYNC_WAIT`]); our
/// address and the controller's version. Advertising waits for [`finish`].
pub fn bring_up() -> Result<Up, String> {
    let started = Instant::now();
    let (internal, psram) = (free(MALLOC_CAP_INTERNAL), free(MALLOC_CAP_SPIRAM));
    let mut step = 0;
    // SAFETY: ESP-Hosted's requests to the module, its link up (net.rs); they block this thread
    // only (5 s at most each).
    let code = unsafe { ffi::fc_ble_controller_start(&mut step) };
    if let Err(e) = EspError::convert(code) {
        return Err(match step {
            1 => format!(
                "the module's controller did not start (ESP-Hosted's request to initialise it: \
                 {e}): the module's firmware without Bluetooth, or older than ESP-Hosted 2.5.2 \
                 (the request unknown); an update of its firmware would bring it"
            ),
            _ => format!(
                "the module's controller initialised, not enabled (ESP-Hosted's request: {e})"
            ),
        });
    }
    let controller = started.elapsed();
    let text = |s: &str| CString::new(s).map_err(|_| format!("{s:?}: not a C string"));
    let name = text(pegasus::DEFAULT_NAME)?;
    let service = text(pegasus::SERVICE_UUID)?;
    let rx = text(pegasus::RX_UUID)?;
    let tx = text(pegasus::TX_UUID)?;
    let (mut resets, mut reason) = (0, 0);
    // SAFETY: the strings are zero-ended and outlive the call (the shim copies the name and parses
    // the UUIDs); the shim writes the three numbers. Called once.
    let code = unsafe {
        ffi::fc_ble_host_start(
            name.as_ptr(),
            service.as_ptr(),
            rx.as_ptr(),
            tx.as_ptr(),
            SYNC_WAIT.as_millis() as u32,
            &mut step,
            &mut resets,
            &mut reason,
        )
    };
    if let Err(e) = EspError::convert(code) {
        return Err(match step {
            1 => format!("no memory for NimBLE's buffers ({e})"),
            2 => format!("NimBLE's port: {e}"),
            3 => format!("the Pegasus service's UUIDs: {e}"),
            4 => format!("the Pegasus service: {e}"),
            5 => format!("the name {:?}: {e}", pegasus::DEFAULT_NAME),
            _ => format!(
                "the module's controller started, but NimBLE not in sync with it {} s after its \
                 start ({resets} resets{}): HCI over SDIO (the module's firmware without it, \
                 ESP-Hosted's HCI transport); NimBLE keeps trying",
                SYNC_WAIT.as_secs(),
                match (resets, reason) {
                    (0, _) => String::new(),
                    (_, HCI_TIMEOUT) => ", the controller not answering".to_string(),
                    (_, reason) => format!(", the last for reason {reason}"),
                }
            ),
        });
    }
    let synced = started.elapsed().saturating_sub(controller);
    let mut info = ffi::Info::default();
    // SAFETY: the shim writes `info`; NimBLE is in sync. It sends an HCI command and waits for its
    // answer (NimBLE's lock), from this thread.
    let info = EspError::convert(unsafe { ffi::fc_ble_info(&mut info) }).map(|()| info);
    Ok(Up {
        info,
        synced,
        took: started.elapsed(),
        internal: internal - free(MALLOC_CAP_INTERNAL),
        psram: psram - free(MALLOC_CAP_SPIRAM),
    })
}

/// Step 19, on the application's thread: what the radio's thread brought up (or why not); the
/// Pegasus emulation's advertising started. `None` when Bluetooth LE is not there.
pub fn finish(outcome: Result<Up, String>) -> Option<Ready> {
    let up = match outcome {
        Ok(up) => up,
        Err(why) => {
            board::failed(STEP, WHAT, format!("{why}; no Bluetooth"));
            return None;
        }
    };
    let mut rc = 0;
    // SAFETY: NimBLE is up; the shim writes NimBLE's error.
    let advertising = match EspError::convert(unsafe { ffi::fc_ble_uart_advertise(&mut rc) }) {
        Ok(()) => format!(
            "advertising as \"{}\" (the Pegasus emulation, the Nordic UART service)",
            pegasus::DEFAULT_NAME
        ),
        Err(e) => format!("advertising FAILED ({e}, NimBLE error {rc}): no Pegasus emulation"),
    };
    let controller = match &up.info {
        Ok(info) => describe(info),
        Err(e) => format!("the controller's version unread ({e})"),
    };
    board::step(
        STEP,
        WHAT,
        format!(
            "the module's controller started, NimBLE in sync {:.1} s after; {controller}; \
             {advertising}; about {} KB of internal RAM and {} KB of PSRAM taken; {:.1} s in all",
            up.synced.as_secs_f32(),
            up.internal / 1024,
            up.psram / 1024,
            up.took.as_secs_f32()
        ),
    );
    Some(Ready { uart: Uart::new() })
}

/// Our address and the controller's version, for step 19.
fn describe(info: &ffi::Info) -> String {
    let address = info
        .address
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":");
    let kind = if info.address_type == 0 {
        "public"
    } else {
        "random"
    };
    // The Bluetooth versions of HCI and the link layer (Bluetooth's assigned numbers).
    let version = |v: u8| match v {
        6 => "4.0".to_string(),
        7 => "4.1".to_string(),
        8 => "4.2".to_string(),
        9 => "5.0".to_string(),
        10 => "5.1".to_string(),
        11 => "5.2".to_string(),
        12 => "5.3".to_string(),
        13 => "5.4".to_string(),
        14 => "6.0".to_string(),
        other => format!("version {other}"),
    };
    let maker = match info.manufacturer {
        0x02E5 => "Espressif".to_string(),
        other => format!("company 0x{other:04x}"),
    };
    format!(
        "our address {address} ({kind}); the controller: Bluetooth {} (HCI {}, revision \
         0x{:04x}; LMP {}, subversion 0x{:04x}), {maker}; MTU {} preferred",
        version(info.hci_version),
        info.hci_version,
        info.hci_revision,
        info.lmp_version,
        info.lmp_subversion,
        info.preferred_mtu
    )
}

/// The Pegasus emulation: a Bluetooth LE peripheral with the Nordic UART service, advertised as
/// `pegasus::DEFAULT_NAME` while no phone is connected (again after each disconnection). A phone
/// app is connected once it subscribed to the notifications.
pub struct Uart {
    buf: Box<[u8; MESSAGE + 1]>,
    dropped: u32,
}

impl Uart {
    fn new() -> Uart {
        Uart {
            buf: Box::new([0; MESSAGE + 1]),
            dropped: 0,
        }
    }

    /// Says when bytes from the phone found no room (read too slowly).
    fn check_dropped(&mut self) {
        // SAFETY: a counter's read.
        let dropped = unsafe { ffi::fc_ble_dropped() };
        if dropped != self.dropped {
            warn!(
                "bluetooth: {} bytes received found no room (read too slowly)",
                dropped.wrapping_sub(self.dropped)
            );
            self.dropped = dropped;
        }
    }
}

impl BleUart for Uart {
    fn poll(&mut self) -> Option<BleEvent> {
        self.check_dropped();
        loop {
            // SAFETY: the shim writes at most `buf.len()` bytes into `buf`.
            let n = unsafe { ffi::fc_ble_uart_poll(self.buf.as_mut_ptr(), self.buf.len()) };
            let n = n.min(self.buf.len());
            if n == 0 {
                return None;
            }
            match self.buf[0] {
                uart::CONNECTED => return Some(BleEvent::Connected),
                uart::DISCONNECTED => return Some(BleEvent::Disconnected),
                uart::RECEIVED => return Some(BleEvent::Received(self.buf[1..n].to_vec())),
                other => warn!("bluetooth: an unknown event {other} from the shim"),
            }
        }
    }

    fn notify(&mut self, data: &[u8]) {
        let (mut mtu, mut rc) = (0, 0);
        // SAFETY: the shim reads `data`, valid for the call, and writes the two numbers.
        let code = unsafe { ffi::fc_ble_uart_notify(data.as_ptr(), data.len(), &mut mtu, &mut rc) };
        match code {
            ESP_OK => {}
            ESP_ERR_INVALID_STATE => debug!("bluetooth: no phone to notify"),
            _ => warn!(
                "bluetooth: {} bytes to the phone not sent (NimBLE error {rc}, MTU {mtu})",
                data.len()
            ),
        }
    }
}
