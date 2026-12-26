//! The e-boards on the USB-A host port (#47, #138): Espressif's USB host stack (the library on the
//! high-speed controller, as M5Stack's factory firmware installs it; the CDC-ACM, CP210x, CH34x,
//! FTDI and HID drivers), through [`crate::ffi::usb`].
//!
//! Every device attached is logged with its descriptors. The first one the platform's table knows
//! (`femtochess_platform::usb::KNOWN`: its IDs, its transport, its serial settings, its kind, the
//! boards to probe for when its IDs are a USB-serial chip's own) is opened as a [`UsbLink`], the
//! [`BoardLink`] the application's reader reads with the board's protocol (the e-board's,
//! Certabo's, ChessLink's, Chessnut's: `femtochess_core::reader`); what a board other than the
//! e-board sends first is logged too, until real boards have confirmed their protocols.
//!
//! The reader runs on a thread of its own ([`spawn_reader`]), which opens the link and, whenever
//! it fails (the board unplugged, a transfer error), opens it again once a known board is back:
//! a board plugged after the boot, unplugged and plugged again, or that drops and comes back by
//! itself (the e-board did, 3 s after being plugged, on Linux), all take that path. While no board
//! is on the USB-A port, it also looks for a Bluetooth board (`ble.rs`: a Chessnut, every
//! `ble::LOOK_EVERY`), once Bluetooth LE is up; the first board found is the board, until it
//! goes.

use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::sys::{
    ESP_ERR_INVALID_RESPONSE, ESP_ERR_NOT_FOUND, ESP_ERR_NOT_SUPPORTED, ESP_OK, EspError, esp_err_t,
};
use femtochess_board_logic::text::{dump, zero_ended};
use femtochess_core::reader::{self, BoardEvent, BoardRequest};
use femtochess_platform::usb::{KnownBoard, Parity, Serial, StopBits, Transport};
use femtochess_platform::{BoardKind, BoardLink, LinkError};
use log::{info, warn};

use crate::ble::{self, Boards};
use crate::board::{self, Board};
use crate::ffi::chips::Voltmeter;
use crate::ffi::usb as host;
use crate::tasks;

/// The reader's thread: on the first core with the USB host's tasks, above the application (5),
/// below the USB drivers' tasks (10, 11).
const READER_PRIORITY: u8 = 6;
/// The board's protocol, and the chess the reader does for some boards (the move debouncer, an
/// occupancy-only board's game: shakmaty's lists of legal moves, 1.6 KB each, two at most at
/// once).
const READER_STACK: usize = 16 * 1024;
/// How long the reader waits for a board at the boot, before it says the board is lost: a board
/// plugged in at the boot is enumerated half a second or so after the USB host starts.
const AT_BOOT: Duration = Duration::from_secs(2);
/// How often the devices attached are looked at while waiting.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// How long a serial device's opening may wait for it (it is attached: at once).
const OPEN_TIMEOUT_MS: u32 = 500;
/// How long a write may take (PicoChess's `BOARD_WRITE_TIMEOUT`, 2 s).
const WRITE_TIMEOUT_MS: u32 = 2000;
/// How many chunks of a board other than the e-board are logged in full; then a summary now and
/// then.
const LOGGED_CHUNKS: u32 = 64;
const SUMMARY_EVERY: Duration = Duration::from_secs(10);

/// The USB host, started.
#[derive(Debug)]
pub(crate) struct Usb(());

/// The bring-up's step 16: the USB host on the USB-A port's controller and its drivers. Logs what
/// it did; `None` when it could not start (the e-board is then left out, the boot goes on).
pub(crate) fn bring_up(board: &Board) -> Option<Usb> {
    const WHAT: &str = "USB host (USB-A port)";
    let hid = match host::start() {
        Ok(hid) => hid,
        Err(host::StartError { step, error }) => {
            let at = match step {
                1 => "its locks and receive buffer",
                2 => "the USB host library's task",
                3 => {
                    "the USB host library on the high-speed controller (its UTMI PHY, its interrupt)"
                }
                4 => "the CDC-ACM driver",
                _ => "its set-up",
            };
            board::failed(16, WHAT, format!("{at}: {error}"));
            return None;
        }
    };
    let hid = match hid {
        Ok(()) => "HID".to_string(),
        Err(e) => format!("no HID ({e}: Chessnut boards are not seen)"),
    };
    let power = if board.usb_a_power() {
        "the port's 5 V on (step 7)"
    } else {
        "the port's 5 V NOT switched on (step 7): a bus-powered board stays dark"
    };
    let phy_sel = host::phy_sel();
    board::step(
        16,
        WHAT,
        format!(
            "the high-speed controller and its PHY; drivers CDC-ACM, CP210x, CH34x, FTDI, {hid}; \
             {power}; {} known e-boards; eFuse USB_PHY_SEL {phy_sel} (USB-Serial-JTAG on GPIO \
             {}, not this port)",
            femtochess_platform::usb::KNOWN.len(),
            if phy_sel == 0 { "24/25" } else { "26/27" },
        ),
    );
    Some(Usb(()))
}

/// Starts the e-board's reader on its own thread: the link opened (waiting [`AT_BOOT`] for a
/// board at first), read, and opened again whenever it fails, its events sent to `events`, the
/// application's `requests` (the board's lights) sent to the board. While no board is on the USB
/// port, a Bluetooth board is looked for too, once `bluetooth` is set (Bluetooth LE up).
pub(crate) fn spawn_reader(
    _usb: &Usb,
    voltmeter: Option<Voltmeter>,
    bluetooth: Arc<OnceLock<Boards>>,
    events: Sender<BoardEvent>,
    requests: Receiver<BoardRequest>,
) -> std::io::Result<JoinHandle<()>> {
    tasks::spawn(
        c"board-reader",
        Core::Core0,
        READER_PRIORITY,
        READER_STACK,
        Box::new(move || {
            let first: Box<dyn BoardLink> = match UsbLink::find(AT_BOOT, voltmeter) {
                Ok(link) => Box::new(link),
                Err(why) => Box::new(Absent(why)),
            };
            let mut next_look = Instant::now();
            reader::read_reconnecting(
                first,
                move || {
                    let why = match UsbLink::find(Duration::ZERO, voltmeter) {
                        Ok(link) => return Ok(Box::new(link) as Box<dyn BoardLink>),
                        Err(why) => why,
                    };
                    if let Some(boards) = bluetooth.get()
                        && Instant::now() >= next_look
                    {
                        next_look = Instant::now() + ble::LOOK_EVERY;
                        if let Ok(link) = boards.find(ble::SCAN) {
                            return Ok(Box::new(link) as Box<dyn BoardLink>);
                        }
                    }
                    Err(LinkError::Io(std::io::Error::other(why)))
                },
                &events,
                &requests,
            );
        }),
    )
}

/// No board at the boot: the reader says it lost one, then looks for one again.
#[derive(Debug)]
struct Absent(String);

impl Absent {
    fn error(&self) -> LinkError {
        LinkError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            self.0.clone(),
        ))
    }
}

impl BoardLink for Absent {
    fn write(&mut self, _bytes: &[u8]) -> Result<(), LinkError> {
        Err(self.error())
    }

    fn read(&mut self, _buf: &mut [u8], _timeout: Duration) -> Result<usize, LinkError> {
        Err(self.error())
    }
}

/// The devices already said not to be e-boards, and the last failure to open one, so that each
/// is logged once, not at every look.
static UNKNOWN: Mutex<Vec<(u8, u16, u16)>> = Mutex::new(Vec::new());
static OPEN_FAILED: Mutex<Option<(u8, esp_err_t)>> = Mutex::new(None);

/// Logs the devices attached that are not known e-boards, once each.
fn report_unknown(devices: &[host::Device]) {
    let mut said = UNKNOWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    said.retain(|&(address, vid, pid)| {
        devices
            .iter()
            .any(|d| (d.address, d.vid, d.pid) == (address, vid, pid))
    });
    for d in devices {
        if femtochess_platform::usb::known(d.vid, d.pid).is_none()
            && !said.contains(&(d.address, d.vid, d.pid))
        {
            said.push((d.address, d.vid, d.pid));
            info!(
                "e-board: {}: not a known e-board (crates/platform/src/usb.rs)",
                identity(d)
            );
        }
    }
}

/// A device's identity, for the log.
fn identity(d: &host::Device) -> String {
    format!(
        "{:04x}:{:04x} \"{}\" \"{}\" at address {}",
        d.vid,
        d.pid,
        zero_ended(&d.manufacturer),
        zero_ended(&d.product),
        d.address
    )
}

fn speed(code: u8) -> &'static str {
    match code {
        0 => "low",
        1 => "full",
        2 => "high",
        _ => "unknown",
    }
}

/// A line's settings, as `9600 8N1`.
fn line_text(line: &host::Line) -> String {
    let parity = match line.parity {
        0 => 'N',
        1 => 'O',
        2 => 'E',
        3 => 'M',
        4 => 'S',
        _ => '?',
    };
    let stop = match line.stop_bits {
        0 => "1",
        1 => "1.5",
        2 => "2",
        _ => "?",
    };
    format!("{} {}{parity}{stop}", line.baud, line.data_bits)
}

/// A result for the log: "done", "not supported by the device", or the error.
fn outcome(code: esp_err_t) -> String {
    match code {
        ESP_OK => "done".into(),
        ESP_ERR_NOT_SUPPORTED => "not supported by its driver".into(),
        other => match EspError::from(other) {
            Some(e) => format!("FAILED ({e})"),
            None => "done".into(),
        },
    }
}

/// The link to a USB e-board.
#[derive(Debug)]
pub(crate) struct UsbLink {
    /// The shim's number for it, 0 once closed.
    link: u32,
    board: &'static KnownBoard,
    hid_outputs: Option<Vec<u8>>,
    /// What it received: chunks and bytes, and when the last summary was logged.
    chunks: u32,
    bytes: u64,
    summary: Instant,
    dropped: u32,
}

impl UsbLink {
    /// Opens the first known e-board attached, looking for one for `wait` at most. The error
    /// says what is attached instead, for the application's "board lost".
    fn find(wait: Duration, voltmeter: Option<Voltmeter>) -> Result<UsbLink, String> {
        let deadline = Instant::now() + wait;
        loop {
            let devices = host::devices();
            report_unknown(&devices);
            let found = devices.iter().find_map(|d| {
                femtochess_platform::usb::known(d.vid, d.pid).map(|board| (d, board))
            });
            let failed = match found {
                Some((device, board)) => match UsbLink::open(device, board, voltmeter) {
                    Ok(link) => return Ok(link),
                    // Its HID interfaces may not be announced yet: tried again until the end.
                    Err(why) => Some(why),
                },
                None => None,
            };
            if Instant::now() >= deadline {
                return Err(match (failed, devices.first()) {
                    (Some(why), _) => why,
                    (None, None) => "no e-board on the USB-A port".into(),
                    (None, Some(d)) => format!(
                        "the USB device {:04x}:{:04x} is not a known e-board",
                        d.vid, d.pid
                    ),
                });
            }
            std::thread::sleep(LOOK_EVERY);
        }
    }

    /// Opens `board`, attached as `device`, and logs what was done.
    fn open(
        device: &host::Device,
        board: &'static KnownBoard,
        voltmeter: Option<Voltmeter>,
    ) -> Result<UsbLink, String> {
        let mut descriptor = Vec::new();
        let open = match &board.transport {
            Transport::Hid { usage_page } => {
                descriptor.resize(4096, 0);
                host::open_hid(
                    device.vid,
                    device.pid,
                    usage_page.unwrap_or(0),
                    &mut descriptor,
                )
            }
            Transport::CdcAcm(serial) => open_serial(device, host::Driver::CdcAcm, serial),
            Transport::Cp210x(serial) => open_serial(device, host::Driver::Cp210x, serial),
            Transport::Ch34x(serial) => open_serial(device, host::Driver::Ch34x, serial),
            Transport::Ftdi(serial) => open_serial(device, host::Driver::Ftdi, serial),
        };
        let host::Open { link, opened } = match open {
            Ok(open) => open,
            Err(e) => {
                report_not_opened(device, board, e);
                return Err(format!("{}: could not be opened ({e})", board.name));
            }
        };
        *OPEN_FAILED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        log_opened(device, board, &opened, voltmeter);
        let hid_outputs = (!descriptor.is_empty()).then(|| {
            descriptor.truncate(usize::from(opened.report_descriptor));
            let ids = femtochess_platform::usb::hid_output_reports(&descriptor);
            info!("e-board: HID output reports: {ids:02x?}");
            ids
        });
        Ok(UsbLink {
            hid_outputs,
            link,
            board,
            chunks: 0,
            bytes: 0,
            summary: Instant::now(),
            dropped: 0,
        })
    }

    /// Closes the device, once.
    fn close(&mut self) {
        if self.link != 0 {
            host::close(self.link);
            self.link = 0;
        }
    }

    /// The link's failure, the device closed.
    fn fail(&mut self, error: EspError) -> LinkError {
        let failure = host::counters().failure;
        self.close();
        match error.code() {
            ESP_ERR_NOT_FOUND => {
                info!("e-board: {} unplugged", self.board.name);
                LinkError::Disconnected
            }
            ESP_ERR_INVALID_RESPONSE => {
                warn!(
                    "e-board: {}: a USB transfer failed (status {failure}): closed, to be opened \
                     again",
                    self.board.name
                );
                LinkError::Io(std::io::Error::other(format!(
                    "a USB transfer failed (status {failure})"
                )))
            }
            _ => {
                warn!(
                    "e-board: {}: {error}: closed, to be opened again",
                    self.board.name
                );
                LinkError::Io(std::io::Error::other(error.to_string()))
            }
        }
    }

    /// Logs what a board other than the e-board sent, at first in full, and now and then how
    /// much: their protocols are PicoChess's, still to be seen on real boards here.
    fn log_received(&mut self, data: &[u8]) {
        self.chunks += 1;
        self.bytes += data.len() as u64;
        if self.board.kind == BoardKind::EBoard {
            return;
        }
        if self.chunks <= LOGGED_CHUNKS {
            info!(
                "e-board: {} sent {} bytes: {}",
                self.board.kind,
                data.len(),
                dump(data)
            );
        } else if self.summary.elapsed() >= SUMMARY_EVERY {
            self.summary = Instant::now();
            info!(
                "e-board: {} has sent {} bytes in {} chunks",
                self.board.kind, self.bytes, self.chunks
            );
        }
    }
}

impl Drop for UsbLink {
    fn drop(&mut self) {
        self.close();
    }
}

impl BoardLink for UsbLink {
    fn hid_output_reports(&self) -> Option<&[u8]> {
        self.hid_outputs.as_deref()
    }

    fn set_serial(&mut self, baud: u32, dtr: bool) -> Result<(), LinkError> {
        host::set_ftdi_serial(self.link, baud, dtr).map_err(|e| self.fail(e))
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        if self.link == 0 {
            return Err(LinkError::Disconnected);
        }
        if bytes.is_empty() {
            return Ok(());
        }
        host::write(self.link, bytes, WRITE_TIMEOUT_MS).map_err(|e| self.fail(e))
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        if self.link == 0 {
            return Err(LinkError::Disconnected);
        }
        let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        let n = host::read(self.link, buf, ms).map_err(|e| self.fail(e))?;
        if n > 0 {
            self.log_received(&buf[..n]);
            let dropped = host::counters().dropped;
            if dropped != self.dropped {
                warn!(
                    "e-board: {} bytes received found no room (read too slowly)",
                    dropped - self.dropped
                );
                self.dropped = dropped;
            }
        }
        Ok(n)
    }

    fn kind(&self) -> BoardKind {
        self.board.kind
    }

    fn probe(&self) -> &'static [BoardKind] {
        self.board.probe
    }
}

/// Opens `device` through `driver`, its line set as `serial` says.
fn open_serial(
    device: &host::Device,
    driver: host::Driver,
    serial: &Serial,
) -> Result<host::Open, EspError> {
    let line = host::Line {
        baud: serial.baud,
        data_bits: serial.data_bits,
        parity: match serial.parity {
            Parity::None => 0,
            Parity::Odd => 1,
            Parity::Even => 2,
        },
        stop_bits: match serial.stop_bits {
            StopBits::One => 0,
            StopBits::OneAndHalf => 1,
            StopBits::Two => 2,
        },
        dtr: u8::from(serial.dtr),
        rts: u8::from(serial.rts),
    };
    host::open_serial(driver, device.vid, device.pid, OPEN_TIMEOUT_MS, &line)
}

/// Logs why `board`, attached as `device`, could not be opened: once for each failure.
fn report_not_opened(device: &host::Device, board: &KnownBoard, e: EspError) {
    let mut last = OPEN_FAILED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *last == Some((device.address, e.code())) {
        return;
    }
    *last = Some((device.address, e.code()));
    let is_hid = matches!(board.transport, Transport::Hid { .. });
    let why = if e.code() == ESP_ERR_NOT_FOUND && is_hid {
        match board_usage(board) {
            Some(page) => {
                format!("no HID interface of usage page 0x{page:04x} announced yet")
            }
            None => "no HID interface announced yet".to_string(),
        }
    } else {
        e.to_string()
    };
    warn!(
        "e-board: {} ({}, {}): could not be opened: {why}",
        board.name,
        board.transport.name(),
        identity(device)
    );
}

/// The usage page a HID entry asks for, for the log.
fn board_usage(board: &KnownBoard) -> Option<u16> {
    match board.transport {
        Transport::Hid { usage_page } => usage_page,
        _ => None,
    }
}

/// Logs an e-board opened: what it is, how it was opened, the supply with it plugged.
fn log_opened(
    device: &host::Device,
    board: &KnownBoard,
    opened: &host::Opened,
    voltmeter: Option<Voltmeter>,
) {
    let how = match &board.transport {
        Transport::Hid { .. } => format!(
            "HID interface {} (subclass {}, protocol {}), report descriptor {} bytes, usage \
             page 0x{:04x}",
            opened.interface,
            opened.hid_subclass,
            opened.hid_protocol,
            opened.report_descriptor,
            opened.usage_page
        ),
        transport => {
            let serial = transport.serial().copied();
            let asked = serial.map_or_else(String::new, |s| {
                line_text(&host::Line {
                    baud: s.baud,
                    data_bits: s.data_bits,
                    parity: s.parity as u8,
                    stop_bits: s.stop_bits as u8,
                    dtr: 0,
                    rts: 0,
                })
            });
            let lines = serial.map_or_else(String::new, |s| {
                format!(
                    "DTR {}, RTS {}",
                    if s.dtr { "on" } else { "off" },
                    if s.rts { "on" } else { "off" }
                )
            });
            let read = if opened.line_coding_read == ESP_OK {
                format!("read back {}", line_text(&opened.line_read))
            } else {
                format!("read back: {}", outcome(opened.line_coding_read))
            };
            format!(
                "{}: line {asked} {}, {lines} {}, {read}",
                transport.name(),
                outcome(opened.line_coding),
                outcome(opened.control_lines)
            )
        }
    };
    info!(
        "e-board: {} opened: {}, {} speed, device {:x}.{:02x}, serial \"{}\", class \
         {:02x}/{:02x}/{:02x}, {} interface(s), declares {} mA{}; {how}",
        board.name,
        identity(device),
        speed(device.speed),
        device.bcd_device >> 8,
        device.bcd_device & 0xFF,
        zero_ended(&device.serial),
        device.device_class,
        device.device_subclass,
        device.device_protocol,
        device.interfaces,
        device.max_power_ma,
        if device.self_powered != 0 {
            " (self-powered)"
        } else {
            ""
        },
    );
    if let Some(voltmeter) = voltmeter {
        match voltmeter.voltages() {
            Ok([battery, input, port]) => info!(
                "e-board: the supply with it plugged: 5 V input {input} mV, 5 V port {port} mV, \
                 battery {battery} mV (step 8 has them before)"
            ),
            Err(e) => info!("e-board: the supply unread ({e})"),
        }
    }
    let names: Vec<String> = board.probe.iter().map(ToString::to_string).collect();
    match (board.kind.supported(), board.probe.is_empty()) {
        (true, true) => info!(
            "e-board: {} ({}): the application's reader speaks its protocol",
            board.name, board.kind
        ),
        (_, false) => info!(
            "e-board: {}: its IDs are its chip's; the reader probes for {}",
            board.name,
            names.join(", then ")
        ),
        (false, true) => info!(
            "e-board: {} ({}): not supported; what it sends is logged",
            board.name, board.kind
        ),
    }
}
