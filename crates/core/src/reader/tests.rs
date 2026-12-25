//! The reader on emulated boards: the e-board's emulator, and scripted boards of the other
//! makers answering as their protocols say.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use femtochess_eboard_proto::BoardEmulator;
use femtochess_eboard_proto::certabo;
use femtochess_eboard_proto::chesslink;
use femtochess_eboard_proto::chessnut;
use shakmaty::{Board, Square};

use super::*;
use crate::board::{Orientation, codes_from_board};

const WAIT: Duration = Duration::from_secs(10);

/// The events until one matches, or `WAIT` passes.
fn until(
    rx: &mpsc::Receiver<BoardEvent>,
    mut wanted: impl FnMut(&BoardEvent) -> bool,
) -> Vec<BoardEvent> {
    let mut seen = Vec::new();
    while let Ok(event) = rx.recv_timeout(WAIT) {
        let done = wanted(&event);
        seen.push(event);
        if done {
            return seen;
        }
    }
    panic!("not seen; seen instead: {seen:?}");
}

fn codes(placement: &str) -> [PieceCode; Field::COUNT] {
    let board: Board = placement.parse().expect("a placement");
    codes_from_board(&board, Orientation::WhiteBottom)
}

fn field(square: Square) -> Field {
    Orientation::WhiteBottom.field(square)
}

const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR";
const E4: &str = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR";

/// A link to an emulated board, or one already unplugged.
struct TestLink {
    board: Option<BoardEmulator>,
}

impl BoardLink for TestLink {
    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        let board = self.board.as_mut().ok_or(LinkError::Disconnected)?;
        board.receive(bytes);
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        let board = self.board.as_mut().ok_or(LinkError::Disconnected)?;
        let out = board.take_output();
        if out.is_empty() {
            thread::sleep(timeout);
            return Ok(0);
        }
        buf[..out.len()].copy_from_slice(&out);
        Ok(out.len())
    }
}

/// The link fails: it is said once, the link is opened again, and the board's pieces come
/// in full.
#[test]
fn a_lost_link_is_opened_again() {
    let (tx, rx) = mpsc::channel();
    let (_requests, requests_rx) = mpsc::channel();
    let mut tries = 0;
    spawn_reconnecting(
        Box::new(TestLink { board: None }),
        move || {
            tries += 1;
            if tries < 2 {
                return Err(LinkError::Disconnected);
            }
            let mut board = BoardEmulator::new();
            let e2 = Field::from_file_rank(4, 1).expect("e2");
            board.set(e2, PieceCode::WhitePawn);
            Ok(Box::new(TestLink { board: Some(board) }))
        },
        tx,
        requests_rx,
    )
    .expect("thread");
    assert!(matches!(
        rx.recv_timeout(WAIT),
        Ok(BoardEvent::Disconnected(_))
    ));
    assert!(matches!(
        rx.recv_timeout(WAIT),
        Ok(BoardEvent::Connected { .. })
    ));
    match rx.recv_timeout(WAIT) {
        Ok(BoardEvent::Pieces(squares)) => {
            assert_eq!(
                squares.iter().filter(|&&p| p != PieceCode::Empty).count(),
                1
            );
        }
        other => panic!("expected the pieces, got {other:?}"),
    }
}

/// A board FemtoChess has no protocol for, its link open until it is unplugged.
struct OtherBoard {
    reads: Arc<AtomicUsize>,
    written: Arc<AtomicUsize>,
}

impl BoardLink for OtherBoard {
    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        self.written.fetch_add(bytes.len(), Ordering::SeqCst);
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8], _timeout: Duration) -> Result<usize, LinkError> {
        // A few reads of what it sends on its own, then unplugged.
        if self.reads.fetch_add(1, Ordering::SeqCst) >= 3 {
            return Err(LinkError::Disconnected);
        }
        buf[..3].copy_from_slice(b"L:0");
        Ok(3)
    }

    fn kind(&self) -> BoardKind {
        BoardKind::Unidentified
    }
}

/// A board whose protocol is not spoken is said to be lost, once, with its name; nothing is
/// sent to it, and its link is held until it fails, then opened again as any other.
#[test]
fn a_board_without_protocol_is_held() {
    let (tx, rx) = mpsc::channel();
    let (_requests, requests_rx) = mpsc::channel();
    let reads = Arc::new(AtomicUsize::new(0));
    let written = Arc::new(AtomicUsize::new(0));
    let link = OtherBoard {
        reads: reads.clone(),
        written: written.clone(),
    };
    spawn_reconnecting(
        Box::new(link),
        || {
            Ok(Box::new(TestLink {
                board: Some(BoardEmulator::new()),
            }))
        },
        tx,
        requests_rx,
    )
    .expect("thread");
    match rx.recv_timeout(WAIT) {
        Ok(BoardEvent::Disconnected(why)) => {
            assert_eq!(why, Lost::NotSupported(BoardKind::Unidentified));
            assert_eq!(why.to_string(), "unidentified board: not supported yet");
        }
        other => panic!("expected it not supported, got {other:?}"),
    }
    // Unplugged: lost again, then the e-board plugged in its place answers.
    assert!(matches!(
        rx.recv_timeout(WAIT),
        Ok(BoardEvent::Disconnected(_))
    ));
    assert!(matches!(
        rx.recv_timeout(WAIT),
        Ok(BoardEvent::Connected { .. })
    ));
    assert_eq!(reads.load(Ordering::SeqCst), 4);
    assert_eq!(written.load(Ordering::SeqCst), 0);
}

/// Both directions of a scripted board's wire.
#[derive(Clone, Default)]
struct Wire {
    lines: Arc<Mutex<Vec<(u32, bool)>>>,
    /// What the host wrote, each write.
    sent: Arc<Mutex<Vec<Vec<u8>>>>,
    /// What the board sends, a chunk per read.
    to_host: Arc<Mutex<VecDeque<Vec<u8>>>>,
}

impl Wire {
    fn push(&self, chunk: Vec<u8>) {
        self.to_host.lock().expect("lock").push_back(chunk);
    }

    fn sent(&self) -> Vec<Vec<u8>> {
        self.sent.lock().expect("lock").clone()
    }
}

/// What a scripted board answers to what it is sent: the chunks it sends back.
type Answer = Box<dyn FnMut(&[u8]) -> Vec<Vec<u8>> + Send>;

/// A board answering what it is sent as `answer` says.
struct Scripted {
    kind: BoardKind,
    probe: &'static [BoardKind],
    wire: Wire,
    answer: Answer,
}

impl BoardLink for Scripted {
    fn set_serial(&mut self, baud: u32, dtr: bool) -> Result<(), LinkError> {
        self.wire
            .lines
            .lock()
            .expect("line history")
            .push((baud, dtr));
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        self.wire.sent.lock().expect("lock").push(bytes.to_vec());
        for chunk in (self.answer)(bytes) {
            self.wire.push(chunk);
        }
        Ok(())
    }

    /// A chunk longer than the buffer is read in parts.
    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        let chunk = self.wire.to_host.lock().expect("lock").pop_front();
        match chunk {
            Some(mut chunk) => {
                let n = chunk.len().min(buf.len());
                buf[..n].copy_from_slice(&chunk[..n]);
                if n < chunk.len() {
                    chunk.drain(..n);
                    self.wire.to_host.lock().expect("lock").push_front(chunk);
                }
                Ok(n)
            }
            None => {
                thread::sleep(timeout);
                Ok(0)
            }
        }
    }

    fn kind(&self) -> BoardKind {
        self.kind
    }

    fn probe(&self) -> &'static [BoardKind] {
        self.probe
    }
}

/// Starts a reader on a scripted board; its events, and the sender of the requests.
fn start(link: Scripted) -> (mpsc::Receiver<BoardEvent>, mpsc::Sender<BoardRequest>) {
    let (tx, rx) = mpsc::channel();
    let (requests, requests_rx) = mpsc::channel();
    spawn(Box::new(link), tx, requests_rx).expect("thread");
    (rx, requests)
}

/// A ChessLink message as the board sends it: parity on each character.
fn chesslink_says(text: &str) -> Vec<u8> {
    chesslink::encode(text)
}

/// A ChessLink status: the fields' letters, a8 first.
fn chesslink_status(placement: &str) -> Vec<u8> {
    let codes = codes(placement);
    let letters: String = codes.iter().map(|c| c.fen_char().unwrap_or('.')).collect();
    chesslink_says(&format!("s{letters}"))
}

#[test]
fn an_ft232_dgt_answers_with_a_split_dump_and_reports_moves() {
    use femtochess_eboard_proto::{Command, Message};
    let board = femtochess_platform::usb::known(0x0403, 0x6001).expect("FT232");
    let line = board.transport.serial().expect("serial");
    assert_eq!((line.baud, line.dtr, line.rts), (9600, true, true));
    let wire = Wire::default();
    let link = Scripted {
        kind: board.kind,
        probe: board.probe,
        wire: wire.clone(),
        answer: Box::new(|bytes| {
            if bytes == [Command::SendBoard.byte()] {
                return Message::BoardDump(codes(START))
                    .encode()
                    .chunks(16)
                    .map(Vec::from)
                    .collect();
            }
            vec![
                Message::Trademark("DGT".into()).encode(),
                Message::BoardDump(codes(START)).encode(),
            ]
        }),
    };
    let (rx, _requests) = start(link);
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert_eq!(
        seen[0],
        BoardEvent::Note("probe: e-board answers at 9600 baud".into())
    );
    assert!(seen.contains(&BoardEvent::Connected {
        trademark: "DGT".into()
    }));
    assert_eq!(seen.last(), Some(&BoardEvent::Pieces(codes(START))));
    assert_eq!(wire.sent(), [vec![0x42], vec![0x47, 0x40, 0x42, 0x44]]);
    assert!(wire.lines.lock().expect("line history").is_empty());
    for (square, piece) in [
        (Square::E2, PieceCode::Empty),
        (Square::E4, PieceCode::WhitePawn),
    ] {
        wire.push(
            Message::FieldUpdate {
                field: field(square),
                piece,
            }
            .encode(),
        );
    }
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert_eq!(seen.last(), Some(&BoardEvent::Pieces(codes(E4))));
}

/// A Millennium ChessLink behind an FTDI converter's IDs (which may be a Certabo's too): the
/// reader listens, asks for the version, and reads it as a ChessLink: its version, its position,
/// the lights asked for in its way.
#[test]
fn a_chesslink_is_probed_then_read() {
    let wire = Wire::default();
    let link = Scripted {
        kind: BoardKind::ChessLink,
        probe: femtochess_platform::usb::known(0x0403, 0x6001)
            .expect("FT232R entry")
            .probe,
        wire: wire.clone(),
        answer: Box::new(|bytes| {
            let text: String = bytes.iter().map(|&b| char::from(b & 0x7F)).collect();
            match text.chars().next() {
                Some('B') => vec![vec![0x86, 0, 4, 0]], // Short dump is not a DGT.
                Some('V') => vec![chesslink_says("v0110")],
                Some('S') => vec![chesslink_status(START)],
                Some('W') => vec![chesslink_says(&format!("w{}", &text[1..5]))],
                Some('R') => vec![chesslink_says(&format!("r{}30", &text[1..3]))],
                _ => vec![chesslink_says(&text[..1].to_lowercase())],
            }
        }),
    };
    let (rx, requests) = start(link);
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert!(seen.contains(&BoardEvent::Note(
        "probe: Millennium ChessLink answers".into()
    )));
    assert!(seen.contains(&BoardEvent::Connected {
        trademark: "Millennium ChessLink 01.10".into()
    }));
    assert_eq!(seen.last(), Some(&BoardEvent::Pieces(codes(START))));
    // Listening first: the version asked for once the 2 s are over, then the start-up.
    let sent = wire.sent();
    assert_eq!(sent[0], [0x42]);
    assert_eq!(*wire.lines.lock().expect("line history"), [(38400, false)]);
    assert_eq!(sent[1], chesslink::encode("V"));
    assert_eq!(&sent[2..8], &chesslink::ChessLink::start_commands()[..]);
    // The board moves; the lights asked for.
    wire.push(chesslink_status(E4));
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert_eq!(seen.last(), Some(&BoardEvent::Pieces(codes(E4))));
    let lights = vec![field(Square::E7), field(Square::E5)];
    requests
        .send(BoardRequest::Lights(lights.clone()))
        .expect("the reader");
    let leds = chesslink::leds(&lights);
    let deadline = Instant::now() + WAIT;
    while !wire.sent().contains(&leds) {
        assert!(Instant::now() < deadline, "the lights not sent");
        thread::sleep(POLL);
    }
}

/// A Certabo report of the starting position after these moves: each piece's identity is that
/// of its field in the starting position.
fn certabo_report(moves: &[(Square, Square)]) -> Vec<u8> {
    let start = codes(START);
    let mut ids = [certabo::NO_PIECE; Field::COUNT];
    for (i, code) in start.iter().enumerate() {
        if !code.is_empty() {
            ids[i] = [1, 0, 0, 0, i as u8 + 1];
        }
    }
    for &(a, b) in moves {
        ids[field(b).index()] = ids[field(a).index()];
        ids[field(a).index()] = certabo::NO_PIECE;
    }
    let numbers: Vec<String> = ids.iter().flatten().map(u8::to_string).collect();
    format!(":{}\r\n", numbers.join(" ")).into_bytes()
}

/// A Certabo behind a CP210x's IDs: heard while listening, calibrated on the starting
/// position, then its positions, debounced as PicoChess does.
#[test]
fn a_certabo_is_heard_calibrated_then_read() {
    let wire = Wire::default();
    let starting = certabo_report(&[]);
    let e4 = certabo_report(&[(Square::E2, Square::E4)]);
    // One report heard by the probe, seven for the calibration, then the starting position
    // twice and 1. e4 twice (low-gain chips: the majority of three reports).
    for _ in 0..10 {
        wire.push(starting.clone());
    }
    wire.push(e4.clone());
    wire.push(e4);
    let link = Scripted {
        kind: BoardKind::Certabo,
        probe: &[BoardKind::Certabo, BoardKind::ChessLink],
        wire: wire.clone(),
        answer: Box::new(|_| Vec::new()),
    };
    let (rx, _requests) = start(link);
    let seen = until(&rx, |e| *e == BoardEvent::Pieces(codes(E4)));
    let pieces: Vec<&BoardEvent> = seen
        .iter()
        .filter(|e| matches!(e, BoardEvent::Pieces(_)))
        .collect();
    assert_eq!(
        pieces,
        [
            &BoardEvent::Pieces(codes(START)),
            &BoardEvent::Pieces(codes(E4))
        ]
    );
    assert!(seen.contains(&BoardEvent::Note("probe: Certabo board answers".into())));
    assert!(seen.contains(&BoardEvent::Connected {
        trademark: certabo::NAME.into()
    }));
    // Nothing was sent while probing: the calibration's lights came first, 0.6 s on.
    let deadline = Instant::now() + WAIT;
    while wire.sent().is_empty() {
        assert!(
            Instant::now() < deadline,
            "the calibration's lights not sent"
        );
        thread::sleep(POLL);
    }
    assert_eq!(wire.sent()[0], certabo::CALIBRATE);
}

/// The Windows Bauerino traces split the colon from the eight rank masks.
#[test]
fn bauerino_follows_e2_e4_after_passive_discovery() {
    let wire = Wire::default();
    let (rx, requests) = start(Scripted {
        kind: BoardKind::Bauerino,
        probe: &[BoardKind::Bauerino],
        wire: wire.clone(),
        answer: Box::new(|_| Vec::new()),
    });
    // Simulate silence at the manual's 38400 baud, then the captured line.
    let deadline = Instant::now() + WAIT;
    while wire.lines.lock().expect("line history").is_empty() {
        assert!(Instant::now() < deadline);
        thread::sleep(POLL);
    }
    assert_eq!(*wire.lines.lock().expect("line history"), [(9600, true)]);
    assert!(wire.sent().is_empty());
    for masks in [
        "255 255 0 0 0 0 255 255",
        "255 255 0 0 0 0 255 255",
        "255 255 0 0 0 0 247 255",
        "255 255 0 0 8 0 247 255",
    ] {
        wire.push(vec![b':']);
        wire.push(format!("{masks} \r\n").into_bytes());
    }
    let events = until(&rx, |e| *e == BoardEvent::Pieces(codes(E4)));
    assert!(events.contains(&BoardEvent::Connected {
        trademark: "Tabutronic Bauerino".into(),
    }));
    assert!(events.contains(&BoardEvent::Pieces(codes(START))));

    // The engine's reply must light e7 and e6 alone, with no trace of e2 and e4.
    let reply = vec![field(Square::E7), field(Square::E6)];
    let leds = certabo::command(&reply).to_vec();
    requests.send(BoardRequest::Lights(reply)).expect("reader");
    let deadline = Instant::now() + WAIT;
    while !wire.sent().contains(&leds) {
        assert!(Instant::now() < deadline, "sent {:?}", wire.sent());
        thread::sleep(POLL);
    }
}

/// The occupancy of a placement, as a Sentio reports it: a byte per rank, a8 in the high bit.
fn sentio_report(placement: &str) -> Vec<u8> {
    let codes = codes(placement);
    let bytes: Vec<String> = codes
        .chunks(8)
        .map(|rank| {
            let byte = rank
                .iter()
                .enumerate()
                .filter(|(_, c)| !c.is_empty())
                .fold(0u8, |b, (i, _)| b | 0x80 >> i);
            byte.to_string()
        })
        .collect();
    format!(":{}\r\n", bytes.join(" ")).into_bytes()
}

/// A board sensing occupancy only: its game followed from the starting position; the lifted
/// pawn lit with the lights asked for.
#[test]
fn an_occupancy_only_board_is_followed() {
    let wire = Wire::default();
    wire.push(sentio_report(START));
    wire.push(sentio_report(START));
    let link = Scripted {
        kind: BoardKind::Certabo,
        probe: &[],
        wire: wire.clone(),
        answer: Box::new(|_| Vec::new()),
    };
    let (rx, requests) = start(link);
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert_eq!(seen.last(), Some(&BoardEvent::Pieces(codes(START))));
    requests
        .send(BoardRequest::Lights(vec![
            field(Square::E2),
            field(Square::E4),
        ]))
        .expect("the reader");
    wire.push(sentio_report("rnbqkbnr/pppppppp/8/8/8/8/PPPP1PPP/RNBQKBNR"));
    wire.push(sentio_report(E4));
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert_eq!(seen.last(), Some(&BoardEvent::Pieces(codes(E4))));
}

#[test]
fn occupancy_follows_a_confirmed_diagram_then_legal_moves() {
    const DIAGRAM: &str = "4k3/8/8/8/8/8/4P3/4K3";
    const AFTER: &str = "4k3/8/8/8/4P3/8/8/4K3";
    let wire = Wire::default();
    let (rx, requests) = start(Scripted {
        kind: BoardKind::Certabo,
        probe: &[],
        wire: wire.clone(),
        answer: Box::new(|_| Vec::new()),
    });
    wire.push(sentio_report(START));
    wire.push(sentio_report(START));
    until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    let position = |placement: &str| {
        format!("{placement} w - - 0 1")
            .parse::<shakmaty::fen::Fen>()
            .expect("FEN")
            .into_position::<shakmaty::Chess>(CastlingMode::Standard)
            .expect("legal diagram")
    };
    requests
        .send(BoardRequest::Follow(Box::new(position(DIAGRAM))))
        .expect("reader");
    // A plausible e4 while setting up must not become a move.
    wire.push(sentio_report(AFTER));
    let seen = until(&rx, |e| matches!(e, BoardEvent::Occupancy(_)));
    assert_eq!(
        seen.last(),
        Some(&BoardEvent::Occupancy(codes(AFTER).map(|p| !p.is_empty())))
    );
    wire.push(sentio_report(DIAGRAM));
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert_eq!(seen.last(), Some(&BoardEvent::Pieces(codes(DIAGRAM))));
    wire.push(sentio_report(AFTER));
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert_eq!(seen.last(), Some(&BoardEvent::Pieces(codes(AFTER))));
    // Same fields, different piece, without another reading.
    let knight = "4k3/8/8/8/4N3/8/8/4K3";
    requests
        .send(BoardRequest::Follow(Box::new(position(knight))))
        .expect("reader");
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert_eq!(seen.last(), Some(&BoardEvent::Pieces(codes(knight))));
}

fn chessnut_position(placement: &str) -> Vec<u8> {
    let codes = codes(placement);
    // The report's 32 bytes: each rank from the eighth, h and g first.
    let nibble = |c: PieceCode| -> u8 {
        match c.fen_char() {
            None => 0,
            Some(c) => "-qkbpnRPrBNQK".find(c).expect("a piece") as u8,
        }
    };
    let mut report = vec![0x01, 0x24];
    for rank in codes.chunks(8) {
        for pair in (0..4).rev() {
            report.push(nibble(rank[pair * 2]) << 4 | nibble(rank[pair * 2 + 1]));
        }
    }
    report.extend([0xFF; 4]);
    report
}

/// A Chessnut Air rejects the Move report on Windows. The same reader can
/// reopen a different HID board and must retain only the requested lights.
#[test]
fn chessnut_usb_rechecks_reports_when_switching_from_move_to_air() {
    struct Hid {
        outputs: &'static [u8],
        sent: Vec<Vec<u8>>,
        position: Option<Vec<u8>>,
        deadline: Instant,
    }

    impl BoardLink for Hid {
        fn kind(&self) -> BoardKind {
            BoardKind::Chessnut
        }

        fn hid_output_reports(&self) -> Option<&[u8]> {
            Some(self.outputs)
        }

        fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
            self.sent.push(bytes.to_vec());
            if !self.outputs.contains(&bytes[0]) {
                return Err(std::io::Error::from_raw_os_error(87).into());
            }
            Ok(())
        }

        fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
            assert!(Instant::now() < self.deadline, "missing HID writes");
            if self.sent.len() >= 2 {
                let position = self.position.take().ok_or(LinkError::Disconnected)?;
                buf[..position.len()].copy_from_slice(&position);
                return Ok(position.len());
            }
            thread::sleep(timeout);
            Ok(0)
        }
    }

    let (tx, rx) = mpsc::channel();
    let (requests, requests_rx) = mpsc::channel();
    let mut reader = Reader::new(&tx, &requests_rx);
    let lights = vec![field(Square::E4)];
    requests
        .send(BoardRequest::Lights(lights.clone()))
        .expect("reader");
    for (outputs, leds) in [
        (&[0x21, 0x41, 0x43][..], chessnut::leds_move(&lights)),
        (&[0x21, 0x0a, 0x29, 0x31][..], chessnut::leds(&lights)),
    ] {
        let mut link = Hid {
            outputs,
            sent: vec![],
            position: Some(chessnut_position(START)),
            deadline: Instant::now() + WAIT,
        };
        assert!(matches!(
            reader.run(&mut link),
            Err(LinkError::Disconnected)
        ));
        assert_eq!(link.sent, [chessnut::REALTIME.to_vec(), leds]);
        assert!(matches!(rx.try_recv(), Ok(BoardEvent::Connected { .. })));
        assert_eq!(rx.try_recv(), Ok(BoardEvent::Pieces(codes(START))));
    }
}

/// A Bluetooth Chessnut reports positions before the model is known. Its
/// lights wait for the reply to PicoChess's combined model request.
#[test]
fn a_bluetooth_chessnut_is_read_and_lit() {
    let wire = Wire::default();
    let start_report = chessnut_position(START);
    let link = Scripted {
        kind: BoardKind::Chessnut,
        probe: &[],
        wire: wire.clone(),
        answer: Box::new(move |bytes| match bytes {
            [0x21, 0x01, 0x00] => vec![start_report.clone()],
            [0x41, 0x01, 0x15, 0x31, 0x01, 0x00] => vec![vec![0x32, 0x01, 0x00]],
            _ => Vec::new(),
        }),
    };
    let (rx, requests) = start(link);
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert!(seen.contains(&BoardEvent::Connected {
        trademark: chessnut::NAME.into()
    }));
    assert_eq!(seen.last(), Some(&BoardEvent::Pieces(codes(START))));
    let lights = vec![field(Square::E2), field(Square::E4)];
    requests
        .send(BoardRequest::Lights(lights.clone()))
        .expect("the reader");
    let leds = chessnut::leds(&lights);
    let deadline = Instant::now() + WAIT;
    while !wire.sent().contains(&leds) {
        assert!(
            Instant::now() < deadline,
            "the lights not sent: {:?}",
            wire.sent()
        );
        thread::sleep(POLL);
    }
    let sent = wire.sent();
    assert_eq!(sent[0], chessnut::REALTIME);
}

/// The e-board behind a CH340 converter's IDs: probed (its trademark asked for once the
/// listening is over), then read as the e-board.
#[test]
fn an_eboard_behind_a_converter_is_probed() {
    /// The e-board's emulator, behind IDs that do not tell.
    struct Converter(TestLink);

    impl BoardLink for Converter {
        fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
            self.0.write(bytes)
        }

        fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
            self.0.read(buf, timeout)
        }

        fn kind(&self) -> BoardKind {
            BoardKind::Unidentified
        }

        fn probe(&self) -> &'static [BoardKind] {
            &[BoardKind::EBoard]
        }
    }

    let (tx, rx) = mpsc::channel();
    let (_requests, requests_rx) = mpsc::channel();
    let link = Converter(TestLink {
        board: Some(BoardEmulator::new()),
    });
    spawn(Box::new(link), tx, requests_rx).expect("thread");
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert_eq!(seen[0], BoardEvent::Note("probe: e-board answers".into()));
    assert!(matches!(seen[1], BoardEvent::Connected { .. }));
}

/// A converter that answers no probe: said lost once, and probed again meanwhile.
#[test]
fn a_board_that_answers_no_probe_is_said_lost_once() {
    let wire = Wire::default();
    let link = Scripted {
        kind: BoardKind::Unidentified,
        probe: &[BoardKind::EBoard],
        wire: wire.clone(),
        answer: Box::new(|_| Vec::new()),
    };
    let (rx, _requests) = start(link);
    assert_eq!(
        rx.recv_timeout(WAIT),
        Ok(BoardEvent::Disconnected(Lost::Unanswered(vec![
            BoardKind::EBoard
        ])))
    );
    // Asked again in the next round, and not said again.
    let deadline = Instant::now() + WAIT;
    while wire.sent().len() < 2 {
        assert!(Instant::now() < deadline, "not asked again");
        thread::sleep(POLL);
    }
    assert!(rx.try_recv().is_err());
}

#[test]
fn a_silent_ft232_retries_on_the_eboard_line() {
    use femtochess_eboard_proto::Message;
    let board = femtochess_platform::usb::known(0x0403, 0x6001).expect("FT232");
    let wire = Wire::default();
    let lines = wire.lines.clone();
    let link = Scripted {
        kind: board.kind,
        probe: board.probe,
        wire: wire.clone(),
        answer: Box::new(move |bytes| {
            if bytes.contains(&0x42)
                && lines.lock().expect("line history").last() == Some(&(9600, true))
            {
                vec![Message::BoardDump(codes(START)).encode()]
            } else {
                Vec::new()
            }
        }),
    };
    let (rx, _requests) = start(link);
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(22)),
        Ok(BoardEvent::Disconnected(Lost::Unanswered(
            board.probe.to_vec()
        )))
    );
    let seen = until(&rx, |e| matches!(e, BoardEvent::Pieces(_)));
    assert_eq!(seen.last(), Some(&BoardEvent::Pieces(codes(START))));
    assert_eq!(
        *wire.lines.lock().expect("line history"),
        [
            (38400, false),
            (1200, false),
            (9600, false),
            (4800, false),
            (2400, false),
            (9600, true)
        ]
    );
}

#[test]
fn osa_reports_the_last_engine_move_before_the_draw() {
    // Analyst D, 9600 baud: White plays 54.Ke3, repeating the position
    // after 50.a4 and 52.Ke3. The result arrives before the MOVE prompt.
    let link = Scripted {
        kind: BoardKind::SaitekOsa,
        probe: &[],
        wire: Wire::default(),
        answer: Box::new(|cmd| match cmd {
            b"o\r" => vec![b"- Saitek OSA (9600 baud), Version 1.5 -\r\n>\x17".to_vec()],
            b"POSITION\r" => vec![
                b"- - - - - - - -\r\n- - - - - - - -\r\n\
                - p - - - - - -\r\np - p - k - - p\r\nP - P - - - - P\r\n\
                - P - - - K - -\r\n- - - - - - - -\r\n- - - - - - - -\r\n>\x17"
                    .to_vec(),
            ],
            b"MOVE F3-E3\r" => vec![
                b" 54. Kf3-e3   00:02  \r\n".to_vec(),
                b"       .5-".to_vec(),
                b".5\r\n>\x17".to_vec(),
            ],
            _ => vec![b">\x17".to_vec()],
        }),
    };
    let (rx, requests) = start(link);
    let before = codes("8/8/1p6/p1p1k2p/P1P4P/1P3K2/8/8");
    until(&rx, |e| *e == BoardEvent::LogicalPieces(before));
    requests
        .send(BoardRequest::EngineMove {
            mv: shakmaty::Move::Normal {
                role: shakmaty::Role::King,
                from: Square::F3,
                to: Square::E3,
                capture: None,
                promotion: None,
            },
            before: Box::new(before),
            flip_opening: false,
        })
        .expect("engine move");
    assert_eq!(
        until(&rx, |e| *e == BoardEvent::Draw),
        [
            BoardEvent::LogicalPieces(codes("8/8/1p6/p1p1k2p/P1P4P/1P2K3/8/8")),
            BoardEvent::Draw
        ]
    );
}

#[test]
fn osa_ftdi_discovery_requires_a_greeting_and_a_prompt() {
    let wire = Wire::default();
    let lines = wire.lines.clone();
    let board = femtochess_platform::usb::known(0x0403, 0x6001).expect("FT232R entry");
    let mut first_open = true;
    let link = Scripted {
        kind: board.kind,
        probe: board.probe,
        wire: wire.clone(),
        answer: Box::new(move |bytes| {
            if matches!(bytes, b"BOARD ON\r" | b"ANALYSIS\r" | b"GAME\r" | b"NEW\r") {
                return vec![b">\x17".to_vec()];
            }
            if bytes == b"POSITION\r" {
                let mut diagram = String::new();
                for row in codes(START).chunks(8) {
                    for piece in row {
                        diagram.push(piece.fen_char().unwrap_or('-'));
                        diagram.push(' ');
                    }
                    diagram.push_str("\r\n");
                }
                diagram.push_str(">\x17");
                return vec![diagram.into_bytes()];
            }
            if lines.lock().expect("line history").last() != Some(&(9600, false)) {
                return vec![b">\x17".to_vec()];
            }
            if std::mem::take(&mut first_open) {
                assert_eq!(bytes, b"o\r");
                // FT232R trace from the Renaissance at 9600 baud.
                return vec![
                    b"\r\n".to_vec(),
                    b"???".to_vec(),
                    b"\r\n".to_vec(),
                    b">\x17".to_vec(),
                ];
            }
            if bytes != b"OPEN\r" && bytes != b"o\r" {
                return vec![];
            }
            vec![
                b"- Saitek OSA (9600 baud), Ver".to_vec(),
                b"sion 1.5 -\r\n>".to_vec(),
                vec![0x17],
            ]
        }),
    };
    let (rx, _requests) = start(link);
    // The earlier probes and the unanswered 1200 baud greeting take about eleven seconds.
    assert_eq!(
        rx.recv_timeout(WAIT * 2),
        Ok(BoardEvent::Note(
            "probe: Saitek OSA answers at 9600 baud".into()
        ))
    );
    let seen = until(&rx, |e| matches!(e, BoardEvent::LogicalPieces(_)));
    assert_eq!(seen.last(), Some(&BoardEvent::LogicalPieces(codes(START))));
    assert_eq!(
        wire.sent().iter().filter(|cmd| *cmd == b"OPEN\r").count(),
        1
    );
    assert_eq!(
        *wire.lines.lock().expect("line history"),
        [(38400, false), (1200, false), (9600, false)]
    );
}

#[test]
fn lights_do_not_cancel_a_move_and_a_reopened_link_drops_old_moves() {
    let (events, _rx) = mpsc::channel();
    let (tx, requests) = mpsc::channel();
    let mut reader = Reader::new(&events, &requests);
    let mv = shakmaty::uci::UciMove::from_ascii(b"e2e4")
        .expect("UCI")
        .to_move(&shakmaty::Chess::default())
        .expect("legal opening");
    tx.send(BoardRequest::EngineMove {
        mv,
        before: Box::new(codes(START)),
        flip_opening: false,
    })
    .expect("move");
    tx.send(BoardRequest::Lights(vec![field(Square::E4)]))
        .expect("lights");
    assert!(reader.take_requests());
    assert_eq!(reader.engine_move.as_ref().map(|(m, ..)| *m), Some(mv));
    let mut link = TestLink { board: None };
    let mut osa = femtochess_eboard_proto::saitek_osa::Osa::default();
    assert!(
        reader
            .session(&mut link, BoardKind::SaitekOsa, &mut osa)
            .is_err()
    );
    assert!(reader.engine_move.is_none());
}

/// Only the DIN side failed. The USB handle stays exclusive until dropped.
#[test]
fn osa_releases_the_converter_before_reopening() {
    let wire = Wire::default();
    let handle = Arc::downgrade(&wire.sent);
    let link = Scripted {
        kind: BoardKind::SaitekOsa,
        probe: &[],
        wire,
        // A prompt without identification fails the session with USB still live.
        answer: Box::new(|_| vec![b">\x17".to_vec()]),
    };
    let (events, rx) = mpsc::channel();
    let (_tx, requests) = mpsc::channel();
    let (opened, check) = mpsc::channel();
    let reader = spawn_reconnecting(
        Box::new(link),
        move || {
            opened.send(handle.upgrade().is_none()).expect("report");
            Ok(Box::new(TestLink { board: None }))
        },
        events,
        requests,
    )
    .expect("reader");
    assert!(matches!(
        rx.recv_timeout(WAIT),
        Ok(BoardEvent::Disconnected(Lost::Failed(_)))
    ));
    drop(rx);
    assert!(check.recv_timeout(WAIT).expect("attempt to reopen"));
    reader.join().expect("reader finished");
}
