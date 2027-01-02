//! The boards put on the desk, as their protocols and the traces of the real ones say they answer.

use std::sync::{Arc, Mutex, MutexGuard};

use femtochess_eboard_proto::certabo::{
    BLACK_EXTRA_QUEEN_FIELD, NO_PIECE, PieceId, WHITE_EXTRA_QUEEN_FIELD,
};
use femtochess_eboard_proto::{BoardEmulator, Field, PieceCode, chesslink};
use femtochess_platform::BoardKind;
use shakmaty::uci::UciMove;
use shakmaty::{Board, Square};

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_eboard_reader::BoardRequest;

use crate::desk::{Device, Shown};

pub(crate) const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR";

pub(crate) const FT232: (u16, u16) = (0x0403, 0x6001);
pub(crate) const FT_X: (u16, u16) = (0x0403, 0x6015);
pub(crate) const CP210X: (u16, u16) = (0x10C4, 0xEA60);
pub(crate) const CH340: (u16, u16) = (0x1A86, 0x7523);
pub(crate) const EBOARD: (u16, u16) = (0x04D8, 0x000A);

pub(crate) type Codes = [PieceCode; Field::COUNT];

pub(crate) fn codes(placement: &str) -> Codes {
    let board: Board = placement.parse().expect("a placement");
    codes_from_board(&board, Orientation::WhiteBottom)
}

pub(crate) fn field(name: &str) -> Field {
    let square: Square = name.parse().expect("a square");
    Orientation::WhiteBottom.field(square)
}

/// What a board and the hand that moves its pieces share.
pub(crate) struct Shared<T>(Arc<Mutex<T>>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Shared<T> {
        Shared(self.0.clone())
    }
}

impl<T> Shared<T> {
    pub(crate) fn new(board: T) -> Shared<T> {
        Shared(Arc::new(Mutex::new(board)))
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, T> {
        self.0.lock().expect("a board")
    }
}

/// The engine's move, asked for on this position.
pub(crate) fn engine_move(fen: &str, uci: &str, flip_opening: bool) -> BoardRequest {
    let position = femtochess_test_support::position(fen);
    let mv: UciMove = uci.parse().expect("a move");
    BoardRequest::EngineMove {
        mv: mv.to_move(&position).expect("a legal move"),
        before: Box::new(codes_from_board(
            shakmaty::Position::board(&position),
            Orientation::WhiteBottom,
        )),
        flip_opening,
    }
}

pub(crate) fn silent(_: &[u8], _: (u32, bool)) -> Vec<Vec<u8>> {
    Vec::new()
}

// The USB e-board, or a DGT behind an FT232.

pub(crate) type Eboard = Shared<BoardEmulator>;

pub(crate) fn eboard(placement: &str) -> Eboard {
    let mut board = BoardEmulator::new();
    board.set_all(&codes(placement));
    Shared::new(board)
}

impl Eboard {
    pub(crate) fn behind(&self, ids: (u16, u16)) -> Device {
        let board = self.clone();
        Device::usb(ids, 9600, move |bytes, _| {
            let mut board = board.lock();
            board.receive(bytes);
            said(&mut board)
        })
    }

    /// Puts a piece on a field, or takes it (`-`).
    pub(crate) fn put(
        &self,
        name: &'static str,
        piece: char,
    ) -> impl FnOnce() -> Vec<Vec<u8>> + Send + 'static {
        let board = self.clone();
        move || {
            let mut board = board.lock();
            let piece = PieceCode::from_fen_char(piece).unwrap_or_default();
            board.set(field(name), piece);
            said(&mut board)
        }
    }
}

/// A dump comes in USB packets of 32 bytes.
fn said(board: &mut BoardEmulator) -> Vec<Vec<u8>> {
    board.take_output().chunks(32).map(Vec::from).collect()
}

// Millennium's ChessLink.

pub(crate) type ChessLink = Shared<Codes>;

pub(crate) fn chesslink_board(placement: &str) -> ChessLink {
    Shared::new(codes(placement))
}

fn chesslink_status(codes: &Codes) -> Vec<u8> {
    let letters: String = codes.iter().map(|c| c.fen_char().unwrap_or('.')).collect();
    chesslink::encode(&format!("s{letters}"))
}

impl ChessLink {
    pub(crate) fn behind(&self, ids: (u16, u16)) -> Device {
        let board = self.clone();
        Device::usb(ids, 38400, move |bytes, _| {
            let text: String = bytes.iter().map(|&b| char::from(b & 0x7F)).collect();
            let say = |text: String| vec![chesslink::encode(&text)];
            match &text[..1] {
                "V" => say("v0110".into()),
                "S" => {
                    let status = chesslink_status(&board.lock());
                    status.chunks(32).map(Vec::from).collect()
                }
                "W" => say(format!("w{}", &text[1..5])),
                "R" => say(format!("r{}30", &text[1..3])),
                "L" | "X" => say(text[..1].to_lowercase()),
                _ => Vec::new(),
            }
        })
    }

    pub(crate) fn shows(&self, placement: &str) -> impl FnOnce() -> Vec<Vec<u8>> + Send + 'static {
        let (board, codes) = (self.clone(), codes(placement));
        move || {
            *board.lock() = codes;
            vec![chesslink_status(&codes)]
        }
    }
}

// Certabo.

/// A set of chips on a board: each piece of the starting position has its field's identity, and so
/// have the extra queens, which stand on d3 and d6 while the board learns them.
#[derive(Clone)]
pub(crate) struct Chips([PieceId; Field::COUNT]);

impl Chips {
    pub(crate) fn start_with_queens() -> Chips {
        let mut ids = [NO_PIECE; Field::COUNT];
        for (i, code) in codes(START).iter().enumerate() {
            if !code.is_empty() || [BLACK_EXTRA_QUEEN_FIELD, WHITE_EXTRA_QUEEN_FIELD].contains(&i) {
                ids[i] = [1, 0, 0, 0, i as u8 + 1];
            }
        }
        Chips(ids)
    }

    pub(crate) fn lift(mut self, from: &str) -> Chips {
        self.0[field(from).index()] = NO_PIECE;
        self
    }

    /// Puts on `to` the chip that stood on `from` at the start.
    pub(crate) fn put(mut self, from: &str, to: &str) -> Chips {
        self.0[field(to).index()] = [1, 0, 0, 0, field(from).index() as u8 + 1];
        self
    }

    pub(crate) fn mv(self, from: &str, to: &str) -> Chips {
        self.lift(from).put(from, to)
    }

    pub(crate) fn report(&self) -> Vec<u8> {
        let numbers: Vec<String> = self.0.iter().flatten().map(u8::to_string).collect();
        format!(":{}\r\n", numbers.join(" ")).into_bytes()
    }
}

/// The occupancy of a placement as a Sentio reports it: a byte per rank, file a in the high bit.
pub(crate) fn sentio(placement: &str) -> Vec<u8> {
    let codes = codes(placement);
    let mask = |rank: &[PieceCode]| {
        let full = rank.iter().zip(0..).filter(|(code, _)| !code.is_empty());
        full.fold(0u8, |mask, (_, i)| mask | 0x80 >> i).to_string()
    };
    let masks: Vec<String> = codes.chunks(8).map(mask).collect();
    format!(":{}\r\n", masks.join(" ")).into_bytes()
}

/// The same from a Bauerino, as its Windows traces have it: a space before the end of the line.
pub(crate) fn bauerino(placement: &str) -> Vec<u8> {
    let mut report = sentio(placement);
    report.splice(report.len() - 2.., *b" \r\n");
    report
}

// Chessnut.

/// A position report. `length` is its second byte: 0x24, or 0x3D from an Air over USB.
pub(crate) fn chessnut(placement: &str, length: u8) -> Vec<u8> {
    let codes = codes(placement);
    let nibble = |code: PieceCode| match code.fen_char() {
        None => 0,
        Some(c) => "-qkbpnRPrBNQK".find(c).expect("a piece") as u8,
    };
    let mut report = vec![0x01, length];
    for rank in codes.chunks(8) {
        for pair in rank.chunks(2).rev() {
            report.push(nibble(pair[0]) << 4 | nibble(pair[1]));
        }
    }
    report.resize(2 + usize::from(length), 0);
    report
}

/// A Chessnut over USB, which declares these output reports; what it answers to them.
pub(crate) fn chessnut_usb(
    outputs: &'static [u8],
    mut answers: impl FnMut(&[u8]) -> Vec<Vec<u8>> + Send + 'static,
) -> Device {
    Device {
        hid: Some(outputs),
        ..Device::new(BoardKind::Chessnut, move |bytes, _| answers(bytes))
    }
}

pub(crate) fn chessnut_bluetooth(
    mut answers: impl FnMut(&[u8]) -> Vec<Vec<u8>> + Send + 'static,
) -> Device {
    Device::new(BoardKind::Chessnut, move |bytes, _| answers(bytes))
}

// Saitek OSA.

const PROMPT: &[u8] = b">\x17";

/// A chess computer on an OSA link.
pub(crate) struct Computer {
    pieces: Codes,
    /// What it heard of a command, whose end has not come.
    line: String,
    /// The moves since the start of its game.
    history: Vec<String>,
    /// Its cable is out of the converter, which stays plugged in.
    pub unplugged: bool,
    /// The baud rate it was set to.
    baud: u32,
}

pub(crate) type Osa = Shared<Computer>;

pub(crate) fn osa(placement: &str, baud: u32) -> Osa {
    Shared::new(Computer {
        pieces: codes(placement),
        line: String::new(),
        history: Vec::new(),
        unplugged: false,
        baud,
    })
}

impl Computer {
    fn hears(&mut self, command: &[u8]) -> Vec<Vec<u8>> {
        if self.unplugged {
            return Vec::new();
        }
        self.line.push_str(&String::from_utf8_lossy(command));
        if !self.line.ends_with('\r') {
            return Vec::new();
        }
        let part = |text: &str| text.as_bytes().to_vec();
        let command = std::mem::take(&mut self.line);
        let mut parts = match command.trim_end() {
            "o" | "OPEN" => vec![
                format!("- Saitek OSA ({} baud), Ver", self.baud).into_bytes(),
                part("sion 1.5 -\r\n"),
            ],
            "POSITION" => self.diagram(),
            "GAME" => vec![format!("\r\n{}", self.history.concat()).into_bytes()],
            "NEW" => {
                self.pieces = codes(START);
                self.history.clear();
                vec![part("               New Game\r\n")]
            }
            "BOARD ON" | "BOARD OFF" | "ANALYSIS" | "PLAY" | "-" => Vec::new(),
            // The trace records the entire MOSAL message. The lamp block
            // leaves the diagram untouched until the sensors report a move.
            line if line.starts_with("$0E001B0008") => Vec::new(),
            // The player holds the black king on the way to c8.
            "$050010001B" => vec![part(
                "\r\n$1A011B00010880808647FF007480B54004201D801C00744C0044\r\n",
            )],
            other => match other.strip_prefix("MOVE ") {
                Some(mv) => vec![self.plays(&mv.to_lowercase())],
                // The Renaissance's trace at 9600 baud, through an FT232R.
                None => vec![part("\r\n"), part("???"), part("\r\n")],
            },
        };
        parts.push(PROMPT.to_vec());
        parts
    }

    fn diagram(&self) -> Vec<Vec<u8>> {
        let row = |rank: &[PieceCode]| {
            let letters = rank.iter().map(|c| c.fen_char().unwrap_or('-').to_string());
            format!("{}\r\n", letters.collect::<Vec<_>>().join(" ")).into_bytes()
        };
        self.pieces.chunks(8).map(row).collect()
    }

    /// Plays `e2-e4` or `e7-e8/q`, whoever's move it is; the line it prints.
    fn plays(&mut self, mv: &str) -> Vec<u8> {
        let (from, to) = (field(&mv[..2]).index(), field(&mv[3..5]).index());
        let letter = self.pieces[from].fen_char().expect("a piece to move");
        let white = letter.is_ascii_uppercase();
        let piece = letter.to_ascii_uppercase();
        let piece = Some(piece)
            .filter(|&p| p != 'P')
            .map_or(String::new(), String::from);
        let sign = if self.pieces[to].is_empty() { '-' } else { 'x' };
        let promotion = mv[5..].to_uppercase();
        self.pieces[to] = match promotion.chars().last() {
            Some(p) => PieceCode::from_fen_char(if white { p } else { p.to_ascii_lowercase() })
                .expect("a piece"),
            None => self.pieces[from],
        };
        self.pieces[from] = PieceCode::Empty;
        let mv = format!("{piece}{}{sign}{}{promotion}", &mv[..2], &mv[3..5]);
        let line = if white {
            format!("  1. {mv}   00:02  \r\n")
        } else {
            format!("                      {mv}   00:02\r\n")
        };
        self.history.push(line.clone());
        line.into_bytes()
    }
}

impl Osa {
    pub(crate) fn behind(&self, ids: (u16, u16)) -> Device {
        let (board, baud) = (self.clone(), self.lock().baud);
        Device::usb(ids, baud, move |command, _| board.lock().hears(command))
    }

    /// Chosen by hand, with its speed.
    pub(crate) fn chosen(&self) -> Device {
        let baud = self.lock().baud;
        Device {
            kind: BoardKind::SaitekOsa,
            probe: &[],
            line: Some((baud, false)),
            ..self.behind(FT232)
        }
        .shown(Shown::Text)
    }

    /// The player makes a move on it.
    pub(crate) fn play(&self, mv: &'static str) -> impl FnOnce() -> Vec<Vec<u8>> + Send + 'static {
        let board = self.clone();
        move || vec![board.lock().plays(mv)]
    }

    /// Something else is done on it, which it says with this line.
    pub(crate) fn turns_to(
        &self,
        placement: &str,
        line: &'static str,
    ) -> impl FnOnce() -> Vec<Vec<u8>> + Send + 'static {
        let (board, codes) = (self.clone(), codes(placement));
        move || {
            let mut board = board.lock();
            board.pieces = codes;
            board.history.pop();
            if codes == crate::boards::codes(START) {
                board.history.clear();
            }
            vec![line.as_bytes().to_vec()]
        }
    }
}
