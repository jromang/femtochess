//! Chessnut's boards (Air, Pro, Evo, Move): pieces identified, a light under each field. The same
//! messages travel as USB HID reports (Chessnut's EasyLinkSDK) and as Bluetooth LE notifications
//! (PicoChess): the host switches the board to real-time mode, then the board reports its 64
//! fields as they change (`01 24` or `01 3D`, then 32 bytes of two fields each and a trailer),
//! and answers the battery and model requests. The host waits 200 ms between two of its
//! messages (the SDK's `WRITE_INTERVAL`).
//!
//! Ported from PicoChess (`github.com/JohanSjoblom/picochess`, GPL-3.0-or-later):
//! `eboard/chessnut/parser.py`, `command.py` and `protocol.py`, and `eboard/eboard.py`'s
//! `to_battery`; checked against Chessnut's own EasyLinkSDK (`github.com/chessnutech/EasyLinkSDK`,
//! MIT, `sdk/EasyLink.cpp`: the HID transport, the real-time mode, the pieces' codes, the lights,
//! the write interval). Which model answers which request is known from PicoChess's code only.
//!
//! Over Bluetooth LE, the board's name and characteristics ([`BLE_NAME`] and the `BLE_*_UUID`s)
//! come from PicoChess (`eboard/chessnut/protocol.py`, `eboard/ble_transport.py`) and Chessnut's
//! own description of its boards' Bluetooth interface (`github.com/chessnutech/Chessnut_eBoards`,
//! its README).

use std::collections::VecDeque;
use std::time::Duration;

use crate::field::{Field, PieceCode};
use crate::protocol::{Debounce, Protocol, Reading};

/// What the screen calls the board.
pub const NAME: &str = "Chessnut board";

/// PicoChess's move debouncer's wait for a Chessnut board.
pub const DEBOUNCE: Duration = Duration::from_millis(350);

/// Between two messages to the board, at least (EasyLinkSDK's `WRITE_INTERVAL`).
pub const WRITE_INTERVAL: Duration = Duration::from_millis(200);

/// How often PicoChess asks for the battery, or for the model while it is not known.
pub const POLL: Duration = Duration::from_secs(3);

/// Real-time mode: the board reports its fields as they change (`request_realtime_mode`, the
/// SDK's `switchRealTimeMode`).
pub const REALTIME: [u8; 3] = [0x21, 0x01, 0x00];

/// The battery of a Chessnut other than the Move, and of the Move (`request_battery_status`,
/// `request_battery_status_chessnut_move`).
pub const BATTERY: [u8; 3] = [0x29, 0x01, 0x00];
pub const BATTERY_MOVE: [u8; 3] = [0x41, 0x01, 0x0C];

/// PicoChess's Bluetooth model check (`query_files_count`). A Move answers both
/// requests in this single write. Other boards answer the second one only.
pub const FILES_MOVE: [u8; 3] = [0x41, 0x01, 0x15];
pub const FILES: [u8; 3] = [0x31, 0x01, 0x00];

/// What a Chessnut board's advertised name holds over Bluetooth LE ("Chessnut Air"…): PicoChess
/// takes the first board whose name holds it (`search_board("Chessnut")`).
pub const BLE_NAME: &str = "Chessnut";

/// Over Bluetooth LE, the characteristic the board notifies with its position (PicoChess's
/// `READ_CHARACTERISTIC`; Chessnut's "FEN data notification", in the service `1b7e8261…`).
pub const BLE_POSITION_UUID: &str = "1b7e8262-2877-41c3-b46e-cf057c562023";

/// The characteristic the host writes its messages to (PicoChess's `WRITE_CHARACTERISTIC`;
/// Chessnut's "Write commands", in the service `1b7e8271…`); PicoChess writes with a response.
pub const BLE_WRITE_UUID: &str = "1b7e8272-2877-41c3-b46e-cf057c562023";

/// The characteristic the board notifies with its replies (the battery, the model: Chessnut's
/// "Response notifications", in the same service as the writes). PicoChess does not subscribe to
/// it; a host that does gets both streams through the same [`Parser`].
pub const BLE_REPLIES_UUID: &str = "1b7e8273-2877-41c3-b46e-cf057c562023";

/// What is kept of a message cut short, at most.
const MAX_BUFFER: usize = 256;

/// Which Chessnut it is: their lights differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Air, Pro, Evo: one light per field, on or off.
    Regular,
    /// The Move (it moves its pieces itself): a colour per field.
    Move,
}

/// A piece's code in a report (`_to_stone`; the SDK's `CHESS_PIECES`).
fn piece(nibble: u8) -> Option<PieceCode> {
    Some(match nibble {
        0 => PieceCode::Empty,
        1 => PieceCode::BlackQueen,
        2 => PieceCode::BlackKing,
        3 => PieceCode::BlackBishop,
        4 => PieceCode::BlackPawn,
        5 => PieceCode::BlackKnight,
        6 => PieceCode::WhiteRook,
        7 => PieceCode::WhitePawn,
        8 => PieceCode::BlackRook,
        9 => PieceCode::WhiteBishop,
        10 => PieceCode::WhiteKnight,
        11 => PieceCode::WhiteQueen,
        12 => PieceCode::WhiteKing,
        _ => return None,
    })
}

/// Where a field is in a report's 32 bytes: each rank from the eighth takes four bytes, h and g
/// in the first (g in the high half), a and b in the last (a in the high half) (`_to_board`).
fn place(field: Field) -> (usize, bool) {
    let (row, file) = (field.index() / 8, field.index() % 8);
    (row * 4 + 3 - file / 2, file % 2 == 0)
}

/// The fields of a report's 32 bytes, if every code is a piece's.
pub fn decode_position(data: &[u8]) -> Option<[PieceCode; Field::COUNT]> {
    let mut fields = [PieceCode::Empty; Field::COUNT];
    for field in Field::all() {
        let (byte, high) = place(field);
        let byte = *data.get(byte)?;
        fields[field.index()] = piece(if high { byte >> 4 } else { byte & 0x0F })?;
    }
    Some(fields)
}

/// The lights of a Chessnut other than the Move: `0A 08`, then a byte per rank from the eighth,
/// file a in the high bit (`set_led_regular_chessnut`; the SDK's `setLed`).
pub fn leds(fields: &[Field]) -> Vec<u8> {
    let mut command = vec![0x0A, 0x08, 0, 0, 0, 0, 0, 0, 0, 0];
    for field in fields {
        command[2 + field.index() / 8] |= 0x80 >> (field.index() % 8);
    }
    command
}

/// The Move's lights: `43 20`, then a colour in each half byte, the eighth rank first from h,
/// blue (3) for a field lit (`set_led_chessnut_move`).
pub fn leds_move(fields: &[Field]) -> Vec<u8> {
    const BLUE: u8 = 3;
    let mut command = vec![0u8; 34];
    command[..2].copy_from_slice(&[0x43, 0x20]);
    for field in fields {
        let index = field.index() / 8 * 8 + 7 - field.index() % 8;
        let byte = &mut command[2 + index / 2];
        *byte |= if index % 2 == 0 { BLUE } else { BLUE << 4 };
    }
    command
}

/// The battery's charge and whether it charges (`to_battery`): status 1 is charging.
fn battery(percent: u8, status: u8) -> (u8, bool) {
    (percent.min(100), status == 1)
}

/// A message from the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    Position([PieceCode; Field::COUNT]),
    Battery { percent: u8, charging: bool },
    Model(Model),
}

/// Finds the messages in the board's bytes (`Parser.parse`), keeping a message cut short for the
/// next bytes (each HID report holds whole messages; a Bluetooth notification may not). A
/// position with a code that is no piece is dropped, and so is a battery at 0 %, which a Move
/// sends to the other models' request.
#[derive(Clone, Debug, Default)]
pub struct Parser {
    buffer: Vec<u8>,
}

impl Parser {
    pub fn new() -> Parser {
        Parser::default()
    }

    /// The messages these bytes complete.
    pub fn parse(&mut self, bytes: &[u8]) -> Vec<Report> {
        let mut data = std::mem::take(&mut self.buffer);
        data.extend_from_slice(bytes);
        let mut reports = Vec::new();
        let mut i = 0;
        while i < data.len() {
            match message(&data[i..]) {
                Found::Whole(len, report) => {
                    reports.extend(report);
                    i += len;
                }
                Found::Short => {
                    let rest = &data[i..];
                    self.buffer = rest[rest.len().saturating_sub(MAX_BUFFER)..].to_vec();
                    break;
                }
                Found::Nothing => i += 1,
            }
        }
        reports
    }
}

/// What starts at a place in the bytes.
enum Found {
    /// A message of this length, and what it says if it counts.
    Whole(usize, Option<Report>),
    /// A message's beginning, cut short.
    Short,
    Nothing,
}

/// The message at the start of `rest`, PicoChess's order of checks.
fn message(rest: &[u8]) -> Found {
    let known: [&[u8]; 6] = [
        // The Air's longer USB report has the same 32 piece bytes.
        &[0x01, 0x24],
        &[0x01, 0x3D],
        // The battery of the others: percent, status.
        &[0x2A, 0x02],
        // The Move's battery: status, percent.
        &[0x41, 0x03, 0x0C],
        // The number of files, from the others.
        &[0x32, 0x01],
        // The Move's answer to its own request for the files.
        &[0x41, 0x05, 0x15],
    ];
    for header in known {
        let n = header.len().min(rest.len());
        if rest[..n] != header[..n] {
            continue;
        }
        // The length byte counts everything after the report ID and length.
        let len = 2 + usize::from(header[1]);
        let Some(m) = rest.get(..len) else {
            return Found::Short;
        };
        let report = match m[0] {
            0x01 => decode_position(&m[2..]).map(Report::Position),
            0x2A => (m[2] != 0).then(|| {
                let (percent, charging) = battery(m[2], m[3]);
                Report::Battery { percent, charging }
            }),
            0x32 => Some(Report::Model(Model::Regular)),
            _ if m[1] == 0x03 => (m[4] != 0).then(|| {
                let (percent, charging) = battery(m[4], m[3]);
                Report::Battery { percent, charging }
            }),
            _ => Some(Report::Model(Model::Move)),
        };
        return Found::Whole(len, report);
    }
    Found::Nothing
}

/// A message waiting for its turn to be written.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Out {
    Lights(Vec<u8>),
    Other(Vec<u8>),
}

/// A Chessnut board, host side.
#[derive(Clone, Debug, Default)]
pub struct Chessnut {
    parser: Parser,
    model: Option<Model>,
    /// None on Bluetooth. A HID board declares the commands it can receive.
    hid_outputs: Option<Vec<u8>>,
    queue: VecDeque<Out>,
    last_write: Option<Duration>,
    next_poll: Duration,
    /// The fields to light, kept until the model is known.
    lights: Vec<Field>,
    last: Option<[PieceCode; Field::COUNT]>,
    battery: Option<(u8, bool)>,
    recognised: bool,
    identified: bool,
}

impl Chessnut {
    /// Bluetooth LE, where PicoChess identifies the model through its replies.
    pub fn new() -> Chessnut {
        Chessnut::default()
    }

    /// USB HID. The Move uses report 0x43 for lights. Never send the Bluetooth
    /// model check here: Windows rejects report 0x41 on a Chessnut Air (error 87).
    /// Without a descriptor, use EasyLinkSDK's regular board commands.
    pub fn usb(outputs: &[u8]) -> Chessnut {
        let model = if outputs.contains(&0x43) {
            Model::Move
        } else {
            Model::Regular
        };
        Chessnut {
            model: Some(model),
            hid_outputs: Some(outputs.to_vec()),
            ..Self::default()
        }
    }

    /// Which Chessnut it is, once known.
    pub fn model(&self) -> Option<Model> {
        self.model
    }

    /// Queues the lights for the model; an older lights' message not written yet goes.
    fn queue_lights(&mut self) {
        let command = match self.model {
            Some(Model::Regular) => leds(&self.lights),
            Some(Model::Move) => leds_move(&self.lights),
            None => return,
        };
        self.queue.retain(|out| !matches!(out, Out::Lights(_)));
        self.queue.push_back(Out::Lights(command));
    }
}

impl Protocol for Chessnut {
    fn name(&self) -> &str {
        NAME
    }

    /// Start reporting positions immediately. On Bluetooth the first battery
    /// poll asks for the model, as in PicoChess.
    fn start(&mut self, now: Duration) {
        self.parser = Parser::new();
        self.last = None;
        self.queue.clear();
        self.last_write = None;
        self.queue.push_back(Out::Other(REALTIME.to_vec()));
        if self.model.is_some() {
            self.queue_lights();
        }
        self.next_poll = now + POLL;
    }

    fn recognised(&self) -> bool {
        self.recognised
    }

    fn receive(&mut self, data: &[u8], _now: Duration) -> Vec<Reading> {
        let mut readings = Vec::new();
        let reports = if self.hid_outputs.is_some() {
            // Each HID read is one report. The Air's battery padding can
            // contain bytes from the last position, including valid headers.
            match message(data) {
                Found::Whole(_, Some(report)) => vec![report],
                _ => return readings,
            }
        } else {
            self.parser.parse(data)
        };
        for report in reports {
            self.recognised = true;
            match report {
                Report::Position(fields) => {
                    if !self.identified {
                        self.identified = true;
                        readings.push(Reading::Identified(NAME.to_string()));
                    }
                    if self.last != Some(fields) {
                        self.last = Some(fields);
                        readings.push(Reading::Pieces(fields));
                    }
                }
                Report::Battery { percent, charging } => {
                    if self.battery != Some((percent, charging)) {
                        self.battery = Some((percent, charging));
                        readings.push(Reading::Battery { percent, charging });
                    }
                }
                // A Move answers both requests: it stays a Move (`board_type`).
                Report::Model(model) => {
                    if self.hid_outputs.is_none()
                        && (self.model.is_none()
                            || (self.model == Some(Model::Regular) && model == Model::Move))
                    {
                        self.model = Some(model);
                        readings.push(Reading::Note(format!(
                            "{NAME}: {}",
                            match model {
                                Model::Move => "a Chessnut Move",
                                Model::Regular => "not a Move (one light per field)",
                            }
                        )));
                        if !self.lights.is_empty() {
                            self.queue_lights();
                        }
                    }
                }
            }
        }
        readings
    }

    /// Lights the fields (`set_led`, `set_led_off`), once the model is known.
    fn lights(&mut self, fields: &[Field], _now: Duration) {
        self.lights = fields.to_vec();
        self.queue_lights();
    }

    /// One message every [`WRITE_INTERVAL`] at most; every [`POLL`], the battery, or the model
    /// while it is not known (`request_battery_status`).
    fn outgoing(&mut self, now: Duration) -> Vec<Vec<u8>> {
        if now >= self.next_poll {
            self.next_poll = now + POLL;
            match self.model {
                None => self
                    .queue
                    .push_back(Out::Other([FILES_MOVE, FILES].concat())),
                Some(Model::Regular) => self.queue.push_back(Out::Other(BATTERY.to_vec())),
                Some(Model::Move) => self.queue.push_back(Out::Other(BATTERY_MOVE.to_vec())),
            }
        }
        if self.last_write.is_some_and(|at| now < at + WRITE_INTERVAL) {
            return Vec::new();
        }
        match self.queue.pop_front() {
            Some(Out::Lights(m) | Out::Other(m)) => {
                // Optional lights and battery reports vary by firmware.
                if m != REALTIME
                    && let Some(ids) = &self.hid_outputs
                    && !ids.is_empty()
                    && !ids.contains(&m[0])
                {
                    return Vec::new();
                }
                self.last_write = Some(now);
                vec![m]
            }
            None => Vec::new(),
        }
    }

    fn debounce(&self) -> Debounce {
        Debounce::Moves(DEBOUNCE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{field, placement};

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
            .collect()
    }

    fn positions(reports: &[Report]) -> Vec<String> {
        reports
            .iter()
            .filter_map(|r| match r {
                Report::Position(f) => Some(placement(f)),
                _ => None,
            })
            .collect()
    }

    // PicoChess's `tests/test_chessnut_parser.py`, its recordings.
    const START: &str =
        "012458233185444444440000000000000000000000000000000077777777A6C99B6AFFFFFFFF";
    const START_REVERSED: &str =
        "0124A6B99C6A77777777000000000000000000000000000000004444444458133285FFFFFFFF";
    const STARTING: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR";

    /// The three characteristics share Chessnut's base UUID.
    #[test]
    fn bluetooth_uuids() {
        for uuid in [BLE_POSITION_UUID, BLE_WRITE_UUID, BLE_REPLIES_UUID] {
            assert_eq!(uuid.len(), 36);
            assert!(uuid.starts_with("1b7e82"));
            assert!(uuid.ends_with("-2877-41c3-b46e-cf057c562023"));
            assert!(uuid.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
        }
    }

    #[test]
    fn initial_position() {
        assert_eq!(positions(&Parser::new().parse(&hex(START))), [STARTING]);
    }

    /// Positions from a Chessnut Air 2d80:8003 on Windows. The trailer
    /// changes even when no piece moves.
    #[test]
    fn usb_air_reports_e4_and_e5_once_each() {
        let mut board = Chessnut::usb(&[0x21, 0x0a, 0x29]);
        board.start(Duration::ZERO);
        let mut identified = 0;
        let mut seen = Vec::new();
        for (ms, data) in [
            (
                10_390,
                "013d58233185444444440000000000000000000000000000000077777777a6c99b6a8e0f",
            ),
            (
                24_904,
                "013d58233185444444440000000000000000007000000000000077077777a6c99b6a9d0f",
            ),
            (
                30_404,
                "013d58233185440444440000000000400000007000000000000077077777a6c99b6aa30f",
            ),
            (
                78_408,
                "013d58233185440444440000000000400000007000000000000077077777a6c99b6ad40f",
            ),
        ] {
            let mut report = hex(data);
            report.resize(65, 0);
            for reading in board.receive(&report, Duration::from_millis(ms)) {
                match reading {
                    Reading::Identified(_) => identified += 1,
                    Reading::Pieces(fields) => seen.push(placement(&fields)),
                    other => panic!("unexpected reading {other:?}"),
                }
            }
        }
        assert_eq!(identified, 1);
        assert_eq!(
            seen,
            [
                STARTING,
                "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR",
                "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR",
            ]
        );
    }

    #[test]
    fn usb_padding_and_short_reports_do_not_spill_into_the_next_position() {
        let mut board = Chessnut::usb(&[]);
        let mut battery = hex("2a026401");
        battery.extend(hex(START));
        battery.resize(65, 0);
        assert_eq!(
            board.receive(&battery, Duration::ZERO),
            [Reading::Battery {
                percent: 100,
                charging: true
            }]
        );
        let start = hex(START);
        assert!(board.receive(&start[..30], Duration::ZERO).is_empty());
        assert!(matches!(
            board.receive(&start, Duration::ZERO).as_slice(),
            [Reading::Identified(_), Reading::Pieces(fields)] if placement(fields) == STARTING
        ));
    }

    /// The parser reports every position; the protocol, changes only.
    #[test]
    fn initial_position_twice_is_reported_once() {
        let mut board = Chessnut::new();
        let readings = board.receive(&hex(&format!("{START}{START}")), Duration::ZERO);
        let pieces = readings
            .iter()
            .filter(|r| matches!(r, Reading::Pieces(_)))
            .count();
        assert_eq!(pieces, 1);
        assert_eq!(readings[0], Reading::Identified(NAME.to_string()));
    }

    #[test]
    fn two_different_positions() {
        let second = "012458233185444400440000000000000000000000000000000077700777A6C99B6AFFFFFFFF";
        assert_eq!(
            positions(&Parser::new().parse(&hex(&format!("{START}{second}")))),
            [STARTING, "rnbqkbnr/pp2pppp/8/8/8/8/PP1PP1PP/RNBQKBNR"]
        );
    }

    #[test]
    fn invalid_data() {
        let bad = "012458233185444444440000000000000FFFF00000000000000077777777A6C99B6AFFFFFFFF";
        assert!(positions(&Parser::new().parse(&hex(bad))).is_empty());
    }

    /// PicoChess turns a board set up the other way round; here the board's own numbering is
    /// kept (the host turns it, as for every board): the starting position turned.
    #[test]
    fn initial_position_black_and_white_reversed() {
        let found = positions(&Parser::new().parse(&hex(START_REVERSED)));
        assert_eq!(found, ["RNBKQBNR/PPPPPPPP/8/8/8/8/pppppppp/rnbkqbnr"]);
    }

    #[test]
    fn junk_before_a_position_and_a_position_split() {
        assert_eq!(
            positions(&Parser::new().parse(&hex(&format!("9876543210{START}")))),
            [STARTING]
        );
        let mut parser = Parser::new();
        assert!(
            parser
                .parse(&hex(&format!("9871233210{}", &START[..60])))
                .is_empty()
        );
        assert_eq!(positions(&parser.parse(&hex(&START[60..]))), [STARTING]);
    }

    #[test]
    fn battery_reports() {
        let cases = [
            ("2a026401", 100, true),
            ("2a025800", 88, false),
            ("2a020900", 9, false),
            ("2a020400", 4, false),
            ("41030c0164", 100, true),
            ("41030c0058", 88, false),
            ("41030c0009", 9, false),
            ("41030c0004", 4, false),
        ];
        for (bytes, percent, charging) in cases {
            assert_eq!(
                Parser::new().parse(&hex(bytes)),
                vec![Report::Battery { percent, charging }],
                "{bytes}"
            );
        }
        // 0 %: a Move's answer to the others' request, ignored.
        assert!(Parser::new().parse(&hex("2a020000")).is_empty());
    }

    #[test]
    fn junk_position_junk_battery() {
        let mut parser = Parser::new();
        let mut reports = Vec::new();
        for chunk in [
            "9871233210",
            &START[..60],
            &START[60..68],
            &START[68..],
            "9871233210",
            "2a02",
            "0400",
        ] {
            reports.extend(parser.parse(&hex(chunk)));
        }
        assert_eq!(positions(&reports), [STARTING]);
        assert_eq!(
            reports.last(),
            Some(&Report::Battery {
                percent: 4,
                charging: false
            })
        );
    }

    // PicoChess's `tests/test_chessnut_command.py`.
    #[test]
    fn lights_of_the_regular_boards() {
        assert_eq!(leds(&[]), hex("0a080000000000000000"));
        assert_eq!(leds(&[field("c3")]), hex("0a080000000000200000"));
        assert_eq!(
            leds(&[field("e2"), field("e4")]),
            hex("0a080000000008000800")
        );
        // c3 on a board turned round is the board's f6.
        assert_eq!(leds(&[field("f6")]), hex("0a080000040000000000"));
    }

    #[test]
    fn lights_of_the_move() {
        assert_eq!(
            leds_move(&[]),
            hex("43200000000000000000000000000000000000000000000000000000000000000000")
        );
        assert_eq!(
            leds_move(&[field("c3")]),
            hex("43200000000000000000000000000000000000000000000030000000000000000000")
        );
        assert_eq!(
            leds_move(&[field("e2"), field("e4")]),
            hex("43200000000000000000000000000000000000300000000000000030000000000000")
        );
        assert_eq!(
            leds_move(&[field("f6")]),
            hex("43200000000000000000000300000000000000000000000000000000000000000000")
        );
    }

    #[test]
    fn usb_air_never_sends_a_move_probe_even_after_reconnect() {
        for outputs in [&[0x21, 0x0a, 0x29, 0x31][..], &[]] {
            let mut board = Chessnut::usb(outputs);
            let lights = [field("e2"), field("e4")];
            for t in [Duration::ZERO, POLL * 3] {
                board.start(t);
                board.lights(&lights, t);
                assert_eq!(board.outgoing(t), [REALTIME]);
                assert_eq!(board.outgoing(t + WRITE_INTERVAL), [leds(&lights)]);
                assert!(board.outgoing(t + WRITE_INTERVAL * 2).is_empty());
                assert_eq!(board.outgoing(t + POLL), [BATTERY]);
                assert_eq!(board.outgoing(t + POLL * 2), [BATTERY]);
            }
        }
    }

    #[test]
    fn usb_move_uses_its_own_lights_and_battery() {
        let mut board = Chessnut::usb(&[0x21, 0x41, 0x43]);
        board.start(Duration::ZERO);
        board.lights(&[field("e4")], Duration::ZERO);
        assert_eq!(board.outgoing(Duration::ZERO), [REALTIME]);
        assert_eq!(board.outgoing(WRITE_INTERVAL), [leds_move(&[field("e4")])]);
        assert_eq!(board.outgoing(POLL), [BATTERY_MOVE]);
    }

    #[test]
    fn usb_omits_unsupported_optional_reports() {
        let mut board = Chessnut::usb(&[0x21]);
        board.start(Duration::ZERO);
        assert_eq!(board.outgoing(Duration::ZERO), [REALTIME]);
        assert!(board.outgoing(WRITE_INTERVAL).is_empty());
        assert!(board.outgoing(POLL).is_empty());
    }

    #[test]
    fn bluetooth_lights_wait_for_the_combined_model_query() {
        let mut board = Chessnut::new();
        let ms = Duration::from_millis;
        board.start(ms(0));
        board.lights(&[field("e2"), field("e4")], ms(0));
        assert_eq!(board.outgoing(ms(0)), [REALTIME]);
        assert!(board.outgoing(ms(2999)).is_empty());
        assert_eq!(board.outgoing(ms(3000)), [hex("410115310100")]);
        assert_eq!(board.outgoing(ms(6000)), [hex("410115310100")]);
        let readings = board.receive(&hex("320100"), ms(6100));
        assert!(matches!(readings[..], [Reading::Note(_)]));
        assert_eq!(
            board.outgoing(ms(6200)),
            vec![leds(&[field("e2"), field("e4")])]
        );
        board.receive(&hex("41051500000000"), ms(6300));
        assert_eq!(board.model(), Some(Model::Move));
        board.receive(&hex("320100"), ms(6300));
        assert_eq!(board.model(), Some(Model::Move));
        assert!(board.outgoing(ms(6300)).is_empty());
        assert_eq!(
            board.outgoing(ms(6400)),
            vec![leds_move(&[field("e2"), field("e4")])]
        );
        assert_eq!(board.outgoing(ms(9000)), [BATTERY_MOVE]);
    }

    /// Every 3 s: the battery of the model.
    #[test]
    fn the_battery_is_asked_for_every_three_seconds() {
        let mut board = Chessnut::new();
        let s = Duration::from_secs;
        board.start(s(0));
        board.receive(&hex("320100"), s(0));
        let mut sent = Vec::new();
        for t in 0..70 {
            sent.extend(board.outgoing(Duration::from_millis(t * 100)));
        }
        let batteries = sent.iter().filter(|m| m[..] == BATTERY).count();
        assert_eq!(batteries, 2);
    }
}
