//! Commands, messages and their wire format.

use crate::field::{Field, PieceCode};

/// Set on the first byte of every message from the board, and on no other byte of a frame
/// header.
pub const MESSAGE_BIT: u8 = 0x80;

/// Size of a message header: id and two size bytes.
const HEADER: usize = 3;

/// One-byte commands from the host to the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Back to idle: stop sending updates.
    Reset,
    /// Ask for the clock's times.
    SendClock,
    /// Ask for a dump of the whole board.
    SendBoard,
    /// Send field updates and clock times as they change.
    SendUpdate,
    /// Send field updates as they change.
    SendUpdateBoard,
    /// Ask for the serial number.
    ReturnSerialNr,
    /// Ask for the bus address.
    ReturnBusAddress,
    /// Ask for the trademark string.
    SendTrademark,
    /// Ask for the moves stored in the board's memory.
    SendEeMoves,
    /// Like [`Command::SendUpdate`], with fewer clock messages.
    SendUpdateNice,
    /// Ask for the battery status (wireless models).
    SendBatteryStatus,
    /// Ask for the firmware version.
    SendVersion,
    /// Any other byte.
    Other(u8),
}

impl Command {
    /// Decodes a command byte.
    pub const fn from_byte(byte: u8) -> Command {
        match byte {
            0x40 => Command::Reset,
            0x41 => Command::SendClock,
            0x42 => Command::SendBoard,
            0x43 => Command::SendUpdate,
            0x44 => Command::SendUpdateBoard,
            0x45 => Command::ReturnSerialNr,
            0x46 => Command::ReturnBusAddress,
            0x47 => Command::SendTrademark,
            0x49 => Command::SendEeMoves,
            0x4B => Command::SendUpdateNice,
            0x4C => Command::SendBatteryStatus,
            0x4D => Command::SendVersion,
            other => Command::Other(other),
        }
    }

    /// Encodes the command for the wire.
    pub const fn byte(self) -> u8 {
        match self {
            Command::Reset => 0x40,
            Command::SendClock => 0x41,
            Command::SendBoard => 0x42,
            Command::SendUpdate => 0x43,
            Command::SendUpdateBoard => 0x44,
            Command::ReturnSerialNr => 0x45,
            Command::ReturnBusAddress => 0x46,
            Command::SendTrademark => 0x47,
            Command::SendEeMoves => 0x49,
            Command::SendUpdateNice => 0x4B,
            Command::SendBatteryStatus => 0x4C,
            Command::SendVersion => 0x4D,
            Command::Other(byte) => byte,
        }
    }
}

/// Message ids, `MESSAGE_BIT` included.
pub mod id {
    pub const BOARD_DUMP: u8 = 0x86;
    pub const BWTIME: u8 = 0x8D;
    pub const FIELD_UPDATE: u8 = 0x8E;
    pub const EE_MOVES: u8 = 0x8F;
    pub const BUS_ADDRESS: u8 = 0x90;
    pub const SERIAL_NR: u8 = 0x91;
    pub const TRADEMARK: u8 = 0x92;
    pub const VERSION: u8 = 0x93;
    pub const BATTERY_STATUS: u8 = 0xA0;
    pub const LONG_SERIAL_NR: u8 = 0xA2;
}

/// A message from the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// The whole board, in the board's field numbering.
    BoardDump([PieceCode; Field::COUNT]),
    /// One field changed.
    FieldUpdate { field: Field, piece: PieceCode },
    /// The clock's times, raw.
    ClockTimes(Vec<u8>),
    /// The serial number.
    SerialNr(String),
    /// The long serial number.
    LongSerialNr(String),
    /// The manufacturer's string.
    Trademark(String),
    /// The firmware version.
    Version { major: u8, minor: u8 },
    /// Any other message, or a known one with an unexpected length.
    Other { id: u8, data: Vec<u8> },
}

impl Message {
    /// The message id, `MESSAGE_BIT` included.
    pub fn id(&self) -> u8 {
        match self {
            Message::BoardDump(_) => id::BOARD_DUMP,
            Message::FieldUpdate { .. } => id::FIELD_UPDATE,
            Message::ClockTimes(_) => id::BWTIME,
            Message::SerialNr(_) => id::SERIAL_NR,
            Message::LongSerialNr(_) => id::LONG_SERIAL_NR,
            Message::Trademark(_) => id::TRADEMARK,
            Message::Version { .. } => id::VERSION,
            Message::Other { id, .. } => *id,
        }
    }

    /// Encodes the message with its header.
    pub fn encode(&self) -> Vec<u8> {
        let data: Vec<u8> = match self {
            Message::BoardDump(squares) => squares.iter().map(|p| p.byte()).collect(),
            Message::FieldUpdate { field, piece } => vec![field.byte(), piece.byte()],
            Message::ClockTimes(data) | Message::Other { data, .. } => data.clone(),
            Message::SerialNr(text) | Message::LongSerialNr(text) | Message::Trademark(text) => {
                text.as_bytes().to_vec()
            }
            Message::Version { major, minor } => vec![*major, *minor],
        };
        frame(self.id(), &data)
    }

    fn parse(id: u8, data: &[u8]) -> Message {
        let other = || Message::Other {
            id,
            data: data.to_vec(),
        };
        match id {
            id::BOARD_DUMP => match <[u8; Field::COUNT]>::try_from(data) {
                Ok(bytes) => Message::BoardDump(bytes.map(PieceCode::from_byte)),
                Err(_) => other(),
            },
            id::FIELD_UPDATE => match (data, data.first().copied().and_then(Field::new)) {
                ([_, piece], Some(field)) => Message::FieldUpdate {
                    field,
                    piece: PieceCode::from_byte(*piece),
                },
                _ => other(),
            },
            id::BWTIME => Message::ClockTimes(data.to_vec()),
            id::SERIAL_NR => Message::SerialNr(text(data)),
            id::LONG_SERIAL_NR => Message::LongSerialNr(text(data)),
            id::TRADEMARK => Message::Trademark(text(data)),
            id::VERSION => match data {
                [major, minor] => Message::Version {
                    major: *major,
                    minor: *minor,
                },
                _ => other(),
            },
            _ => other(),
        }
    }
}

/// Builds a frame: id, size in two 7-bit halves (header included), data.
pub(crate) fn frame(id: u8, data: &[u8]) -> Vec<u8> {
    let size = data.len() + HEADER;
    let mut out = Vec::with_capacity(size);
    out.push(id | MESSAGE_BIT);
    let seven_bits = |n: usize| u8::try_from(n & 0x7F).unwrap_or(0x7F);
    out.push(seven_bits(size >> 7));
    out.push(seven_bits(size));
    out.extend_from_slice(data);
    out
}

/// Text fields are ASCII, sometimes padded with NULs or spaces.
fn text(data: &[u8]) -> String {
    String::from_utf8_lossy(data)
        .trim_end_matches(['\0', ' ', '\r', '\n'])
        .to_string()
}

/// Splits a byte stream from the board into messages, resynchronising on noise.
#[derive(Debug, Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    /// Largest frame accepted; anything bigger is treated as noise.
    pub const MAX_FRAME: usize = 1024;

    pub fn new() -> Decoder {
        Decoder::default()
    }

    /// Appends bytes received from the board.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The next complete message, if any. Bytes that cannot start a valid frame are dropped.
    pub fn next_message(&mut self) -> Option<Message> {
        loop {
            let start = self
                .buf
                .iter()
                .position(|b| b & MESSAGE_BIT != 0)
                .unwrap_or(self.buf.len());
            self.buf.drain(..start);
            let &[id, hi, lo, ..] = self.buf.as_slice() else {
                return None;
            };
            let size = (usize::from(hi) << 7) | usize::from(lo);
            if hi & MESSAGE_BIT != 0
                || lo & MESSAGE_BIT != 0
                || !(HEADER..=Self::MAX_FRAME).contains(&size)
            {
                self.buf.drain(..1);
                continue;
            }
            if self.buf.len() < size {
                return None;
            }
            let message = Message::parse(id, &self.buf[HEADER..size]);
            self.buf.drain(..size);
            return Some(message);
        }
    }

    /// Feeds bytes and returns every message completed by them.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Message> {
        self.push(bytes);
        std::iter::from_fn(|| self.next_message()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start_dump() -> [PieceCode; 64] {
        let rows = [
            "rnbqkbnr", "pppppppp", "........", "........", "........", "........", "PPPPPPPP",
            "RNBQKBNR",
        ];
        let mut squares = [PieceCode::Empty; 64];
        for (i, c) in rows.concat().chars().enumerate() {
            squares[i] = PieceCode::from_fen_char(c).unwrap_or_default();
        }
        squares
    }

    #[test]
    fn field_update_frame_matches_the_protocol() {
        let field = Field::from_file_rank(4, 3).expect("e4");
        let bytes = Message::FieldUpdate {
            field,
            piece: PieceCode::WhitePawn,
        }
        .encode();
        assert_eq!(bytes, vec![0x8E, 0x00, 0x05, 36, 1]);
    }

    #[test]
    fn board_dump_round_trips() {
        let dump = Message::BoardDump(start_dump());
        let bytes = dump.encode();
        assert_eq!(&bytes[..3], &[0x86, 0x00, 67]);
        assert_eq!(Decoder::new().feed(&bytes), vec![dump]);
    }

    #[test]
    fn decoder_handles_split_frames_and_noise() {
        let update = Message::FieldUpdate {
            field: Field::new(12).expect("field"),
            piece: PieceCode::Empty,
        };
        let version = Message::Version { major: 1, minor: 7 };
        let mut stream = vec![0x01, 0x7F];
        stream.extend(update.encode());
        stream.extend([0x8E, 0x80]); // broken header: dropped byte by byte
        stream.extend(version.encode());
        let mut decoder = Decoder::new();
        let mut out = Vec::new();
        for chunk in stream.chunks(2) {
            out.extend(decoder.feed(chunk));
        }
        assert_eq!(out, vec![update, version]);
    }

    #[test]
    fn long_text_sizes_use_both_halves() {
        let trademark = Message::Trademark("x".repeat(200));
        let bytes = trademark.encode();
        assert_eq!((bytes[1], bytes[2]), (1, 203 - 128));
        assert_eq!(Decoder::new().feed(&bytes), vec![trademark]);
    }

    #[test]
    fn commands_round_trip() {
        for byte in 0x40..=0x4Du8 {
            assert_eq!(Command::from_byte(byte).byte(), byte);
        }
    }
}
