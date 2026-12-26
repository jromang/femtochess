//! The electronic chessboards a USB host recognises by their USB IDs: how to open each one (its
//! transport and its serial settings) and which protocol speaks to it ([`BoardKind`]).
//!
//! A board with a USB host (the CoreP4X) opens the first attached device found here; a device
//! that is not found is not an e-board FemtoChess knows. Several entries carry the generic IDs of
//! a USB-serial chip (Silicon Labs' CP210x, FTDI's FT232R…): any board or plain converter built on
//! that chip has the same IDs, so their [`BoardKind`] is the likeliest board, and their
//! [`KnownBoard::probe`] lists the boards to ask in turn: the first that answers is the board.
//!
//! Each entry says where its IDs and settings come from. PicoChess finds its serial boards by
//! trying every serial port of the system (DGT boards on any `ttyACM` or `ttyUSB`, Certabo and
//! ChessLink by their answer at 38400 baud) and lists no USB ID: the IDs come from elsewhere, said
//! entry by entry.

use crate::BoardKind;

/// How a USB e-board is driven: a class or a chip, and its settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    /// USB's communications class (CDC-ACM): a serial port in the board's own chip.
    CdcAcm(Serial),
    /// A Silicon Labs CP210x USB-serial chip.
    Cp210x(Serial),
    /// A WCH CH340/CH341 USB-serial chip.
    Ch34x(Serial),
    /// An FTDI USB-serial chip (FT232R, FT-X).
    Ftdi(Serial),
    /// USB's human interface class: reports rather than a byte stream. `usage_page`: the
    /// interface to take, when the device has several (its report descriptor's first usage page).
    Hid { usage_page: Option<u16> },
}

impl Transport {
    /// The serial settings, but for HID.
    pub fn serial(&self) -> Option<&Serial> {
        match self {
            Transport::CdcAcm(s)
            | Transport::Cp210x(s)
            | Transport::Ch34x(s)
            | Transport::Ftdi(s) => Some(s),
            Transport::Hid { .. } => None,
        }
    }

    /// The transport's name, for the log.
    pub fn name(&self) -> &'static str {
        match self {
            Transport::CdcAcm(_) => "CDC-ACM",
            Transport::Cp210x(_) => "CP210x",
            Transport::Ch34x(_) => "CH34x",
            Transport::Ftdi(_) => "FTDI",
            Transport::Hid { .. } => "HID",
        }
    }
}

/// Numbered Output reports in a HID descriptor. Report ID is global, so an Input
/// or Feature with the same ID does not by itself permit a write. Ignore long items
/// and discard incomplete descriptors instead of guessing at their capabilities.
pub fn hid_output_reports(mut descriptor: &[u8]) -> Vec<u8> {
    let mut ids = Vec::new();
    let mut stack = Vec::new();
    let mut id = 0;
    while let Some((&prefix, rest)) = descriptor.split_first() {
        let size = match prefix {
            0xfe => 2 + usize::from(rest.first().copied().unwrap_or(0)),
            _ if prefix & 3 == 3 => 4,
            _ => usize::from(prefix & 3),
        };
        let Some((data, tail)) = rest.split_at_checked(size) else {
            return Vec::new();
        };
        match prefix {
            0x85 => id = data[0],   // Report ID
            0xa4 => stack.push(id), // Push
            0xb4 => match stack.pop() {
                // Pop
                Some(saved) => id = saved,
                None => return Vec::new(),
            },
            _ if prefix & 0xfc == 0x90 && id != 0 && !ids.contains(&id) => ids.push(id),
            _ => {}
        }
        descriptor = tail;
    }
    ids
}

/// A serial line's settings, and the modem lines the host sets once it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Serial {
    pub baud: u32,
    pub data_bits: u8,
    pub parity: Parity,
    pub stop_bits: StopBits,
    /// Data terminal ready.
    pub dtr: bool,
    /// Request to send.
    pub rts: bool,
}

/// A serial line's parity, as USB's communications class numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parity {
    None = 0,
    Odd = 1,
    Even = 2,
}

/// A serial line's stop bits, as USB's communications class numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopBits {
    One = 0,
    OneAndHalf = 1,
    Two = 2,
}

/// 8N1 at `baud`, the modem lines as given.
const fn line(baud: u32, dtr: bool, rts: bool) -> Serial {
    Serial {
        baud,
        data_bits: 8,
        parity: Parity::None,
        stop_bits: StopBits::One,
        dtr,
        rts,
    }
}

/// An e-board FemtoChess recognises on a USB host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownBoard {
    /// What the log calls it.
    pub name: &'static str,
    pub vid: u16,
    /// The product IDs it may have, from the first to the last.
    pub pids: (u16, u16),
    pub transport: Transport,
    /// The likeliest board behind these IDs.
    pub kind: BoardKind,
    /// The boards to ask in turn when the IDs are a chip's own (any board, or a plain converter,
    /// built on that chip has them); empty when the IDs are the board's.
    pub probe: &'static [BoardKind],
}

impl KnownBoard {
    /// Whether a device with these IDs is this board.
    pub fn matches(&self, vid: u16, pid: u16) -> bool {
        vid == self.vid && (self.pids.0..=self.pids.1).contains(&pid)
    }
}

/// The e-board protocol's line: 9600 baud 8N1, DTR and RTS on. PicoChess opens its e-board so
/// (`dgt/board.py`, `_open_serial`: pyserial's 9600 baud by default, which raises both lines when
/// it opens a port), and Linux's CDC-ACM driver raises both on opening.
const EBOARD_LINE: Serial = line(9600, true, true);

/// Certabo and ChessLink use 38400 baud with DTR off and RTS on.
const LINE_38400: Serial = line(38400, false, true);

/// The e-boards known by their USB IDs, the most certain first.
pub const KNOWN: &[KnownBoard] = &[
    // The developer's e-board, read on 2026-12-12 (Linux: `04d8:000a`, Microchip's VID, the
    // board's own PID, native CDC-ACM, `ttyACM0`, firmware 3.01, 9600 8N1).
    KnownBoard {
        name: "USB e-board",
        vid: 0x04D8,
        pids: (0x000A, 0x000A),
        transport: Transport::CdcAcm(EBOARD_LINE),
        kind: BoardKind::EBoard,
        probe: &[],
    },
    // Chessnut's own SDK (github.com/chessnutech/EasyLinkSDK, MIT, `sdk/EasyLink.cpp`): VID
    // 0x2D80, a product ID whose high byte is 0x80 to 0x86, the HID interface of usage page
    // 0xFF00; its `fix_permissions_linux` shows a Chessnut Air at 2d80:8002. Which models each
    // high byte is, the SDK does not say. PicoChess drives Chessnut boards over Bluetooth only
    // (`eboard/chessnut/protocol.py`).
    KnownBoard {
        name: "Chessnut board",
        vid: 0x2D80,
        pids: (0x8000, 0x86FF),
        transport: Transport::Hid {
            usage_page: Some(0xFF00),
        },
        kind: BoardKind::Chessnut,
        probe: &[],
    },
    // Certabo: a Silicon Labs CP210x at 38400 baud. PicoChess (`eboard/certabo/usb_transport.py`):
    // 38400 baud, DTR off. github.com/gkalab/cer2nut (GPL-3.0, `main/cer2nut.cpp`), an ESP32-S3
    // host for a Certabo board: the CP210x driver, PID 0xEA60, 38400 8N1. 10c4:ea60 is the
    // CP2102/CP2104's own ID: the Millennium e-One (a CP210x, HIARCS's driver page) and any plain
    // CP210x converter look the same.
    KnownBoard {
        name: "Certabo board (or another CP210x device)",
        vid: 0x10C4,
        pids: (0xEA60, 0xEA60),
        transport: Transport::Cp210x(LINE_38400),
        kind: BoardKind::Certabo,
        probe: &[BoardKind::Certabo, BoardKind::ChessLink],
    },
    // Millennium's ChessLink module (the Exclusive and King Performance boards): an FTDI chip
    // (HIARCS's ChessLink driver page, hiarcs.com/eboard/ChessLinkDrivers.htm, names FTDI's
    // driver). PicoChess (`eboard/chesslink/chess_link_usb.py`): 38400 baud, DTR off, the
    // protocol's 7 data bits and odd parity added by the host to 8-bit bytes. The PIDs are FTDI's
    // own for the FT232R and the FT-X series, which the module's chip is not known to be: any
    // FTDI converter looks the same. A DGT USB board also reports 0403:6001, with
    // "FTDI" / "USB <-> Serial" as its only identification. Ask for a dump at 9600 first.
    KnownBoard {
        name: "FTDI FT232 (DGT, ChessLink, Certabo or Saitek OSA)",
        vid: 0x0403,
        pids: (0x6001, 0x6001),
        transport: Transport::Ftdi(EBOARD_LINE),
        kind: BoardKind::Unidentified,
        probe: &[
            BoardKind::EBoard,
            BoardKind::ChessLink,
            BoardKind::Certabo,
            BoardKind::SaitekOsa,
        ],
    },
    KnownBoard {
        name: "FTDI FT-X (ChessLink, Certabo, Saitek OSA)",
        vid: 0x0403,
        pids: (0x6015, 0x6015),
        transport: Transport::Ftdi(LINE_38400),
        kind: BoardKind::ChessLink,
        probe: &[
            BoardKind::ChessLink,
            BoardKind::Certabo,
            BoardKind::SaitekOsa,
        ],
    },
    // WCH's CH340 and CH341 (their own IDs, as Espressif's CH34x driver lists them): no e-board is
    // known to have one; a converter in front of a serial board (an RS-232 e-board, a Novag
    // Citrine at 57600 baud as PicoChess's `eboard/citrine/board.py` drives it, a Saitek OSA
    // interface) may. Opened at the e-board protocol's line, as PicoChess opens any `ttyUSB` for
    // its e-board.
    KnownBoard {
        name: "CH340 converter",
        vid: 0x1A86,
        pids: (0x7522, 0x7523),
        transport: Transport::Ch34x(EBOARD_LINE),
        kind: BoardKind::Unidentified,
        probe: &[BoardKind::EBoard],
    },
    KnownBoard {
        name: "CH341 converter",
        vid: 0x1A86,
        pids: (0x5523, 0x5523),
        transport: Transport::Ch34x(EBOARD_LINE),
        kind: BoardKind::Unidentified,
        probe: &[BoardKind::EBoard],
    },
];

/// The known board a device with these IDs is.
pub fn known(vid: u16, pid: u16) -> Option<&'static KnownBoard> {
    KNOWN.iter().find(|board| board.matches(vid, pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_output_items_declare_writable_report_ids() {
        let descriptor = [
            0x85, 0x21, 0x91, 0x02, 0xa4, // Output 21, push
            0x85, 0x41, 0x81, 0x02, 0xb1, 0x02, // Input and Feature 41
            0xfe, 2, 0, 0x91, 0x02, // long item containing a fake Output
            0xb4, 0x91, 0x02, // pop, another Output 21
            0x85, 0x0a, 0x92, 0x02, 0x01,
        ];
        assert_eq!(hid_output_reports(&descriptor), [0x21, 0x0a]);
        assert!(hid_output_reports(&descriptor[..descriptor.len() - 1]).is_empty());
        assert!(hid_output_reports(&[0x85, 0x41, 0x91, 2, 0xfe]).is_empty());
    }

    #[test]
    fn the_usb_eboard_is_known_and_spoken_to() {
        let board = known(0x04D8, 0x000A).expect("the e-board");
        assert_eq!(board.kind, BoardKind::EBoard);
        assert!(board.kind.supported());
        assert_eq!(board.transport, Transport::CdcAcm(EBOARD_LINE));
        assert_eq!(board.transport.serial().map(|s| s.baud), Some(9600));
        assert_eq!(known(0x04D8, 0x000B), None);
    }

    #[test]
    fn chessnut_boards_are_known_by_their_product_ids_high_byte() {
        let air = known(0x2D80, 0x8002).expect("a Chessnut Air");
        assert_eq!(air.kind, BoardKind::Chessnut);
        assert_eq!(
            air.transport,
            Transport::Hid {
                usage_page: Some(0xFF00)
            }
        );
        assert_eq!(air.transport.serial(), None);
        assert!(known(0x2D80, 0x86FF).is_some());
        assert_eq!(known(0x2D80, 0x8700), None);
        assert_eq!(known(0x2D80, 0x7FFF), None);
    }

    /// How each device's line is opened, as the real boards needed it: 8N1 for all, and the baud
    /// rate, DTR and RTS of each.
    #[test]
    fn each_line_is_opened_as_its_boards_need() {
        for (vid, pid, chip, baud, dtr) in [
            (0x04D8, 0x000A, "CDC-ACM", 9600, true),
            (0x10C4, 0xEA60, "CP210x", 38400, false),
            (0x0403, 0x6001, "FTDI", 9600, true),
            (0x0403, 0x6015, "FTDI", 38400, false),
            (0x1A86, 0x7522, "CH34x", 9600, true),
            (0x1A86, 0x7523, "CH34x", 9600, true),
            (0x1A86, 0x5523, "CH34x", 9600, true),
        ] {
            let board = known(vid, pid).expect("a known device");
            assert_eq!(board.transport.name(), chip, "{vid:04x}:{pid:04x}");
            let wanted = line(baud, dtr, true);
            assert_eq!(board.transport.serial(), Some(&wanted), "{}", board.name);
        }
    }

    /// A board's own IDs are sure; a chip's generic ones are probed, at their line's speed: the
    /// e-board at 9600 baud, Certabo and ChessLink at 38400.
    #[test]
    fn generic_ids_are_probed_at_their_lines_speed() {
        for board in KNOWN {
            let baud = board.transport.serial().map(|s| s.baud);
            match board.kind {
                BoardKind::EBoard | BoardKind::Chessnut => assert!(board.probe.is_empty()),
                BoardKind::Certabo | BoardKind::ChessLink => {
                    assert_eq!(baud, Some(38400), "{}", board.name);
                    assert!(board.probe.contains(&board.kind), "{}", board.name);
                    assert_eq!(
                        board.probe.contains(&BoardKind::SaitekOsa),
                        matches!(board.transport, Transport::Ftdi(_))
                    );
                }
                BoardKind::Unidentified if matches!(board.transport, Transport::Ftdi(_)) => {
                    assert_eq!(board.transport, Transport::Ftdi(EBOARD_LINE));
                    assert_eq!(
                        board.probe,
                        &[
                            BoardKind::EBoard,
                            BoardKind::ChessLink,
                            BoardKind::Certabo,
                            BoardKind::SaitekOsa
                        ]
                    );
                }
                _ => {
                    assert_eq!(baud, Some(9600), "{}", board.name);
                    assert_eq!(board.probe, &[BoardKind::EBoard], "{}", board.name);
                }
            }
            assert_eq!(
                board.kind.supported(),
                board.kind != BoardKind::Unidentified
            );
        }
    }

    /// A device is one board at most: no two entries share an ID.
    #[test]
    fn entries_do_not_overlap() {
        for (i, a) in KNOWN.iter().enumerate() {
            assert!(a.pids.0 <= a.pids.1, "{}", a.name);
            for b in &KNOWN[i + 1..] {
                let overlap = a.vid == b.vid && a.pids.0 <= b.pids.1 && b.pids.0 <= a.pids.1;
                assert!(!overlap, "{} and {}", a.name, b.name);
            }
        }
    }

    #[test]
    fn unknown_devices_are_not_boards() {
        // A USB stick, a keyboard.
        assert_eq!(known(0x0781, 0x5567), None);
        assert_eq!(known(0x046D, 0xC31C), None);
    }
}
