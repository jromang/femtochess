//! Certabo's reports: text lines of numbers, the RFID identities of the pieces on a board that
//! recognises them, or which fields are occupied on one that does not; the pieces' identities
//! learnt from the starting position (the calibration); identities into pieces.
//!
//! Ported from PicoChess's `eboard/certabo/parser.py` (GPL-3.0-or-later): `Parser`,
//! `CertaboCalibrator`, `CalibrationSquare` and `CertaboBoardMessageParser`, their names kept.

use std::collections::{HashMap, VecDeque};

use crate::field::{Field, PieceCode};

/// The five numbers a piece's RFID chip answers with.
pub type PieceId = [u8; 5];

/// What an empty field reports.
pub const NO_PIECE: PieceId = [0; 5];

/// The fields where the calibration may find an extra queen of each side, d6 and d3 (PicoChess's
/// `BLACK_EXTRA_QUEEN_SQUARE` and `WHITE_EXTRA_QUEEN_SQUARE`, in the board's own numbering, which
/// is the order of its reports).
pub const BLACK_EXTRA_QUEEN_FIELD: usize = 19;
pub const WHITE_EXTRA_QUEEN_FIELD: usize = 43;

/// Below this, bytes are kept until more come (PicoChess waits for more than 15).
const SHORT: usize = 15;
/// What is kept of a report that never ends, at most: a report of identities is about 1.4 KB.
const MAX_BUFFER: usize = 8192;

/// What the board's text says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The board acknowledged lights: `D` for RGB lights, `L` for single ones.
    Leds { rgb: bool },
    /// The board's first report with more than eight numbers: it recognises the pieces.
    PieceRecognition,
    /// The identity on each field, in the board's numbering (a8 first).
    Pieces(Box<[PieceId; Field::COUNT]>),
    /// Each field's occupancy, from a board that does not recognise the pieces.
    Occupancy([bool; Field::COUNT]),
}

/// Splits the board's text into reports (`Parser`). Each report starts with `:` and ends with
/// CR LF; lines may be cut anywhere, even inside a number.
#[derive(Clone, Debug, Default)]
pub struct Parser {
    buffer: Vec<u8>,
    piece_recognition: bool,
}

impl Parser {
    pub fn new() -> Parser {
        Parser::default()
    }

    /// Forgets a report cut short (a new link), not whether the board recognises pieces.
    pub fn clear(&mut self) {
        self.buffer.clear();
    }

    /// The USB IDs also match ESP32 consoles. Require a framed v1 report
    /// before writing to one. Boot messages must never start RFID calibration.
    pub(super) fn parse_bauerino(&mut self, msg: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        for &byte in msg {
            // A new colon always wins over a partial frame. A full report
            // needs at most 35 bytes, including spaces and CR LF.
            if byte == b':' || self.buffer.len() == 64 {
                self.buffer.clear();
            }
            self.buffer.push(byte);
            if byte == b'\n' {
                if let Some(ranks) = bauerino_ranks(&self.buffer) {
                    events.push(occupancy(ranks));
                }
                self.buffer.clear();
            }
        }
        events
    }

    /// The events in `msg`, after what was kept of the previous bytes (`Parser.parse`).
    pub fn parse(&mut self, msg: &[u8]) -> Vec<Event> {
        let mut data = std::mem::take(&mut self.buffer);
        data.extend_from_slice(msg);
        let mut events = Vec::new();
        if data.len() <= SHORT {
            self.buffer = data;
            return events;
        }
        if !data.windows(2).any(|w| w == b"\r\n") {
            self.keep(data);
            return events;
        }
        let parts: Vec<&[u8]> = data.split(|&b| b == b':').collect();
        let last = parts.len() - 1;
        for (index, part) in parts.iter().enumerate() {
            if !part.is_empty() && !self.parse_part(part, &mut events) && index == last {
                // The last report is cut short: kept with its colon, for the next bytes.
                if let Some(position) = data.len().checked_sub(part.len() + 1) {
                    let rest = data[position..].to_vec();
                    self.keep(rest);
                }
                break;
            }
        }
        events
    }

    fn keep(&mut self, mut data: Vec<u8>) {
        if data.len() > MAX_BUFFER {
            data.drain(..data.len() - MAX_BUFFER);
        }
        self.buffer = data;
    }

    /// One report (`Parser._parse`): whether it was whole.
    fn parse_part(&mut self, part: &[u8], events: &mut Vec<Event>) -> bool {
        if part.contains(&b'L') {
            events.push(Event::Leds { rgb: false });
        }
        if part.contains(&b'D') {
            events.push(Event::Leds { rgb: true });
        }
        // CR, LF and the acknowledgements go, even inside a number cut by a line break.
        let text: Vec<u8> = part
            .iter()
            .copied()
            .filter(|b| !matches!(b, b'\r' | b'\n' | b'L' | b'D' | b'*'))
            .collect();
        let text = String::from_utf8_lossy(&text);
        let numbers: Vec<&str> = text.split_whitespace().collect();
        if !self.piece_recognition && numbers.len() > 8 {
            self.piece_recognition = true;
            events.push(Event::PieceRecognition);
        }
        if self.piece_recognition {
            parse_with_piece_info(&numbers, events)
        } else {
            parse_without_piece_info(&numbers, events)
        }
    }
}

/// 64 identities of five numbers (`Parser._parse_with_piece_info`).
fn parse_with_piece_info(numbers: &[&str], events: &mut Vec<Event>) -> bool {
    if numbers.len() < 5 * Field::COUNT {
        return false;
    }
    let mut board = Box::new([NO_PIECE; Field::COUNT]);
    for (field, id) in board.iter_mut().enumerate() {
        for (i, byte) in id.iter_mut().enumerate() {
            match numbers[field * 5 + i].parse::<u8>() {
                Ok(n) => *byte = n,
                Err(_) => return false,
            }
        }
    }
    events.push(Event::Pieces(board));
    true
}

/// A complete Bauerino v1 report with exactly eight unsigned rank masks.
fn bauerino_ranks(line: &[u8]) -> Option<[u8; 8]> {
    let line = line.strip_prefix(b":")?.strip_suffix(b"\r\n")?;
    let mut numbers = std::str::from_utf8(line).ok()?.split_ascii_whitespace();
    let mut ranks = [0; 8];
    for rank in &mut ranks {
        *rank = numbers.next()?.parse().ok()?;
    }
    numbers.next().is_none().then_some(ranks)
}

/// PicoChess also accepts signed rank masks (`Parser._parse_without_piece_info`).
fn parse_without_piece_info(numbers: &[&str], events: &mut Vec<Event>) -> bool {
    if numbers.len() < 8 {
        return false;
    }
    let mut ranks = [0; 8];
    for (rank, number) in ranks.iter_mut().zip(numbers) {
        // Any other number is two of them run together, or part of one.
        let signed = || number.parse().ok().map(i8::cast_unsigned);
        let Some(mask) = number.parse().ok().or_else(signed) else {
            return false;
        };
        *rank = mask;
    }
    events.push(occupancy(ranks));
    true
}

/// Eight bytes, one per rank from the eighth, file a in the high bit.
fn occupancy(ranks: [u8; 8]) -> Event {
    Event::Occupancy(std::array::from_fn(|i| {
        ranks[i / 8] & (0x80 >> (i % 8)) != 0
    }))
}

/// One field of the calibration (`CalibrationSquare`).
#[derive(Clone, Debug)]
struct CalibrationSquare {
    field: usize,
    piece_id: Option<PieceId>,
}

impl CalibrationSquare {
    /// The identity seen on more than half the reports, if it is a piece, or nothing on an extra
    /// queen's field (`calibrate_piece`).
    fn calibrate_piece(&mut self, received: &[[PieceId; Field::COUNT]]) {
        let mut counts: Vec<(PieceId, usize)> = Vec::new();
        for board in received {
            let id = board[self.field];
            match counts.iter_mut().find(|(seen, _)| *seen == id) {
                Some((_, count)) => *count += 1,
                None => counts.push((id, 1)),
            }
        }
        if let Some((id, _)) = counts.iter().find(|&&(id, count)| {
            count > received.len() / 2 && (id != NO_PIECE || self.is_extra_queen_field())
        }) {
            self.piece_id = Some(*id);
        }
    }

    fn is_extra_queen_field(&self) -> bool {
        self.field == BLACK_EXTRA_QUEEN_FIELD || self.field == WHITE_EXTRA_QUEEN_FIELD
    }

    /// The piece the starting position has here (`get_stone`); empty for an extra queen's field
    /// that was found empty.
    fn stone(&self) -> Option<PieceCode> {
        let letter = match self.field {
            8..16 => 'p',
            48..56 => 'P',
            0 | 7 => 'r',
            1 | 6 => 'n',
            2 | 5 => 'b',
            3 | BLACK_EXTRA_QUEEN_FIELD => 'q',
            4 => 'k',
            56 | 63 => 'R',
            57 | 62 => 'N',
            58 | 61 => 'B',
            59 | WHITE_EXTRA_QUEEN_FIELD => 'Q',
            60 => 'K',
            _ => return None,
        };
        if self.piece_id == Some(NO_PIECE) {
            return Some(PieceCode::Empty);
        }
        PieceCode::from_fen_char(letter)
    }
}

/// Which piece each identity is.
pub type Stones = HashMap<PieceId, PieceCode>;

/// Learns the pieces' identities from the starting position, and the extra queens on d6 and d3
/// if they are there (`CertaboCalibrator`): each of these fields must show the same identity on
/// more than half of seven reports or more.
#[derive(Clone, Debug)]
pub struct Calibrator {
    squares: Vec<CalibrationSquare>,
    received: Vec<[PieceId; Field::COUNT]>,
    complete: bool,
}

impl Default for Calibrator {
    fn default() -> Calibrator {
        let fields = (0..16)
            .chain(48..64)
            .chain([BLACK_EXTRA_QUEEN_FIELD, WHITE_EXTRA_QUEEN_FIELD]);
        Calibrator {
            squares: fields
                .map(|field| CalibrationSquare {
                    field,
                    piece_id: None,
                })
                .collect(),
            received: Vec::new(),
            complete: false,
        }
    }
}

impl Calibrator {
    /// The reports it waits for, at least.
    pub const REPORTS: usize = 7;

    pub fn new() -> Calibrator {
        Calibrator::default()
    }

    /// One more report (`translate`): the identities once every field is learnt. After 16
    /// reports without, the 10 latest are kept (PicoChess's `calibration_error`).
    pub fn add(&mut self, board: &[PieceId; Field::COUNT]) -> Option<Stones> {
        self.received.push(*board);
        if self.received.len() < Self::REPORTS || self.complete {
            return None;
        }
        if self.check_pieces() {
            let stones = self
                .squares
                .iter()
                .filter_map(|square| Some((square.piece_id?, square.stone()?)))
                .collect();
            self.complete = true;
            return Some(stones);
        }
        if self.received.len() > 15 {
            self.received.drain(..self.received.len() - 10);
        }
        None
    }

    /// Learns what it can; whether every field is learnt (`check_pieces`).
    fn check_pieces(&mut self) -> bool {
        let mut all = true;
        for square in &mut self.squares {
            if square.piece_id.is_none() {
                square.calibrate_piece(&self.received);
                all &= square.piece_id.is_some();
            }
        }
        all
    }
}

/// Identities into pieces (`CertaboBoardMessageParser.translate`). With low-gain chips, each
/// field's piece is the one most of its three latest reports show (the latest on a tie).
#[derive(Clone, Debug)]
pub struct Translator {
    low_gain: bool,
    history: VecDeque<[PieceCode; Field::COUNT]>,
    last: Option<[PieceCode; Field::COUNT]>,
}

impl Translator {
    pub fn new(low_gain: bool) -> Translator {
        Translator {
            low_gain,
            history: VecDeque::new(),
            last: None,
        }
    }

    /// Forgets the reports seen (a new link): the next one is reported whatever it shows.
    pub fn clear(&mut self) {
        self.history.clear();
        self.last = None;
    }

    /// The pieces of a report, if they changed (`translate` and `_process_new_board`). An
    /// identity the calibration did not learn is an empty field.
    pub fn translate(
        &mut self,
        board: &[PieceId; Field::COUNT],
        stones: &Stones,
    ) -> Option<[PieceCode; Field::COUNT]> {
        let new = board.map(|id| stones.get(&id).copied().unwrap_or(PieceCode::Empty));
        let board = if self.low_gain {
            while self.history.len() > 2 {
                self.history.pop_front();
            }
            self.history.push_back(new);
            std::array::from_fn(|field| {
                // The latest first: it wins a tie.
                let mut votes: Vec<(PieceCode, usize)> = Vec::new();
                for board in self.history.iter().rev() {
                    let piece = board[field];
                    match votes.iter_mut().find(|(p, _)| *p == piece) {
                        Some((_, n)) => *n += 1,
                        None => votes.push((piece, 1)),
                    }
                }
                let most = votes.iter().map(|&(_, n)| n).max().unwrap_or(0);
                votes
                    .iter()
                    .find(|&&(_, n)| n == most)
                    .map_or(PieceCode::Empty, |&(p, _)| p)
            })
        } else {
            new
        };
        if self.last == Some(board) {
            return None;
        }
        self.last = Some(board);
        Some(board)
    }
}
