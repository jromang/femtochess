//! Millennium's ChessLink module (the Exclusive and King Performance boards): pieces identified,
//! 81 lights at the fields' corners. USB serial at 38400 baud, 7-bit ASCII with odd parity in bit
//! 7, which the host adds and strips itself on an 8-bit line (as PicoChess does); every message
//! ends with a block parity, the XOR of its characters in two hex digits.
//!
//! The host sends one-letter commands (`V`ersion, `S`tatus, `L`EDs, `X` lights off, `W`rite and
//! `R`ead a setting, `T` reset); the board answers each with the lower-case letter, and reports
//! the 64 fields (`s`, a8 to h8, a7 … h1: the board's own numbering) when they change.
//!
//! Ported from PicoChess (`github.com/JohanSjoblom/picochess`, GPL-3.0-or-later):
//! `eboard/chesslink/chess_link_protocol.py`, `chess_link_usb.py`, `chess_link.py` and
//! `chess_link_agent.py`, themselves from Dominik Schlösser's python-mchess (MIT); the protocol
//! is published by its author, Dave Woodfield (python-mchess's `mchess/magic-board.md`).

use std::time::Duration;

use crate::field::{Field, PieceCode};
use crate::protocol::{Debounce, Protocol, Reading};

/// What the screen calls the board.
pub const NAME: &str = "Millennium ChessLink";

/// How long PicoChess waits for the version's answer when it probes a port (`PROBE_TIMEOUT`).
pub const PROBE_TIME: Duration = Duration::from_secs(5);

/// The lights' slot time, in units of 4.096 ms, and the pattern of a lit light: on for four
/// slots, off for four (`set_led`'s `freq` and `ontime1` defaults).
const SLOT: u8 = 0x20;
const LIT: u8 = 0x0F;

/// The board's answers and their lengths, the block parity included (`protocol_replies`).
const REPLIES: [(char, usize); 6] = [('v', 7), ('s', 67), ('l', 3), ('x', 3), ('w', 7), ('r', 7)];

/// The piece letters a status may hold (`figrep["ascii"]`, `.` for an empty field).
const LETTERS: &str = "PNBRQK.pnbrqk";

/// A character with odd parity in bit 7 (`add_odd_par`).
pub fn odd_parity(c: u8) -> u8 {
    let c = c & 0x7F;
    if c.count_ones().is_multiple_of(2) {
        c | 0x80
    } else {
        c
    }
}

/// Two upper-case hex digits (`hex2`).
fn hex2(n: u8) -> String {
    format!("{n:02X}")
}

/// The XOR of the characters (`add_block_crc`'s parity).
fn block_parity(text: &str) -> u8 {
    text.bytes().fold(0, |acc, b| acc ^ b)
}

/// A command as written: its block parity appended, each character with odd parity
/// (`write_mt`).
pub fn encode(command: &str) -> Vec<u8> {
    let parity = hex2(block_parity(command));
    command
        .bytes()
        .chain(parity.bytes())
        .map(odd_parity)
        .collect()
}

/// Whether a message's last two characters are its block parity (`check_block_crc`).
fn check_block_crc(message: &str) -> bool {
    message.len() > 2 && {
        let (body, crc) = message.split_at(message.len() - 2);
        crc == hex2(block_parity(body))
    }
}

/// The 81 lights' command lighting these fields (`set_led`): each field lights its four corners.
/// Light 1 is at a8's corner, light 9 at a1's, light 73 at h8's, light 81 at h1's.
pub fn leds(fields: &[Field]) -> Vec<u8> {
    if fields.is_empty() {
        return encode("X");
    }
    let mut lights = [0u8; 81];
    for field in fields {
        let (row, file) = (field.index() / 8, field.index() % 8);
        for x in [file, file + 1] {
            for y in [row, row + 1] {
                lights[x * 9 + y] = LIT;
            }
        }
    }
    let mut command = format!("L{}", hex2(SLOT));
    for light in lights {
        command.push_str(&hex2(light));
    }
    encode(&command)
}

/// A message from the board, its parity stripped and checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The 64 fields, in the board's numbering.
    Status([PieceCode; Field::COUNT]),
    /// The firmware's version, `01.10`.
    Version(String),
    /// A setting written or read: its address and value, in hex.
    Register {
        written: bool,
        address: String,
        value: String,
    },
    /// Lights set or switched off.
    LedsAck,
}

/// Splits the board's bytes into messages (`event_worker_thread`): a message starts with one of
/// the answers' letters, has that answer's length, and counts only with its block parity right.
#[derive(Clone, Debug, Default)]
pub struct Decoder {
    message: String,
    left: usize,
}

impl Decoder {
    pub fn new() -> Decoder {
        Decoder::default()
    }

    /// The messages these bytes complete. A message whose parity is wrong is dropped; what
    /// starts no message is ignored.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Reply> {
        let mut replies = Vec::new();
        for &byte in bytes {
            let c = char::from(byte & 0x7F);
            if self.left == 0 {
                if let Some(&(_, size)) = REPLIES.iter().find(|(letter, _)| *letter == c) {
                    self.message = c.to_string();
                    self.left = size - 1;
                }
                continue;
            }
            self.message.push(c);
            self.left -= 1;
            if self.left == 0 {
                let message = std::mem::take(&mut self.message);
                if check_block_crc(&message)
                    && let Some(reply) = parse(&message)
                {
                    replies.push(reply);
                }
            }
        }
        replies
    }
}

/// A whole message, its parity checked.
fn parse(message: &str) -> Option<Reply> {
    let body = message.get(1..message.len().checked_sub(2)?)?;
    match message.chars().next()? {
        's' => {
            let mut fields = [PieceCode::Empty; Field::COUNT];
            for (field, c) in fields.iter_mut().zip(body.chars()) {
                let i = LETTERS.find(c)?;
                *field = match LETTERS.as_bytes()[i] {
                    b'.' => PieceCode::Empty,
                    letter => PieceCode::from_fen_char(char::from(letter))?,
                };
            }
            Some(Reply::Status(fields))
        }
        'v' => Some(Reply::Version(format!(
            "{}.{}",
            body.get(..2)?,
            body.get(2..4)?
        ))),
        letter @ ('w' | 'r') => Some(Reply::Register {
            written: letter == 'w',
            address: body.get(..2)?.to_string(),
            value: body.get(2..4)?.to_string(),
        }),
        _ => Some(Reply::LedsAck),
    }
}

/// A ChessLink board, host side.
#[derive(Clone, Debug, Default)]
pub struct ChessLink {
    decoder: Decoder,
    outgoing: Vec<Vec<u8>>,
    last: Option<[PieceCode; Field::COUNT]>,
    recognised: bool,
    identified: bool,
}

impl ChessLink {
    pub fn new() -> ChessLink {
        ChessLink::default()
    }

    /// What PicoChess's agent sends on connecting (`ChessLinkAgent.__init__`): the version; the
    /// reports on any change, debounced over the board's scans (`set_debounce(4)`, setting 2 =
    /// 7); a scan every 100 ms (setting 1 = 48 × 2.048 ms), read before and after; the status.
    pub fn start_commands() -> Vec<Vec<u8>> {
        ["V", "W0207", "R01", "W0130", "R01", "S"]
            .into_iter()
            .map(encode)
            .collect()
    }
}

impl Protocol for ChessLink {
    fn name(&self) -> &str {
        NAME
    }

    fn start(&mut self, _now: Duration) {
        self.decoder = Decoder::new();
        self.last = None;
        self.outgoing.extend(Self::start_commands());
    }

    /// The version (`test_board`).
    fn probe(&mut self, _now: Duration) {
        self.outgoing.push(encode("V"));
    }

    fn probe_time(&self) -> Duration {
        PROBE_TIME
    }

    fn recognised(&self) -> bool {
        self.recognised
    }

    fn receive(&mut self, data: &[u8], _now: Duration) -> Vec<Reading> {
        let mut readings = Vec::new();
        for reply in self.decoder.feed(data) {
            self.recognised = true;
            match reply {
                Reply::Version(version) => {
                    self.identified = true;
                    readings.push(Reading::Identified(format!("{NAME} {version}")));
                }
                Reply::Status(fields) => {
                    if self.last != Some(fields) {
                        self.last = Some(fields);
                        readings.push(Reading::Pieces(fields));
                    }
                }
                Reply::Register {
                    written,
                    address,
                    value,
                } => readings.push(Reading::Note(format!(
                    "{NAME}: setting {address} {} {value}",
                    if written { "set to" } else { "is" }
                ))),
                Reply::LedsAck => {}
            }
        }
        readings
    }

    fn lights(&mut self, fields: &[Field], _now: Duration) {
        self.outgoing.push(leds(fields));
    }

    fn outgoing(&mut self, _now: Duration) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.outgoing)
    }

    /// The board debounces its reports itself.
    fn debounce(&self) -> Debounce {
        Debounce::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::field;

    /// A message as the board sends it: parity added to each character.
    fn from_board(text: &str) -> Vec<u8> {
        let crc = hex2(block_parity(text));
        text.bytes().chain(crc.bytes()).map(odd_parity).collect()
    }

    const START: &str = "rnbqkbnrpppppppp................................PPPPPPPPRNBQKBNR";

    /// The exchange in `chess_link.py`'s docstring, logged by python-mchess on a real board:
    /// `V56` sent as `d6 b5 b6`, the answer `v\xb01\xb0\xb374`.
    #[test]
    fn version_exchange_matches_the_recorded_bytes() {
        assert_eq!(encode("V"), vec![0xD6, 0xB5, 0xB6]);
        let mut board = ChessLink::new();
        let readings = board.receive(b"v\xb01\xb0\xb374", Duration::ZERO);
        assert_eq!(readings, vec![Reading::Identified(format!("{NAME} 01.03"))]);
        assert!(board.recognised());
    }

    #[test]
    fn parity_is_odd_on_every_byte() {
        for c in 0..128u8 {
            assert_eq!(odd_parity(c).count_ones() % 2, 1);
            assert_eq!(odd_parity(c) & 0x7F, c);
        }
    }

    #[test]
    fn start_sends_picochess_agents_commands() {
        let mut board = ChessLink::new();
        board.start(Duration::ZERO);
        let sent: Vec<String> = board
            .outgoing(Duration::ZERO)
            .iter()
            .map(|m| m.iter().map(|&b| char::from(b & 0x7F)).collect())
            .collect();
        // Each with its block parity, the XOR of its characters.
        assert_eq!(sent, ["V56", "W020752", "R0153", "W013055", "R0153", "S53"]);
    }

    /// A status in the published order (a8 … h8, a7 … h1) is the board's numbering; a piece
    /// moved is a new position; the same status again is not.
    #[test]
    fn status_reports_are_positions_in_the_published_order() {
        let mut board = ChessLink::new();
        board.start(Duration::ZERO);
        let mut stream = from_board(&format!("s{START}"));
        // e2 to e4.
        let mut moved: Vec<char> = START.chars().collect();
        moved[field("e2").index()] = '.';
        moved[field("e4").index()] = 'P';
        let moved: String = moved.into_iter().collect();
        stream.extend(from_board(&format!("s{START}")));
        stream.extend(from_board(&format!("s{moved}")));
        let readings = board.receive(&stream, Duration::ZERO);
        assert_eq!(readings.len(), 2);
        let Reading::Pieces(first) = &readings[0] else {
            panic!("a position");
        };
        assert_eq!(first[field("a8").index()], PieceCode::BlackRook);
        assert_eq!(first[field("e1").index()], PieceCode::WhiteKing);
        assert_eq!(first[field("d8").index()], PieceCode::BlackQueen);
        let Reading::Pieces(second) = &readings[1] else {
            panic!("a position");
        };
        assert_eq!(second[field("e4").index()], PieceCode::WhitePawn);
        assert_eq!(second[field("e2").index()], PieceCode::Empty);
    }

    /// Noise before a message, a message cut across reads, a wrong parity and a wrong piece
    /// letter: only whole, checked messages count.
    #[test]
    fn the_decoder_drops_what_does_not_check() {
        let mut board = ChessLink::new();
        let good = from_board(&format!("s{START}"));
        let mut bad = good.clone();
        let last = bad.len() - 1;
        bad[last] = odd_parity(b'0');
        let mut letters: Vec<u8> = format!("s{START}").into_bytes();
        letters[10] = b'Z';
        let wrong_letter = from_board(std::str::from_utf8(&letters).expect("ASCII"));
        let mut stream = vec![0x00, 0x7F, odd_parity(b'#')];
        stream.extend(&bad);
        stream.extend(&wrong_letter);
        stream.extend(&good);
        let mut readings = Vec::new();
        for chunk in stream.chunks(7) {
            readings.extend(board.receive(chunk, Duration::ZERO));
        }
        assert_eq!(readings.len(), 1);
        assert!(matches!(readings[0], Reading::Pieces(_)));
    }

    #[test]
    fn settings_read_back_are_noted() {
        let mut board = ChessLink::new();
        let readings = board.receive(&from_board("r0130"), Duration::ZERO);
        assert_eq!(
            readings,
            vec![Reading::Note(format!("{NAME}: setting 01 is 30"))]
        );
        assert!(board.receive(&from_board("x"), Duration::ZERO).is_empty());
    }

    /// e2 and e4 lit: each lights its four corners with the blinking pattern; none: `X`.
    #[test]
    fn lights_command_lights_each_fields_corners() {
        let sent = leds(&[field("e2"), field("e4")]);
        let text: String = sent.iter().map(|&b| char::from(b & 0x7F)).collect();
        assert_eq!(&text[..3], "L20");
        assert_eq!(text.len(), 3 + 81 * 2 + 2);
        assert!(check_block_crc(&text));
        let lit: Vec<usize> = (0..81)
            .filter(|i| &text[3 + i * 2..5 + i * 2] == "0F")
            .collect();
        // File e is the fifth column of lights (x = 4, 5); rank 4 is row 4 from the top (y = 4,
        // 5), rank 2 row 6 (y = 6, 7). Light n = x × 9 + y.
        assert_eq!(lit, vec![40, 41, 42, 43, 49, 50, 51, 52]);
        // Light 1 is a8's corner, light 81 h1's.
        let corners = leds(&[field("a8"), field("h1")]);
        let text: String = corners.iter().map(|&b| char::from(b & 0x7F)).collect();
        assert_eq!(&text[3..5], "0F");
        assert_eq!(&text[3 + 80 * 2..5 + 80 * 2], "0F");
        assert_eq!(leds(&[]), encode("X"));
    }

    #[test]
    fn probing_asks_for_the_version_only() {
        let mut board = ChessLink::new();
        board.probe(Duration::ZERO);
        assert_eq!(board.outgoing(Duration::ZERO), vec![encode("V")]);
        assert!(!board.recognised());
    }
}
