//! Bluetooth LE (#51): NimBLE's host on the P4, the C6 module's controller through ESP-Hosted's
//! HCI transport over the same SDIO link as Wi-Fi; the bring-up's step 19. Through
//! [`crate::ffi::ble`].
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

use std::ffi::{CString, NulError, c_int};
use std::fmt;
use std::time::{Duration, Instant};

use esp_idf_svc::sys::{
    ESP_ERR_INVALID_RESPONSE, ESP_ERR_INVALID_STATE, ESP_ERR_NOT_FOUND, ESP_ERR_TIMEOUT, EspError,
};
use femtochess_board_logic::text::{address, dump, zero_ended};
use femtochess_eboard_proto::{chessnut, pegasus};
use femtochess_platform::{BleEvent, BleUart, BoardKind, BoardLink, LinkError};
use log::{debug, info, warn};

use crate::board;
use crate::ffi::ble::{self as nimble, Host};
use crate::tasks::{self, Heap};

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

/// NimBLE's reset reason for a controller that does not answer (`BLE_HS_ETIMEOUT_HCI`).
const HCI_TIMEOUT: c_int = 19;

/// Why Bluetooth LE is not there.
#[derive(Debug, thiserror::Error)]
pub(crate) enum StartError {
    #[error(
        "the module's controller did not start (ESP-Hosted's request to initialise it: {0}): the \
         module's firmware without Bluetooth, or older than ESP-Hosted 2.5.2 (the request \
         unknown); an update of its firmware would bring it"
    )]
    Controller(EspError),
    #[error("the module's controller initialised, not enabled (ESP-Hosted's request: {0})")]
    NotEnabled(EspError),
    /// A name or a UUID that C cannot take.
    #[error(transparent)]
    Text(#[from] NulError),
    #[error("no memory for NimBLE's buffers ({0})")]
    Buffers(EspError),
    #[error("NimBLE's port: {0}")]
    Port(EspError),
    #[error("the Pegasus service's UUIDs: {0}")]
    Uuids(EspError),
    #[error("the Pegasus service: {0}")]
    Service(EspError),
    #[error("the name {name:?}: {0}", name = pegasus::DEFAULT_NAME)]
    Name(EspError),
    #[error(
        "the module's controller started, but NimBLE not in sync with it {} s after its start \
         ({resets} resets{}): HCI over SDIO (the module's firmware without it, ESP-Hosted's HCI \
         transport); NimBLE keeps trying",
        SYNC_WAIT.as_secs(),
        last_reset(*resets, *reason)
    )]
    NotInSync { resets: c_int, reason: c_int },
    #[error(
        "not up {} s after the radio's start; the boot goes on without it",
        .0.as_secs()
    )]
    Late(Duration),
}

impl From<nimble::NotInSync> for StartError {
    fn from(failed: nimble::NotInSync) -> StartError {
        let error = failed.error;
        match failed.step {
            1 => StartError::Buffers(error),
            2 => StartError::Port(error),
            3 => StartError::Uuids(error),
            4 => StartError::Service(error),
            5 => StartError::Name(error),
            _ => StartError::NotInSync {
                resets: failed.resets,
                reason: failed.reason,
            },
        }
    }
}

/// NimBLE's last reset, if there was one.
fn last_reset(resets: c_int, reason: c_int) -> String {
    match (resets, reason) {
        (0, _) => String::new(),
        (_, HCI_TIMEOUT) => ", the controller not answering".to_string(),
        (_, reason) => format!(", the last for reason {reason}"),
    }
}

/// What the radio's thread brought up.
pub(crate) struct Up {
    host: Host,
    info: Result<nimble::Info, EspError>,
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

/// The C6 module's controller and NimBLE's host, on the radio's thread once the module's link is
/// up: the controller initialised and enabled (ESP-Hosted's requests), NimBLE's port, the Pegasus's
/// service and the name, the host's task, its sync with the controller (up to [`SYNC_WAIT`]); our
/// address and the controller's version. Advertising waits for [`finish`].
pub(crate) fn bring_up() -> Result<Up, StartError> {
    let started = Instant::now();
    let before = tasks::heap();
    nimble::start_controller().map_err(|e| match e.detail {
        1 => StartError::Controller(e.error),
        _ => StartError::NotEnabled(e.error),
    })?;
    let controller = started.elapsed();
    let name = CString::new(pegasus::DEFAULT_NAME)?;
    let service = CString::new(pegasus::SERVICE_UUID)?;
    let rx = CString::new(pegasus::RX_UUID)?;
    let tx = CString::new(pegasus::TX_UUID)?;
    let host = Host::start(
        nimble::Service {
            name: &name,
            uuid: &service,
            rx: &rx,
            tx: &tx,
        },
        SYNC_WAIT,
    )?;
    let synced = started.elapsed().saturating_sub(controller);
    let info = host.info();
    let took = started.elapsed();
    let Heap { internal, psram } = tasks::heap();
    Ok(Up {
        host,
        info,
        synced,
        took,
        internal: before.internal as isize - internal as isize,
        psram: before.psram as isize - psram as isize,
    })
}

/// Step 19, on the application's thread: what the radio's thread brought up (or why not); the
/// Pegasus emulation's advertising started. `None` when Bluetooth LE is not there.
pub(crate) fn finish(outcome: Result<Up, StartError>) -> Option<Ready> {
    let up = match outcome {
        Ok(up) => up,
        Err(why) => {
            board::failed(STEP, WHAT, format!("{why}; no Bluetooth"));
            return None;
        }
    };
    let advertising = match up.host.advertise() {
        Ok(()) => format!(
            "advertising as \"{}\" (the Pegasus emulation, the Nordic UART service)",
            pegasus::DEFAULT_NAME
        ),
        Err(nimble::Error { error, detail }) => {
            format!("advertising FAILED ({error}, NimBLE error {detail}): no Pegasus emulation")
        }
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
        uart: Uart::new(up.host),
        boards: Boards(up.host),
    })
}

/// Our address and the controller's version, for step 19.
fn describe(info: &nimble::Info) -> String {
    let address = address(&info.address);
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
    host: Host,
    buf: Box<[u8; MESSAGE + 1]>,
    dropped: u32,
}

impl Uart {
    fn new(host: Host) -> Uart {
        Uart {
            host,
            buf: Box::new([0; MESSAGE + 1]),
            dropped: 0,
        }
    }

    /// Says when bytes from the phone or the board found no room (read too slowly).
    fn check_dropped(&mut self) {
        let dropped = self.host.dropped();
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
            let n = self.host.poll(&mut self.buf[..]);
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
        match self.host.notify(data) {
            Ok(()) => {}
            Err((e, _)) if e.error.code() == ESP_ERR_INVALID_STATE => {
                debug!("bluetooth: no phone to notify");
            }
            Err((e, mtu)) => warn!(
                "bluetooth: {} bytes to the phone not sent (NimBLE error {}, MTU {mtu})",
                data.len(),
                e.detail
            ),
        }
    }
}

/// Why no board is connected.
#[derive(Debug, thiserror::Error)]
pub(crate) enum NoBoard {
    #[error("no Chessnut board over Bluetooth")]
    Nothing,
    /// A name or a UUID that C cannot take.
    #[error(transparent)]
    Text(#[from] NulError),
    #[error("the Bluetooth scan: {} (NimBLE error {})", error_text(.0.error), .0.detail)]
    Scan(nimble::Error),
    #[error(
        "\"{name}\" over Bluetooth: {} ({}, status 0x{:x})",
        board_step(why.step, why.status),
        error_text(why.error),
        why.status
    )]
    NotConnected {
        name: String,
        why: nimble::NotConnected,
    },
}

/// The e-boards over Bluetooth LE, as a central: Chessnut's (their name, their characteristics:
/// `femtochess_eboard_proto::chessnut`), one at a time, for the e-board's reader.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Boards(Host);

impl Boards {
    /// Looks for a Chessnut board for `scan` and connects to it: its link, or why not.
    pub(crate) fn find(&self, scan: Duration) -> Result<BleLink, NoBoard> {
        let part = CString::new(chessnut::BLE_NAME)?;
        let found = self.0.find_board(&part, scan);
        let found = found.map_err(|e| match e.error.code() {
            ESP_ERR_NOT_FOUND => NoBoard::Nothing,
            _ => NoBoard::Scan(e),
        })?;
        let name = zero_ended(&found.name);
        let rssi = found.rssi;
        let at = address(&found.address);
        info!("e-board: \"{name}\" found over Bluetooth at {at}, {rssi} dBm; connecting");
        let data = CString::new(chessnut::BLE_POSITION_UUID)?;
        let write = CString::new(chessnut::BLE_WRITE_UUID)?;
        let replies = CString::new(chessnut::BLE_REPLIES_UUID)?;
        let characteristics = nimble::Characteristics {
            data: &data,
            write: &write,
            replies: &replies,
        };
        let connected = self.0.connect_board(characteristics, CONNECT_WAIT);
        let mtu = connected.map_err(|why| {
            let name = name.clone();
            let why = NoBoard::NotConnected { name, why };
            warn!("e-board: {why}");
            why
        })?;
        info!(
            "e-board: \"{name}\" connected over Bluetooth: MTU {mtu}, its notifications on (its \
             position, its replies)"
        );
        Ok(BleLink {
            host: self.0,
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

/// ESP-IDF's error, as the shim means it.
fn error_text(error: EspError) -> String {
    match error.code() {
        ESP_ERR_TIMEOUT => "timed out".into(),
        ESP_ERR_INVALID_STATE => "busy, or NimBLE not in sync".into(),
        _ => error.to_string(),
    }
}

/// The link to a Chessnut board over Bluetooth LE: its commands written to its write
/// characteristic (with a response, as PicoChess writes them), its notifications read (its
/// position and its replies), with the same protocol as over USB HID. Closed when dropped.
#[derive(Debug)]
pub(crate) struct BleLink {
    host: Host,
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
            self.host.close_board();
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
                dump(data)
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
        let Err(nimble::Error {
            error,
            detail: status,
        }) = self.host.write_board(bytes, WRITE_WAIT)
        else {
            return Ok(());
        };
        match error.code() {
            ESP_ERR_NOT_FOUND => Err(self.lost(0)),
            // The board refused this command (an ATT error): it stays connected.
            ESP_ERR_INVALID_RESPONSE => {
                self.write_errors += 1;
                if self.write_errors <= 8 {
                    warn!(
                        "e-board: \"{}\" refused a command over Bluetooth (status 0x{status:x}): \
                         {}",
                        self.name,
                        dump(bytes)
                    );
                }
                Ok(())
            }
            _ => {
                let e = format!(
                    "a write over Bluetooth: {} (status 0x{status:x})",
                    error_text(error)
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
        let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        let read = self.host.read_board(buf, ms);
        let n = read.map_err(|e| self.lost(e.detail))?;
        if n > 0 {
            self.log_received(&buf[..n]);
        }
        Ok(n)
    }

    fn kind(&self) -> BoardKind {
        BoardKind::Chessnut
    }
}
