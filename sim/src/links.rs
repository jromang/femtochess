//! Links to a chessboard on the PC: a real one on a serial port or, for a Chessnut, on a USB
//! HID device; or the emulated one.
//!
//! A real board's kind comes from `--board`, else from its USB IDs (the platform's table, as on
//! the CoreP4X): a USB-serial chip's generic IDs are probed by the reader. A port whose IDs are
//! not known is taken for the e-board, as before.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use crate::diagnostics;
use femtochess_eboard_proto::BoardEmulator;
use femtochess_platform::usb::{self, Parity, Serial, StopBits, Transport};
use femtochess_platform::{BoardKind, BoardLink, LinkError};

/// Locks the emulator; a panic in another holder leaves the board usable.
pub(crate) fn lock(board: &Mutex<BoardEmulator>) -> MutexGuard<'_, BoardEmulator> {
    board
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The emulated board, shared with its window.
#[derive(Debug)]
pub(crate) struct EmulatedLink {
    board: Arc<Mutex<BoardEmulator>>,
    pending: Vec<u8>,
}

impl EmulatedLink {
    pub(crate) fn new(board: Arc<Mutex<BoardEmulator>>) -> EmulatedLink {
        EmulatedLink {
            board,
            pending: Vec::new(),
        }
    }

    /// The link to the emulated board, if its cable is plugged in.
    pub(crate) fn open(board: Arc<Mutex<BoardEmulator>>) -> Result<Box<dyn BoardLink>, LinkError> {
        if !lock(&board).plugged() {
            return Err(LinkError::Disconnected);
        }
        Ok(Box::new(EmulatedLink::new(board)))
    }
}

impl BoardLink for EmulatedLink {
    /// Fails once the board's cable is pulled out.
    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        let mut board = lock(&self.board);
        if !board.plugged() {
            return Err(LinkError::Disconnected);
        }
        board.receive(bytes);
        Ok(())
    }

    /// Fails once the board's cable is pulled out.
    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        let deadline = Instant::now() + timeout;
        loop {
            if !lock(&self.board).plugged() {
                return Err(LinkError::Disconnected);
            }
            if self.pending.is_empty() {
                self.pending = lock(&self.board).take_output();
            }
            if !self.pending.is_empty() {
                let n = buf.len().min(self.pending.len());
                buf[..n].copy_from_slice(&self.pending[..n]);
                self.pending.drain(..n);
                return Ok(n);
            }
            if Instant::now() >= deadline {
                return Ok(0);
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}

/// A real board plugged into the PC: where it is, which board, how its line is set.
#[derive(Clone, Debug)]
pub(crate) struct PcBoard {
    pub path: String,
    ids: Option<(u16, u16)>,
    pub kind: BoardKind,
    /// The boards to probe for, when its IDs do not tell.
    pub probe: &'static [BoardKind],
    /// Its serial line; none for a HID device.
    pub serial: Option<Serial>,
    /// What it was recognised by, for the screen.
    pub how: String,
}

/// Manual OSA speeds, with the Saitek factory setting first.
pub(crate) const OSA_RATES: [u32; 4] = [1200, 2400, 4800, 9600];

/// Shared with unrelated Espressif devices. Only consider a port the user
/// selected, never pick one from the system automatically in `find`.
pub(crate) const ESPRESSIF_SERIAL: (u16, u16) = (0x303a, 0x1001);

/// A board's own line, when its IDs are not known: the e-board's 9600 baud with DTR and RTS
/// on, Certabo's and ChessLink's 38400 baud with DTR off (PicoChess's).
fn default_line(kind: BoardKind) -> Serial {
    let baud = match kind {
        BoardKind::Certabo | BoardKind::Bauerino | BoardKind::ChessLink => 38400,
        BoardKind::SaitekOsa => OSA_RATES[0],
        _ => 9600,
    };
    Serial {
        baud,
        data_bits: 8,
        parity: Parity::None,
        stop_bits: StopBits::One,
        dtr: baud == 9600 || kind == BoardKind::Bauerino,
        rts: true,
    }
}

/// Linux device nodes or the opaque HID paths returned by hidapi.
fn is_hid(path: &str) -> bool {
    path.starts_with("hid:")
        || Path::new(path)
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("hidraw"))
}

impl PcBoard {
    /// Keep the OSA control lines unchanged, including at 9600 baud.
    pub(crate) fn with_osa_baud(mut self, baud: u32) -> Self {
        if self.kind == BoardKind::SaitekOsa
            && let Some(line) = &mut self.serial
        {
            line.baud = baud;
        }
        self
    }

    /// The board at `path`: `kind` if given, else what its USB IDs say, else the e-board.
    pub(crate) fn at(path: &str, kind: Option<BoardKind>) -> PcBoard {
        let ids = if is_hid(path) {
            hidraw_ids(path)
        } else {
            serial_ids(path)
        };
        Self::from_ids(path, kind, ids)
    }

    pub(crate) fn from_ids(
        path: &str,
        kind: Option<BoardKind>,
        ids: Option<(u16, u16)>,
    ) -> PcBoard {
        // Bauerino manual, pp. 40 and 46: 38400 baud, v1 output. Keep DTR
        // asserted as in the Windows traces that actually received data.
        if ids == Some(ESPRESSIF_SERIAL)
            && !is_hid(path)
            && matches!(kind, None | Some(BoardKind::Certabo))
        {
            return PcBoard {
                path: path.to_string(),
                ids,
                kind: BoardKind::Bauerino,
                probe: &[BoardKind::Bauerino],
                serial: Some(default_line(BoardKind::Bauerino)),
                how: "Espressif USB serial (303a:1001), listening for Bauerino".into(),
            };
        }
        let known = ids.and_then(|(vid, pid)| usb::known(vid, pid));
        let how = match (kind, ids, known) {
            (Some(kind), ..) => format!("{kind} (--board)"),
            (None, Some((vid, pid)), Some(board)) => {
                format!("{} ({vid:04x}:{pid:04x})", board.name)
            }
            (None, Some((vid, pid)), None) => {
                format!("unknown USB device {vid:04x}:{pid:04x}, taken for an e-board")
            }
            (None, None, _) => "taken for an e-board".to_string(),
        };
        let serial = if is_hid(path) {
            None
        } else {
            Some(match (kind, known.and_then(|b| b.transport.serial())) {
                (None, Some(line)) => *line,
                (Some(kind), _) => default_line(kind),
                (None, None) => default_line(BoardKind::EBoard),
            })
        };
        PcBoard {
            path: path.to_string(),
            ids,
            kind: kind.or(known.map(|b| b.kind)).unwrap_or(BoardKind::EBoard),
            probe: if kind.is_some() {
                &[]
            } else {
                known.map_or(&[], |b| b.probe)
            },
            serial,
            how,
        }
    }

    /// Discover candidates without opening any serial port. A generic USB adapter
    /// might be connected to something other than a chessboard.
    pub(crate) fn candidates() -> Vec<(String, u16, u16)> {
        serialport::available_ports()
            .inspect_err(|e| diagnostics::event(format_args!("USB enumeration failed: {e}")))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|port| match port.port_type {
                serialport::SerialPortType::UsbPort(info) => {
                    Some((port.port_name, info.vid, info.pid))
                }
                _ => None,
            })
            .chain(hid_devices())
            .collect()
    }

    /// The first known board plugged in, of `kind` if given: serial ports, then HID devices.
    pub(crate) fn find(kind: Option<BoardKind>) -> Option<PcBoard> {
        Self::candidates()
            .into_iter()
            .find(|&(_, vid, pid)| {
                usb::known(vid, pid).is_some_and(|board| {
                    kind.is_none_or(|k| board.kind == k || board.probe.contains(&k))
                })
            })
            .map(|(path, vid, pid)| PcBoard::from_ids(&path, kind, Some((vid, pid))))
    }

    /// Called both for the initial connection and for each reconnect.
    pub(crate) fn open(&self) -> Result<Box<dyn BoardLink>, LinkError> {
        let id = self
            .ids
            .map_or_else(|| "unknown".into(), |(v, p)| format!("{v:04x}:{p:04x}"));
        let protocol = if self.probe.is_empty() {
            self.kind.to_string()
        } else {
            format!("automatic {:?}", self.probe)
        };
        let settings = self
            .serial
            .map_or_else(|| "HID".into(), |line| format!("{line:?}"));
        diagnostics::event(format_args!("opening USB {id} | {protocol} | {settings}"));
        match self.open_link() {
            Ok(link) => {
                diagnostics::event("USB opened");
                if let Some(ids) = link.hid_output_reports() {
                    diagnostics::event(format_args!("HID output reports: {ids:02x?}"));
                }
                Ok(Box::new(LoggedLink(link)))
            }
            Err(e) => {
                diagnostics::event(format_args!("USB open failed: {e}"));
                Err(e)
            }
        }
    }

    fn open_link(&self) -> Result<Box<dyn BoardLink>, LinkError> {
        match &self.serial {
            Some(line) => Ok(Box::new(
                SerialLink::open(&self.path, line, self.kind, self.probe)
                    .map_err(|e| LinkError::Io(e.into()))?,
            )),
            #[cfg(any(windows, target_os = "macos"))]
            None => Ok(Box::new(native_hid::Link::open(&self.path, self.kind)?)),
            #[cfg(not(any(windows, target_os = "macos")))]
            None => Ok(Box::new(HidrawLink::open(&self.path, self.kind)?)),
        }
    }
}

/// Shared by serial ports and HID. A read timeout with no bytes is normal.
pub(super) struct LoggedLink(pub(super) Box<dyn BoardLink>);

impl BoardLink for LoggedLink {
    fn kind(&self) -> BoardKind {
        self.0.kind()
    }

    fn hid_output_reports(&self) -> Option<&[u8]> {
        self.0.hid_output_reports()
    }

    fn probe(&self) -> &'static [BoardKind] {
        self.0.probe()
    }

    fn set_serial(&mut self, baud: u32, dtr: bool) -> Result<(), LinkError> {
        diagnostics::event(format_args!("set baud {baud}, DTR {dtr}"));
        self.0
            .set_serial(baud, dtr)
            .inspect_err(|e| diagnostics::event(format_args!("serial change failed: {e}")))
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        diagnostics::bytes("TX", bytes);
        self.0
            .write(bytes)
            .inspect_err(|e| diagnostics::event(format_args!("write failed: {e}")))
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        let n = self
            .0
            .read(buf, timeout)
            .inspect_err(|e| diagnostics::event(format_args!("read failed: {e}")))?;
        diagnostics::bytes("RX", &buf[..n]);
        Ok(n)
    }
}

/// A serial port's USB IDs, if it is a USB one (`/dev/serial/by-id/…` links followed).
fn serial_ids(path: &str) -> Option<(u16, u16)> {
    let wanted = std::fs::canonicalize(path).ok();
    serialport::available_ports()
        .ok()?
        .into_iter()
        .find(|port| {
            port.port_name == path
                || wanted.as_ref().is_some_and(|path| {
                    std::fs::canonicalize(&port.port_name).as_ref().ok() == Some(path)
                })
        })
        .and_then(|port| match port.port_type {
            serialport::SerialPortType::UsbPort(info) => Some((info.vid, info.pid)),
            _ => None,
        })
}

#[cfg(any(windows, target_os = "macos"))]
mod native_hid;
#[cfg(any(windows, target_os = "macos"))]
use native_hid::hid_devices;

#[cfg(any(windows, target_os = "macos"))]
fn hidraw_ids(path: &str) -> Option<(u16, u16)> {
    hid_devices()
        .into_iter()
        .find(|(p, _, _)| p == path)
        .map(|(_, v, p)| (v, p))
}

/// A HID device's USB IDs, from its `uevent` (`HID_ID=0003:00002D80:00008002`), and the
/// first usage page of its report descriptor.
#[cfg(not(any(windows, target_os = "macos")))]
fn hidraw_info(name: &str) -> Option<(u16, u16, Option<u16>)> {
    let device = Path::new("/sys/class/hidraw").join(name).join("device");
    let uevent = std::fs::read_to_string(device.join("uevent")).ok()?;
    let id = uevent.lines().find_map(|l| l.strip_prefix("HID_ID="))?;
    let mut parts = id.split(':');
    let _bus = parts.next()?;
    let vid = u32::from_str_radix(parts.next()?, 16).ok()?;
    let pid = u32::from_str_radix(parts.next()?, 16).ok()?;
    let page = std::fs::read(device.join("report_descriptor"))
        .ok()
        .and_then(|d| first_usage_page(&d));
    Some((u16::try_from(vid).ok()?, u16::try_from(pid).ok()?, page))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn hidraw_ids(path: &str) -> Option<(u16, u16)> {
    let name = Path::new(path).file_name()?.to_string_lossy().into_owned();
    hidraw_info(&name).map(|(vid, pid, _)| (vid, pid))
}

/// The HID devices whose IDs are a known board's, with the usage page its entry asks for.
#[cfg(not(any(windows, target_os = "macos")))]
fn hid_devices() -> Vec<(String, u16, u16)> {
    let Ok(entries) = std::fs::read_dir("/sys/class/hidraw") else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((vid, pid, page)) = hidraw_info(&name) else {
            continue;
        };
        let fits = usb::known(vid, pid).is_some_and(|board| match board.transport {
            Transport::Hid { usage_page } => usage_page.is_none() || usage_page == page,
            _ => false,
        });
        if fits {
            found.push((format!("/dev/{name}"), vid, pid));
        }
    }
    found.sort();
    found
}

/// The first usage page a HID report descriptor declares (its short items: a global item of
/// tag 0).
#[cfg(any(test, not(any(windows, target_os = "macos"))))]
fn first_usage_page(descriptor: &[u8]) -> Option<u16> {
    let mut i = 0;
    while let Some(&prefix) = descriptor.get(i) {
        if prefix == 0xFE {
            // A long item: its size, its tag, its data.
            let size = usize::from(*descriptor.get(i + 1)?);
            i += 3 + size;
            continue;
        }
        let size = match prefix & 3 {
            3 => 4,
            n => usize::from(n),
        };
        let data = descriptor.get(i + 1..i + 1 + size)?;
        if prefix & 0xFC == 0x04 {
            let value = data.iter().rev().fold(0u32, |v, &b| v << 8 | u32::from(b));
            return u16::try_from(value).ok();
        }
        i += 1 + size;
    }
    None
}

/// A real board on a USB serial port, at its line's settings.
pub(crate) struct SerialLink {
    port: Box<dyn serialport::SerialPort>,
    kind: BoardKind,
    probe: &'static [BoardKind],
}

impl std::fmt::Debug for SerialLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SerialLink")
            .field("port", &self.port.name())
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl SerialLink {
    pub(crate) fn open(
        path: &str,
        line: &Serial,
        kind: BoardKind,
        probe: &'static [BoardKind],
    ) -> Result<SerialLink, serialport::Error> {
        let mut port = serialport::new(path, line.baud)
            .data_bits(match line.data_bits {
                7 => serialport::DataBits::Seven,
                _ => serialport::DataBits::Eight,
            })
            .parity(match line.parity {
                Parity::None => serialport::Parity::None,
                Parity::Odd => serialport::Parity::Odd,
                Parity::Even => serialport::Parity::Even,
            })
            .stop_bits(match line.stop_bits {
                StopBits::Two => serialport::StopBits::Two,
                _ => serialport::StopBits::One,
            })
            .flow_control(serialport::FlowControl::None)
            .timeout(Duration::from_millis(20))
            .open()?;
        port.write_data_terminal_ready(line.dtr)?;
        port.write_request_to_send(line.rts)?;
        Ok(SerialLink { port, kind, probe })
    }
}

impl BoardLink for SerialLink {
    fn set_serial(&mut self, baud: u32, dtr: bool) -> Result<(), LinkError> {
        self.port
            .set_baud_rate(baud)
            .and_then(|()| self.port.write_data_terminal_ready(dtr))
            .map_err(|e| LinkError::Io(e.into()))
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        self.port.write_all(bytes)?;
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        self.port
            .set_timeout(timeout)
            .map_err(|e| LinkError::Io(e.into()))?;
        match self.port.read(buf) {
            Ok(n) => Ok(n),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Ok(0),
            Err(e) => Err(e.into()),
        }
    }

    fn kind(&self) -> BoardKind {
        self.kind
    }

    fn probe(&self) -> &'static [BoardKind] {
        self.probe
    }
}

/// Linux's `O_NONBLOCK`, for the HID device's reads.
#[cfg(target_os = "linux")]
const O_NONBLOCK: i32 = 0o4000;

/// A board on a Linux HID device (`/dev/hidrawN`): a write is one output report, its first byte
/// the report ID; a read is one input report (hidapi's way, as the CoreP4X's USB host does).
#[cfg(not(any(windows, target_os = "macos")))]
#[derive(Debug)]
pub(crate) struct HidrawLink {
    file: std::fs::File,
    outputs: Vec<u8>,
    kind: BoardKind,
}

#[cfg(not(any(windows, target_os = "macos")))]
impl HidrawLink {
    #[cfg(target_os = "linux")]
    pub(crate) fn open(path: &str, kind: BoardKind) -> Result<HidrawLink, LinkError> {
        use std::os::unix::fs::OpenOptionsExt;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(O_NONBLOCK)
            .open(path)?;
        let outputs = std::fs::canonicalize(path)
            .ok()
            .and_then(|path| {
                let device = Path::new("/sys/class/hidraw").join(path.file_name()?);
                std::fs::read(device.join("device/report_descriptor")).ok()
            })
            .map(|descriptor| usb::hid_output_reports(&descriptor))
            .unwrap_or_default();
        Ok(HidrawLink {
            file,
            outputs,
            kind,
        })
    }

    #[cfg(not(target_os = "linux"))]
    pub fn open(_path: &str, _kind: BoardKind) -> Result<HidrawLink, LinkError> {
        Err(LinkError::Io(std::io::Error::other(
            "HID devices are opened on Linux only",
        )))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
impl BoardLink for HidrawLink {
    fn hid_output_reports(&self) -> Option<&[u8]> {
        Some(&self.outputs)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        let n = self.file.write(bytes)?;
        if n != bytes.len() {
            return Err(LinkError::Io(std::io::Error::other("a report cut short")));
        }
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        let deadline = Instant::now() + timeout;
        loop {
            match self.file.read(buf) {
                Ok(n) => return Ok(n),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return Ok(0);
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn kind(&self) -> BoardKind {
        self.kind
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vendor page's first item (Chessnut's 0xFF00), a generic desktop one's, and a long item
    /// first.
    #[test]
    fn the_first_usage_page_is_read_from_a_descriptor() {
        assert_eq!(
            first_usage_page(&[0x06, 0x00, 0xFF, 0x09, 0x01]),
            Some(0xFF00)
        );
        assert_eq!(first_usage_page(&[0x05, 0x01, 0x09, 0x06]), Some(0x0001));
        assert_eq!(
            first_usage_page(&[0xFE, 0x01, 0x10, 0xAA, 0x05, 0x0C]),
            Some(0x000C)
        );
        assert_eq!(first_usage_page(&[0x09, 0x01]), None);
    }

    #[test]
    fn ft232_manual_protocol_uses_its_own_settings() {
        for (kind, baud, dtr) in [
            (BoardKind::EBoard, 9600, true),
            (BoardKind::ChessLink, 38400, false),
            (BoardKind::Certabo, 38400, false),
            (BoardKind::SaitekOsa, 1200, false),
        ] {
            let board = PcBoard::from_ids("COM7", Some(kind), Some((0x0403, 0x6001)));
            assert!(board.probe.is_empty());
            assert_eq!(board.serial.map(|s| (s.baud, s.dtr)), Some((baud, dtr)));
        }
        let osa = PcBoard::from_ids("COM7", Some(BoardKind::SaitekOsa), Some((0x0403, 0x6001)))
            .with_osa_baud(9600);
        assert_eq!(osa.serial.map(|s| (s.baud, s.dtr)), Some((9600, false)));
    }

    /// The Bauerino's port is any ESP32's: listened to when it is chosen, never found by itself,
    /// with DTR on as in the Windows traces.
    #[test]
    fn an_espressif_port_is_listened_to_with_dtr_on() {
        for kind in [None, Some(BoardKind::Certabo)] {
            let board = PcBoard::from_ids("COM5", kind, Some(ESPRESSIF_SERIAL));
            assert_eq!(board.kind, BoardKind::Bauerino);
            assert_eq!(board.probe, [BoardKind::Bauerino]);
            let line = board.serial.map(|s| (s.baud, s.dtr, s.rts));
            assert_eq!(line, Some((38400, true, true)));
        }
        let (vid, pid) = ESPRESSIF_SERIAL;
        assert!(usb::known(vid, pid).is_none());
    }

    /// A port of unknown IDs is an e-board at 9600 baud; `--board` sets its line.
    #[test]
    fn a_port_without_known_ids_takes_the_kinds_line() {
        let board = PcBoard::at("/dev/nonexistent-board", None);
        assert_eq!(board.kind, BoardKind::EBoard);
        assert_eq!(board.serial.map(|s| s.baud), Some(9600));
        let board = PcBoard::at("/dev/nonexistent-board", Some(BoardKind::SaitekOsa));
        assert_eq!(board.kind, BoardKind::SaitekOsa);
        assert_eq!(board.serial.map(|s| s.baud), Some(1200));
        assert!(board.probe.is_empty());
        let board = PcBoard::at("/dev/nonexistent-board", Some(BoardKind::ChessLink));
        assert_eq!(board.kind, BoardKind::ChessLink);
        assert_eq!(board.serial.map(|s| (s.baud, s.dtr)), Some((38400, false)));
        assert!(board.probe.is_empty());
    }
}
