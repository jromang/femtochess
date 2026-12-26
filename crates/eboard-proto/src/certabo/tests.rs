//! Certabo's codec on PicoChess's recordings (its tests' data), and on reports made here from
//! PicoChess's code where it has no recording (the protocol, its lights, their pace).

#[path = "recordings.rs"]
mod recordings;

use std::time::Duration;

use super::*;
use crate::testing::{field, placement};
use recordings::*;

const STARTING: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR";

fn pieces(events: &[Event]) -> Vec<&[PieceId; Field::COUNT]> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Pieces(board) => Some(&**board),
            _ => None,
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// `tests/test_certabo_parser.py`, `TestParser`.

#[test]
fn parse_position() {
    let events = Parser::new().parse(POSITION.as_bytes());
    assert_eq!(pieces(&events).len(), 1);
}

#[test]
fn parse_two_different_positions() {
    let events = Parser::new().parse(TWO_POSITIONS.as_bytes());
    assert_eq!(pieces(&events).len(), 2);
}

#[test]
fn parse_invalid() {
    assert!(pieces(&Parser::new().parse(INVALID.as_bytes())).is_empty());
}

#[test]
fn parse_position_with_junk_in_front() {
    let events = Parser::new().parse(JUNK_IN_FRONT.as_bytes());
    assert_eq!(pieces(&events)[0][63], [3, 0, 0x54, 0xFC, 0x0F]);
}

#[test]
fn certabo_has_piece_recognition() {
    let events = Parser::new().parse(PIECE_RECOGNITION.as_bytes());
    assert!(events.contains(&Event::PieceRecognition));
}

#[test]
fn parse_position_in_two_parts() {
    let mut parser = Parser::new();
    let mut events = parser.parse(IN_TWO_PARTS_1.as_bytes());
    assert!(pieces(&events).is_empty());
    events.extend(parser.parse(IN_TWO_PARTS_2.as_bytes()));
    assert_eq!(pieces(&events)[0][63], [3, 0, 0x54, 0xFC, 0xAA]);
    // Its `L`: single lights.
    assert!(events.contains(&Event::Leds { rgb: false }));
}

#[test]
fn tabutronic_sentio_reports_occupancy_only() {
    let events = Parser::new().parse(b":255 255 0 0 0 0 255 255 \r\n");
    assert!(!events.contains(&Event::PieceRecognition));
    assert!(matches!(events[..], [Event::Occupancy(_)]));
}

#[test]
fn rank_masks_are_eight_bits_signed_or_not() {
    let occupied = |line: &str| {
        let events = Parser::new().parse(line.as_bytes());
        events.into_iter().find_map(|event| match event {
            Event::Occupancy(occupied) => Some(occupied.iter().filter(|&&on| on).count()),
            _ => None,
        })
    };
    assert_eq!(occupied(":-1 -128 0 0 0 0 0 255 \r\n"), Some(17));
    // A lost space makes one number of two: no board has these ranks.
    assert_eq!(occupied(":255255 0 0 0 0 0 0 255 \r\n"), None);
    assert_eq!(occupied(":256 0 0 0 0 0 0 -129 \r\n"), None);
}

#[test]
fn tabutronic_sentio_with_led_ack() {
    let events = Parser::new().parse(b":255 255 0 0 0 0 255 254\nL\r\n");
    let Some(Event::Occupancy(occupied)) = events.last() else {
        panic!("occupancy expected, got {events:?}");
    };
    let mut expected = [false; Field::COUNT];
    expected[..16].fill(true);
    expected[48..63].fill(true);
    assert_eq!(*occupied, expected);
}

// `TestCalibrator`.

fn reports(texts: &[&str]) -> Vec<[PieceId; Field::COUNT]> {
    let mut parser = Parser::new();
    texts
        .iter()
        .flat_map(|text| parser.parse(text.as_bytes()))
        .filter_map(|e| match e {
            Event::Pieces(board) => Some(*board),
            _ => None,
        })
        .collect()
}

#[test]
fn calibration_complete() {
    let mut calibrator = Calibrator::new();
    let boards = reports(&CALIBRATION);
    assert_eq!(boards.len(), 7);
    let mut done = None;
    for (i, board) in boards.into_iter().enumerate() {
        done = calibrator.add(&board);
        assert_eq!(done.is_some(), i == 6);
    }
    // 32 pieces, and the extra queens' fields found empty.
    let stones = done.expect("calibrated");
    assert_eq!(stones.values().filter(|p| !p.is_empty()).count(), 32);
}

#[test]
fn calibration_incomplete() {
    let mut calibrator = Calibrator::new();
    for board in reports(&CALIBRATION_INCOMPLETE) {
        assert!(calibrator.add(&board).is_none());
    }
}

// `TestCertaboBoardMessageParser`.

fn board_data() -> (Vec<[PieceId; Field::COUNT]>, Stones) {
    let mut calibrator = Calibrator::new();
    let mut stones = None;
    for board in reports(&[BOARD_START; 7]) {
        stones = calibrator.add(&board).or(stones);
    }
    let boards = reports(&[BOARD_START, BOARD_H7_GONE, BOARD_H7_GONE_NOISY]);
    (boards, stones.expect("calibrated"))
}

#[test]
fn low_gain_uses_the_most_common() {
    let (boards, stones) = board_data();
    let mut translator = Translator::new(true);
    let found: Vec<String> = boards
        .iter()
        .filter_map(|b| translator.translate(b, &stones))
        .map(|p| placement(&p))
        .collect();
    assert_eq!(
        found,
        [STARTING, "rnbqkbnr/ppppppp1/8/8/8/8/PPPPPPPP/RNBQKBNR"]
    );
}

#[test]
fn high_gain() {
    let (boards, stones) = board_data();
    let mut translator = Translator::new(false);
    let found: Vec<String> = boards
        .iter()
        .filter_map(|b| translator.translate(b, &stones))
        .map(|p| placement(&p))
        .collect();
    assert_eq!(
        found,
        [
            STARTING,
            "rnbqkbnr/ppppppp1/8/8/8/8/PPPPPPPP/RNBQKBNR",
            "rnb1k1n1/ppppppp1/8/8/8/8/P1PPPPP1/RNBQKBNR",
        ]
    );
}

// `tests/test_certabo_command.py`.

#[test]
fn led_commands() {
    assert_eq!(
        hex(&command(&[field("d2"), field("d4")])),
        "0000000008000800"
    );
    assert_eq!(
        hex(&command(&[field("e2"), field("e4")])),
        "0000000010001000"
    );
    // d2 and d4 on a board turned round are its e7 and e5.
    assert_eq!(
        hex(&command(&[field("e7"), field("e5")])),
        "0010001000000000"
    );
    assert_eq!(command(&[]), OFF);
}

// `tests/test_certabo_rgb_led_command_translator.py`.

#[test]
fn rgb_frames() {
    assert_eq!(rgb(&OFF), RGB_OFF);
    assert_eq!(rgb(&[0, 0, 0, 0x18, 0x18, 0, 0, 0]), RGB_CENTER);
    assert_eq!(rgb(&[0, 0, 0, 0, 0x10, 0, 0x10, 0]), RGB_E2_E4);
}

// The lights' pace (`led_control.py`, which PicoChess tests only for its thread).

const MS: fn(u64) -> Duration = Duration::from_millis;

#[test]
fn lights_go_both_ways_until_the_board_says_which_it_has() {
    let mut leds = LedControl::default();
    leds.restart(MS(0));
    let e2e4 = command(&[field("e2"), field("e4")]);
    leds.push(e2e4);
    assert!(leds.due(MS(500)).is_empty());
    assert_eq!(leds.due(MS(600)), vec![e2e4.to_vec()]);
    assert!(leds.due(MS(900)).is_empty());
    assert_eq!(leds.due(MS(1000)), vec![rgb(&e2e4)]);
    // Single lights: the same command again is not sent; another one, alone.
    leds.detected(false);
    leds.push(e2e4);
    assert!(leds.due(MS(2000)).is_empty());
    leds.push(OFF);
    assert_eq!(leds.due(MS(2000)), vec![OFF.to_vec()]);
    // RGB lights: the frame alone.
    leds.detected(true);
    leds.push(e2e4);
    assert!(leds.due(MS(2500)).is_empty());
    assert_eq!(leds.due(MS(2600)), vec![rgb(&e2e4)]);
}

#[test]
fn at_most_two_commands_wait_and_off_is_kept() {
    let mut leds = LedControl::default();
    leds.restart(MS(0));
    leds.detected(false);
    let a = command(&[field("a1")]);
    let b = command(&[field("b1")]);
    let c = command(&[field("c1")]);
    // Three waiting: the oldest goes; then two, the newer not off: the older goes too.
    for command in [a, b, c] {
        leds.push(command);
    }
    assert_eq!(leds.due(MS(600)), vec![c.to_vec()]);
    // A command, then off: both are kept, in turn.
    leds.push(a);
    leds.push(OFF);
    assert_eq!(leds.due(MS(1200)), vec![a.to_vec()]);
    assert_eq!(leds.due(MS(1800)), vec![OFF.to_vec()]);
}

// The protocol, on reports made from PicoChess's code: one identity per piece of the starting
// position, the extra queens', and the reports a board would send.

/// An identity for the piece first standing on `field`.
fn id(field: usize) -> PieceId {
    [1, 0, 0, 0, field as u8 + 1]
}

/// A report of these identities, as the board sends it.
fn report(ids: &[PieceId; Field::COUNT]) -> Vec<u8> {
    let numbers: Vec<String> = ids.iter().flatten().map(u8::to_string).collect();
    format!(":{}\r\n", numbers.join(" ")).into_bytes()
}

/// The starting position's identities, and the extra queens on d6 and d3 if asked.
fn starting(queens: bool) -> [PieceId; Field::COUNT] {
    let mut ids = [NO_PIECE; Field::COUNT];
    for f in (0..16).chain(48..64) {
        ids[f] = id(f);
    }
    if queens {
        ids[BLACK_EXTRA_QUEEN_FIELD] = id(BLACK_EXTRA_QUEEN_FIELD);
        ids[WHITE_EXTRA_QUEEN_FIELD] = id(WHITE_EXTRA_QUEEN_FIELD);
    }
    ids
}

fn moved(mut ids: [PieceId; Field::COUNT], from: &str, to: &str) -> [PieceId; Field::COUNT] {
    ids[field(to).index()] = ids[field(from).index()];
    ids[field(from).index()] = NO_PIECE;
    ids
}

fn positions(readings: &[Reading]) -> Vec<String> {
    readings
        .iter()
        .filter_map(|r| match r {
            Reading::Pieces(p) => Some(placement(p)),
            _ => None,
        })
        .collect()
}

/// The calibration with the extra queens: their lights while it lasts, then off; the extra
/// queens are known, but positions wait for the plain starting position; a move then, its
/// pieces; the high gain board reports each change at once.
#[test]
fn a_session_calibrates_then_reports_positions() {
    let mut board = Certabo::new(false);
    board.start(MS(0));
    let with_queens = report(&starting(true));
    let mut readings = Vec::new();
    let mut sent = Vec::new();
    for i in 0..Calibrator::REPORTS {
        readings.extend(board.receive(&with_queens, MS(100 * i as u64)));
        sent.extend(board.outgoing(MS(100 * i as u64)));
    }
    assert!(!board.calibrating());
    assert!(matches!(&readings[0], Reading::Identified(what) if what.contains("calibrating")));
    assert!(readings.contains(&Reading::Note(
        "Certabo: calibrated, 34 pieces known".into()
    )));
    assert_eq!(readings.last(), Some(&Reading::Identified(NAME.into())));
    // The calibration's lights went out (both ways: the board has not said which it has); then
    // off, 0.6 s later.
    assert_eq!(sent, vec![CALIBRATE.to_vec()]);
    let later: Vec<Vec<u8>> = (7..20).flat_map(|i| board.outgoing(MS(100 * i))).collect();
    assert_eq!(later, vec![rgb(&CALIBRATE), OFF.to_vec(), rgb(&OFF)]);

    // The queens still there: no position yet; then the starting position, then 1. e4.
    assert!(positions(&board.receive(&with_queens, MS(2000))).is_empty());
    let start = starting(false);
    assert_eq!(
        positions(&board.receive(&report(&start), MS(2100))),
        [STARTING]
    );
    let e4 = moved(start, "e2", "e4");
    assert_eq!(
        positions(&board.receive(&report(&e4), MS(2200))),
        ["rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR"]
    );
    // A spare queen put on the board is known.
    let mut queen = e4;
    queen[field("a4").index()] = id(WHITE_EXTRA_QUEEN_FIELD);
    assert_eq!(
        positions(&board.receive(&report(&queen), MS(2300))),
        ["rnbqkbnr/pppppppp/8/8/Q3P3/8/PPPP1PPP/RNBQKBNR"]
    );
}

/// A new link keeps what the calibration learnt: the next report is a position in full.
#[test]
fn a_new_link_keeps_the_calibration() {
    let mut board = Certabo::new(false);
    board.start(MS(0));
    let start = report(&starting(false));
    for _ in 0..Calibrator::REPORTS {
        board.receive(&start, MS(0));
    }
    assert_eq!(positions(&board.receive(&start, MS(0))), [STARTING]);
    assert!(positions(&board.receive(&start, MS(0))).is_empty());
    board.start(MS(5000));
    assert_eq!(positions(&board.receive(&start, MS(5000))), [STARTING]);
}

/// The lights asked for during the calibration wait for its end; then they follow the requests.
#[test]
fn lights_wait_for_the_calibration() {
    let mut board = Certabo::new(false);
    board.start(MS(0));
    // `L`: single lights. More than eight numbers: it recognises pieces, the calibration starts.
    board.receive(b"L\r\n:1 0 0 0 1 2 3 4 5 6 \r\n", MS(0));
    board.lights(&[field("e2"), field("e4")], MS(0));
    let start = report(&starting(false));
    let mut sent = Vec::new();
    for i in 0..Calibrator::REPORTS as u64 {
        board.receive(&start, MS(300 * i));
        sent.extend(board.outgoing(MS(300 * i)));
    }
    sent.extend((20..40).flat_map(|i| board.outgoing(MS(100 * i))));
    let e2e4 = command(&[field("e2"), field("e4")]);
    assert_eq!(sent, vec![CALIBRATE.to_vec(), e2e4.to_vec()]);
}

/// A board that senses occupancy only: said once, each change reported.
#[test]
fn occupancy_only_boards_report_their_changes() {
    let mut board = Certabo::new(true);
    board.start(MS(0));
    let full = b":255 255 0 0 0 0 255 255 \r\n";
    let readings = board.receive(full, MS(0));
    assert!(matches!(
        &readings[..],
        [Reading::Identified(_), Reading::Occupancy(_)]
    ));
    assert!(board.receive(full, MS(100)).is_empty());
    let lifted = board.receive(b":255 255 0 0 0 0 247 255 \r\n", MS(200));
    let [Reading::Occupancy(occupied)] = &lifted[..] else {
        panic!("a change, got {lifted:?}");
    };
    assert!(!occupied[field("e2").index()]);
}

#[test]
fn bauerino_requires_framed_rank_masks_and_sends_only_classic_lights() {
    let mut board = Certabo::bauerino();
    for junk in [
        "ESP32 boot: this console prints more than eight words at startup\r\n",
        "255 255 0 0 0 0 255 255 \r\n",
        ":255 255 0 0 0 0 255 256 \r\n",
        ":255 255 0 0 0 0 255 255 1\r\n",
        ":255 255 0 0 0 0 255 25",
    ] {
        assert!(board.receive(junk.as_bytes(), MS(0)).is_empty());
        assert!(!board.recognised());
    }
    board.receive(b"5 \r\n", MS(50));
    assert!(board.recognised());
    assert!(board.outgoing(MS(2000)).is_empty());
    board.start(MS(2000));
    let combined = b"boot:255 255 0 0 0 0 255 255 \r\n:255 255 0 0 8 0 247 255 \r\n";
    let readings = board.receive(combined, MS(2100));
    let [Reading::Occupancy(start), Reading::Occupancy(moved)] = readings.as_slice() else {
        panic!("expected both positions, got {readings:?}");
    };
    assert!(start[field("e2").index()] && !start[field("e4").index()]);
    assert!(!moved[field("e2").index()] && moved[field("e4").index()]);
    board.lights(&[field("e2"), field("e4")], MS(2000));
    assert_eq!(board.outgoing(MS(2600)), [vec![0, 0, 0, 0, 16, 0, 16, 0]]);
    assert!(board.outgoing(MS(3100)).is_empty());
}

/// A probe listens: the board's first report is the answer, and nothing is sent meanwhile.
#[test]
fn a_probe_recognises_a_report_and_sends_nothing() {
    let mut board = Certabo::new(true);
    board.probe(MS(0));
    assert!(!board.recognised());
    board.receive(&POSITION.as_bytes()[..400], MS(0));
    assert!(!board.recognised());
    board.receive(&POSITION.as_bytes()[400..], MS(100));
    assert!(board.recognised());
    assert!(board.outgoing(MS(5000)).is_empty());
}
