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
//! - [`Boards`]: the e-boards over Bluetooth LE as a central (#138): a Chessnut board found by its
//!   name, connected, its notifications subscribed to, read by the e-board's reader as a
//!   [`BoardLink`] of kind Chessnut ([`BleLink`]) with the same protocol as over USB.
//!
//! Both roles run at once: a phone app on the Pegasus emulation, playing on a Chessnut board.
//!
//! `esp32-nimble` (crates.io, 0.14) is not used: it does not fit a host-only stack. Its
//! `BLEDevice::init()` calls the controller's own functions (`esp_bt_controller_mem_release()`,
//! and `esp_ble_tx_power_set()` for its power levels), which ESP-IDF declares in the controller's
//! `esp_bt.h`, absent for the ESP32-P4 (it has no radio); it never starts the C6's controller
//! (ESP-Hosted's requests); it waits for the sync for ever, which would block the boot when the
//! module has no Bluetooth; and it initialises the NVS itself, erasing it on some errors, where
//! the game in progress and the secrets live. esp-idf-svc's own NimBLE wrapper is left out of
//! builds for the ESP32-P4 for the same reason (its `ble` module needs the chip's modem).

use std::ffi::{CString, c_char, c_int};
use std::fmt;
use std::time::{Duration, Instant};

use esp_idf_svc::sys::{
    ESP_ERR_INVALID_RESPONSE, ESP_ERR_INVALID_STATE, ESP_ERR_NOT_FOUND, ESP_ERR_TIMEOUT, ESP_OK,
    EspError, MALLOC_CAP_INTERNAL, MALLOC_CAP_SPIRAM, esp_err_t, heap_caps_get_free_size,
};
use femtochess_eboard_proto::{chessnut, pegasus};
use femtochess_platform::{BleEvent, BleUart, BoardKind, BoardLink, LinkError};
use log::{debug, info, warn};

use crate::board;
use crate::usb::hex;

/// The bring-up's step.
pub(crate) const STEP: u8 = 19;
pub(crate) const WHAT: &str =
    "Bluetooth LE (NimBLE, the C6 module's controller over ESP-Hosted's HCI)";

/// How long NimBLE may take to sync with the controller once its host runs (it sends the
/// controller a dozen commands: a fraction of a second over SDIO).
const SYNC_WAIT: Duration = Duration::from_secs(5);

/// The largest message of the shim's (`FC_BLE_MESSAGE`: ATT's largest value).
const MESSAGE: usize = 512;

/// How long a board is looked for each time, and how often while no board is connected.
pub(crate) const SCAN: Duration = Duration::from_secs(3);
pub(crate) const LOOK_EVERY: Duration = Duration::from_secs(10);
/// How long a board found may take to connect, its characteristics to be found and subscribed
/// to (NimBLE gives up connecting after 8 s).
const CONNECT_WAIT: Duration = Duration::from_secs(15);
/// How long a write to the board may wait for its response (PicoChess's `BOARD_WRITE_TIMEOUT`).
const WRITE_WAIT: Duration = Duration::from_secs(2);
/// How many notifications of the board are logged in full; then a summary now and then.
const LOGGED_CHUNKS: u32 = 64;
const SUMMARY_EVERY: Duration = Duration::from_secs(10);

/// The phone's events, as `shim.c` numbers them (each message's first byte).
mod uart {
    pub(super) const CONNECTED: u8 = 1;
    pub(super) const DISCONNECTED: u8 = 2;
    pub(super) const RECEIVED: u8 = 3;
}

mod ffi {
    use std::ffi::{c_char, c_int};

    use esp_idf_svc::sys::esp_err_t;

    /// The controller (`fc_ble_info_t`).
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub(super) struct Info {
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
        pub(super) fn fc_ble_controller_start(step: *mut c_int) -> esp_err_t;
        pub(super) fn fc_ble_host_start(
            name: *const c_char,
            service: *const c_char,
            rx: *const c_char,
            tx: *const c_char,
            sync_ms: u32,
            step: *mut c_int,
            resets: *mut c_int,
            reason: *mut c_int,
        ) -> esp_err_t;
        pub(super) fn fc_ble_info(info: *mut Info) -> esp_err_t;
        pub(super) fn fc_ble_dropped() -> u32;
        pub(super) fn fc_ble_uart_advertise(rc: *mut c_int) -> esp_err_t;
        pub(super) fn fc_ble_uart_poll(buf: *mut u8, cap: usize) -> usize;
        pub(super) fn fc_ble_uart_notify(
            data: *const u8,
            len: usize,
            mtu: *mut u16,
            rc: *mut c_int,
        ) -> esp_err_t;
        pub(super) fn fc_ble_board_find(
            name_part: *const c_char,
            scan_ms: u32,
            name: *mut c_char,
            name_len: usize,
            address: *mut u8,
            rssi: *mut i8,
            rc: *mut c_int,
        ) -> esp_err_t;
        pub(super) fn fc_ble_board_connect(
            data: *const c_char,
            write: *const c_char,
            replies: *const c_char,
            timeout_ms: u32,
            step: *mut c_int,
            status: *mut c_int,
            mtu: *mut u16,
        ) -> esp_err_t;
        pub(super) fn fc_ble_board_write(
            data: *const u8,
            len: usize,
            timeout_ms: u32,
            status: *mut c_int,
        ) -> esp_err_t;
        pub(super) fn fc_ble_board_read(
            buf: *mut u8,
            cap: usize,
            timeout_ms: u32,
            len: *mut usize,
            reason: *mut c_int,
        ) -> esp_err_t;
        pub(super) fn fc_ble_board_close();
    }
}

/// NimBLE's reset reason for a controller that does not answer (`BLE_HS_ETIMEOUT_HCI`).
const HCI_TIMEOUT: c_int = 19;

/// What the radio's thread brought up.
pub(crate) struct Up {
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

/// Bluetooth LE ready for the application: the Pegasus emulation and the boards.
pub(crate) struct Ready {
    pub uart: Uart,
    pub boards: Boards,
}

fn free(caps: u32) -> isize {
    // SAFETY: a read-only query of ESP-IDF's heap, callable from any task.
    unsafe { heap_caps_get_free_size(caps) as isize }
}

/// The C6 module's controller and NimBLE's host, on the radio's thread once the module's link is
/// up: the controller initialised and enabled (ESP-Hosted's requests), NimBLE's port, the Pegasus's
/// service and the name, the host's task, its sync with the controller (up to [`SYNC_WAIT`]); our
/// address and the controller's version. Advertising waits for [`finish`].
pub(crate) fn bring_up() -> Result<Up, String> {
    let started = Instant::now();
    let (internal, psram) = (free(MALLOC_CAP_INTERNAL), free(MALLOC_CAP_SPIRAM));
    let mut step = 0;
    // SAFETY: ESP-Hosted's requests to the module, its link up (net.rs); they block this thread
    // only (5 s at most each).
    let code = unsafe { ffi::fc_ble_controller_start(&raw mut step) };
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
            &raw mut step,
            &raw mut resets,
            &raw mut reason,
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
    let info = EspError::convert(unsafe { ffi::fc_ble_info(&raw mut info) }).map(|()| info);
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
pub(crate) fn finish(outcome: Result<Up, String>) -> Option<Ready> {
    let up = match outcome {
        Ok(up) => up,
        Err(why) => {
            board::failed(STEP, WHAT, format!("{why}; no Bluetooth"));
            return None;
        }
    };
    let mut rc = 0;
    // SAFETY: NimBLE is up; the shim writes NimBLE's error.
    let advertising = match EspError::convert(unsafe { ffi::fc_ble_uart_advertise(&raw mut rc) }) {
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
             {advertising}; Bluetooth boards: {}, looked for {} s every {} s while no board is \
             connected; about {} KB of internal RAM and {} KB of PSRAM taken; {:.1} s in all",
            up.synced.as_secs_f32(),
            chessnut::NAME,
            SCAN.as_secs(),
            LOOK_EVERY.as_secs(),
            up.internal / 1024,
            up.psram / 1024,
            up.took.as_secs_f32()
        ),
    );
    Some(Ready {
        uart: Uart::new(),
        boards: Boards(()),
    })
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
pub(crate) struct Uart {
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

    /// Says when bytes from the phone or the board found no room (read too slowly).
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
        let code = unsafe {
            ffi::fc_ble_uart_notify(data.as_ptr(), data.len(), &raw mut mtu, &raw mut rc)
        };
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

/// The e-boards over Bluetooth LE, as a central: Chessnut's (their name, their characteristics:
/// `femtochess_eboard_proto::chessnut`), one at a time, for the e-board's reader.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Boards(());

impl Boards {
    /// Looks for a Chessnut board for `scan` and connects to it: its link, or why not.
    pub(crate) fn find(&self, scan: Duration) -> Result<BleLink, String> {
        let part = CString::new(chessnut::BLE_NAME).map_err(|e| e.to_string())?;
        let mut name = [0u8; 32];
        let mut address = [0u8; 6];
        let (mut rssi, mut rc) = (0i8, 0);
        // SAFETY: the shim reads the zero-ended `part` and writes at most `name.len()` bytes of
        // the name (zero-ended), the 6 bytes of `address` and the two numbers. It blocks this
        // thread for the scan.
        let code = unsafe {
            ffi::fc_ble_board_find(
                part.as_ptr(),
                scan.as_millis() as u32,
                name.as_mut_ptr().cast::<c_char>(),
                name.len(),
                address.as_mut_ptr(),
                &raw mut rssi,
                &raw mut rc,
            )
        };
        match code {
            ESP_OK => {}
            ESP_ERR_NOT_FOUND => return Err("no Chessnut board over Bluetooth".into()),
            other => {
                return Err(format!(
                    "the Bluetooth scan: {} (NimBLE error {rc})",
                    error_text(other)
                ));
            }
        }
        let name = text(&name);
        let address = address
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<Vec<_>>()
            .join(":");
        info!("e-board: \"{name}\" found over Bluetooth at {address}, {rssi} dBm; connecting");
        let data = CString::new(chessnut::BLE_POSITION_UUID).map_err(|e| e.to_string())?;
        let write = CString::new(chessnut::BLE_WRITE_UUID).map_err(|e| e.to_string())?;
        let replies = CString::new(chessnut::BLE_REPLIES_UUID).map_err(|e| e.to_string())?;
        let (mut step, mut status, mut mtu) = (0, 0, 0u16);
        // SAFETY: the strings are zero-ended and outlive the call; the shim writes the three
        // numbers. It blocks this thread until the board is ready, or `CONNECT_WAIT`.
        let code = unsafe {
            ffi::fc_ble_board_connect(
                data.as_ptr(),
                write.as_ptr(),
                replies.as_ptr(),
                CONNECT_WAIT.as_millis() as u32,
                &raw mut step,
                &raw mut status,
                &raw mut mtu,
            )
        };
        if code != ESP_OK {
            let why = format!(
                "\"{name}\" over Bluetooth: {} ({}, status 0x{status:x})",
                board_step(step, status),
                error_text(code)
            );
            warn!("e-board: {why}");
            return Err(why);
        }
        info!(
            "e-board: \"{name}\" connected over Bluetooth: MTU {mtu}, its notifications on (its \
             position, its replies)"
        );
        Ok(BleLink {
            name,
            open: true,
            chunks: 0,
            bytes: 0,
            summary: Instant::now(),
            write_errors: 0,
        })
    }
}

/// Where a board's set-up stopped (`shim.c`'s `FC_BLE_STEP_*`).
fn board_step(step: c_int, status: c_int) -> String {
    match step {
        1 => "its characteristics' UUIDs unreadable".into(),
        2 => "the connection did not come up".into(),
        3 => "the MTU's exchange".into(),
        4 => "the search of its characteristics".into(),
        5 => format!(
            "{} not found among its characteristics",
            match status {
                1 => "the position's (1b7e8262…)",
                2 => "the commands' (1b7e8272…)",
                _ => "the position's and the commands'",
            }
        ),
        6 => "its position's notifications not turned on".into(),
        7 => "its replies' notifications not turned on".into(),
        _ => format!("step {step}"),
    }
}

/// An `esp_err_t` as text.
fn error_text(code: esp_err_t) -> String {
    match code {
        ESP_ERR_TIMEOUT => "timed out".into(),
        ESP_ERR_INVALID_STATE => "busy, or NimBLE not in sync".into(),
        other => EspError::from(other).map_or_else(|| other.to_string(), |e| e.to_string()),
    }
}

/// A zero-ended C string of the shim's.
fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// The link to a Chessnut board over Bluetooth LE: its commands written to its write
/// characteristic (with a response, as PicoChess writes them), its notifications read (its
/// position and its replies), with the same protocol as over USB HID. Closed when dropped.
#[derive(Debug)]
pub(crate) struct BleLink {
    name: String,
    open: bool,
    chunks: u32,
    bytes: u64,
    summary: Instant,
    write_errors: u32,
}

impl BleLink {
    /// Closes the link, once.
    fn close(&mut self) {
        if self.open {
            self.open = false;
            // SAFETY: the shim disconnects from the board, if still connected.
            unsafe { ffi::fc_ble_board_close() };
        }
    }

    /// The board gone: said once, the link closed.
    fn lost(&mut self, reason: c_int) -> LinkError {
        if self.open {
            info!(
                "e-board: \"{}\" disconnected over Bluetooth (reason 0x{reason:x})",
                self.name
            );
            self.close();
        }
        LinkError::Disconnected
    }

    /// Logs what the board sent, at first in full, then now and then how much: its protocol is
    /// PicoChess's, still to be seen on a real board here.
    fn log_received(&mut self, data: &[u8]) {
        self.chunks += 1;
        self.bytes += data.len() as u64;
        if self.chunks <= LOGGED_CHUNKS {
            info!(
                "e-board: Chessnut board (Bluetooth) sent {} bytes: {}",
                data.len(),
                hex(data)
            );
        } else if self.summary.elapsed() >= SUMMARY_EVERY {
            self.summary = Instant::now();
            info!(
                "e-board: Chessnut board (Bluetooth) has sent {} bytes in {} notifications",
                self.bytes, self.chunks
            );
        }
    }
}

impl Drop for BleLink {
    fn drop(&mut self) {
        self.close();
    }
}

impl BoardLink for BleLink {
    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        if !self.open {
            return Err(LinkError::Disconnected);
        }
        if bytes.is_empty() {
            return Ok(());
        }
        let mut status = 0;
        // SAFETY: the shim reads `bytes`, valid for the call, and writes `status`.
        let code = unsafe {
            ffi::fc_ble_board_write(
                bytes.as_ptr(),
                bytes.len(),
                WRITE_WAIT.as_millis() as u32,
                &raw mut status,
            )
        };
        match code {
            ESP_OK => Ok(()),
            ESP_ERR_NOT_FOUND => Err(self.lost(0)),
            // The board refused this command (an ATT error): it stays connected.
            ESP_ERR_INVALID_RESPONSE => {
                self.write_errors += 1;
                if self.write_errors <= 8 {
                    warn!(
                        "e-board: \"{}\" refused a command over Bluetooth (status 0x{status:x}): \
                         {}",
                        self.name,
                        hex(bytes)
                    );
                }
                Ok(())
            }
            other => {
                let e = format!(
                    "a write over Bluetooth: {} (status 0x{status:x})",
                    error_text(other)
                );
                warn!("e-board: \"{}\": {e}: closed, to be found again", self.name);
                self.close();
                Err(LinkError::Io(std::io::Error::other(e)))
            }
        }
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        if !self.open {
            return Err(LinkError::Disconnected);
        }
        let (mut n, mut reason) = (0, 0);
        let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: the shim writes at most `buf.len()` bytes into `buf`, and the two numbers.
        let code = unsafe {
            ffi::fc_ble_board_read(buf.as_mut_ptr(), buf.len(), ms, &raw mut n, &raw mut reason)
        };
        if code != ESP_OK {
            return Err(self.lost(reason));
        }
        let n = n.min(buf.len());
        if n > 0 {
            self.log_received(&buf[..n]);
        }
        Ok(n)
    }

    fn kind(&self) -> BoardKind {
        BoardKind::Chessnut
    }
}
