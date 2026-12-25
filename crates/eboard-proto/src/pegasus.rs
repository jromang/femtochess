//! The Pegasus board's Bluetooth LE protocol, board side: phone apps use our e-board as if it
//! were a Pegasus.
//!
//! Reverse-engineered by DGTCentaurMods (<https://dgtcentaurmods.github.io/pegasus-protocol>,
//! and their `game/pegasus.py` emulator). It runs over the Nordic UART service, with the USB
//! protocol's framing. The Pegasus senses occupancy only: piece codes become 0 or 1. Its LEDs do
//! not exist on our board; their requests come out as [`Event`]s for the screen and the voice.

use crate::codec::frame;
use crate::field::{Field, PieceCode};

/// Nordic UART service.
pub const SERVICE_UUID: &str = "6e400001-b5a3-f393-e0a9-e50e24dcca9e";
/// The app writes commands here.
pub const RX_UUID: &str = "6e400002-b5a3-f393-e0a9-e50e24dcca9e";
/// The board notifies its messages here.
pub const TX_UUID: &str = "6e400003-b5a3-f393-e0a9-e50e24dcca9e";
/// Advertised name of the DGTCentaurMods emulator, known to be found by the apps.
pub const DEFAULT_NAME: &str = "PCS-REVII-081500";

/// The manufacturer's text the apps check, exactly as the board sends it.
pub const TRADEMARK: &str = "Digital Game Technology\r\nCopyright (c) 2021 DGT\r\n\
software version: 1.00, build: 210722\r\nhardware version: 1.00, serial no: PXXXXXXXXX";

/// Message ids, board to app.
pub mod id {
    pub const BOARD_DUMP: u8 = 134;
    pub const FIELD_UPDATE: u8 = 142;
    pub const REPLY_I: u8 = 143;
    pub const REPLY_F: u8 = 144;
    pub const SERIAL_NR: u8 = 145;
    pub const TRADEMARK: u8 = 146;
    pub const VERSION: u8 = 147;
    pub const HW_VERSION: u8 = 150;
    pub const BATTERY: u8 = 160;
    pub const LONG_SERIAL_NR: u8 = 162;
    pub const REPLY_V: u8 = 163;
    pub const LOCK_STATE: u8 = 164;
    pub const DEVKEY_STATE: u8 = 165;
}

/// First byte of the developer key the apps send to unlock the board.
const DEVELOPER_KEY: u8 = 99;
/// First byte of an LED command.
const LED: u8 = 96;
/// Battery: about 100 % (value × 114 / 100), and the charger byte the emulator sends.
const BATTERY: [u8; 9] = [0x58, 0, 0, 0, 0, 0, 0, 0, 2];

/// Squares the app asks to light, to show a move or an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leds {
    /// In the board's numbering (0 = a8 … 63 = h1), in the order given (from, then to).
    pub fields: Vec<Field>,
    pub speed: u8,
    pub blink: bool,
    pub intensity: u8,
}

/// What the app asked for, beyond the replies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The app sent its developer key: it is connected and in control.
    Unlocked,
    Leds(Leds),
    LedsOff,
}

/// An emulated Pegasus board.
#[derive(Clone, Debug)]
pub struct PegasusBoard {
    occupied: Option<[bool; Field::COUNT]>,
    outgoing: Vec<Vec<u8>>,
    serial: [u8; 5],
    long_serial: [u8; 10],
}

impl PegasusBoard {
    /// A board with these serial numbers (ASCII digits are safest).
    pub fn new(serial: [u8; 5], long_serial: [u8; 10]) -> PegasusBoard {
        PegasusBoard {
            occupied: None,
            outgoing: Vec::new(),
            serial,
            long_serial,
        }
    }

    /// Handles one write from the app.
    pub fn receive(&mut self, data: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        match data {
            [DEVELOPER_KEY, ..] => {
                self.send(id::DEVKEY_STATE, &[1]);
                events.push(Event::Unlocked);
            }
            [LED, 2, 0, 0] => {
                self.send(id::BATTERY, &BATTERY);
                events.push(Event::LedsOff);
            }
            [LED, n, 5, speed, blink, intensity, rest @ ..] => {
                let end = (usize::from(*n) + 2).saturating_sub(6).min(rest.len());
                // The list ends with a 0 that is not a field (field 0, a8, is told by the length).
                let ids = rest[..end].strip_suffix(&[0]).unwrap_or(&rest[..end]);
                events.push(Event::Leds(Leds {
                    fields: ids.iter().filter_map(|&f| Field::new(f)).collect(),
                    speed: *speed,
                    blink: *blink != 0,
                    intensity: *intensity,
                }));
            }
            [LED, ..] => {}
            commands => {
                for &command in commands {
                    self.command(command);
                }
            }
        }
        events
    }

    fn command(&mut self, command: u8) {
        match command {
            b'@' | b'L' => self.send(id::BATTERY, &BATTERY),
            b'B' => self.send_dump(),
            b'E' => self.send(id::SERIAL_NR, &self.serial.clone()),
            b'F' => self.send(id::REPLY_F, &[0]),
            b'G' => self.send(id::TRADEMARK, TRADEMARK.as_bytes()),
            b'H' => self.send(id::HW_VERSION, &[1, 0]),
            b'I' => self.send(id::REPLY_I, &[]),
            b'M' => self.send(id::VERSION, &[1, 0]),
            b'U' => self.send(id::LONG_SERIAL_NR, &self.long_serial.clone()),
            b'V' => self.send(id::REPLY_V, &[0]),
            b'Y' => self.send(id::LOCK_STATE, &[0]),
            b'Z' => self.send(id::DEVKEY_STATE, &[0]),
            // 'D' (send updates) needs no reply: updates always go out.
            _ => {}
        }
    }

    /// The pieces on our board: the app gets the fields that emptied, then those that filled.
    pub fn set_pieces(&mut self, codes: &[PieceCode; Field::COUNT]) {
        let now = codes.map(|c| !c.is_empty());
        if let Some(before) = self.occupied {
            for placed in [false, true] {
                for field in Field::all() {
                    let i = field.index();
                    if before[i] != now[i] && now[i] == placed {
                        self.send(id::FIELD_UPDATE, &[field.byte(), u8::from(placed)]);
                    }
                }
            }
        }
        self.occupied = Some(now);
    }

    /// The notifications to send, one message each.
    pub fn take_notifications(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.outgoing)
    }

    fn send_dump(&mut self) {
        let occupied = self.occupied.unwrap_or([false; Field::COUNT]);
        self.send(id::BOARD_DUMP, &occupied.map(u8::from));
    }

    fn send(&mut self, id: u8, payload: &[u8]) {
        self.outgoing.push(frame(id, payload));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> PegasusBoard {
        PegasusBoard::new(*b"12345", *b"1234567890")
    }

    fn start() -> [PieceCode; 64] {
        let mut codes = [PieceCode::Empty; 64];
        for (i, c) in codes.iter_mut().enumerate() {
            if !(16..48).contains(&i) {
                *c = PieceCode::WhitePawn;
            }
        }
        codes
    }

    #[test]
    fn answers_the_apps_commands() {
        let mut b = board();
        b.receive(b"GMHLUEZ");
        let out = b.take_notifications();
        let heads: Vec<&[u8]> = out.iter().map(|m| &m[..3]).collect();
        assert_eq!(
            heads,
            [
                &[146, 1, 8][..],
                &[147, 0, 5],
                &[150, 0, 5],
                &[160, 0, 12],
                &[162, 0, 13],
                &[145, 0, 8],
                &[165, 0, 4],
            ]
        );
        assert_eq!(&out[0][3..], TRADEMARK.as_bytes());
        assert_eq!(out[0].len(), 136);
    }

    #[test]
    fn the_developer_key_unlocks() {
        let mut b = board();
        let events = b.receive(&[99, 7, 190, 245, 174, 221, 169, 95, 0]);
        assert_eq!(events, [Event::Unlocked]);
        assert_eq!(b.take_notifications(), [vec![165, 0, 4, 1]]);
    }

    #[test]
    fn dumps_occupancy_and_reports_lifts_then_placements() {
        let mut b = board();
        b.set_pieces(&start());
        b.receive(b"B");
        let dump = b.take_notifications().remove(0);
        assert_eq!(&dump[..3], &[134, 0, 67]);
        assert_eq!(dump[3..].iter().map(|&o| u32::from(o)).sum::<u32>(), 32);

        // e2-e4 seen at once: e2 (field 52) emptied, e4 (field 36) filled.
        let mut codes = start();
        codes[52] = PieceCode::Empty;
        codes[36] = PieceCode::WhitePawn;
        b.set_pieces(&codes);
        assert_eq!(
            b.take_notifications(),
            [vec![142, 0, 5, 52, 0], vec![142, 0, 5, 36, 1]]
        );
    }

    #[test]
    fn led_commands_become_events() {
        let mut b = board();
        // The protocol description's example: a8 then a7, speed 7, intensity 1.
        let events = b.receive(&[96, 7, 5, 7, 0, 1, 0, 8, 0]);
        let expected = Leds {
            fields: vec![Field::new(0).expect("a8"), Field::new(8).expect("a7")],
            speed: 7,
            blink: false,
            intensity: 1,
        };
        assert_eq!(events, [Event::Leds(expected)]);
        assert!(b.take_notifications().is_empty());

        assert_eq!(b.receive(&[96, 2, 0, 0]), [Event::LedsOff]);
        assert_eq!(b.take_notifications()[0][0], id::BATTERY);
    }
}
