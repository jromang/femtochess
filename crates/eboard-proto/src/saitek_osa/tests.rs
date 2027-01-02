use super::*;
mod destination;
mod recovery;

fn decode(bytes: &[u8]) -> Vec<Event> {
    let mut decoder = Decoder::default();
    bytes.iter().filter_map(|&b| decoder.push(b)).collect()
}

#[test]
fn moves_do_not_acknowledge_commands() {
    assert_eq!(
        decode(b"  1. e2-e4   00:00  \x17 c7-c5   00:04\r\n>\x17"),
        [
            Event::Move("e2e4".into()),
            Event::Move("c7c5".into()),
            Event::Ready
        ]
    );
    for (line, uci) in [
        ("Qd8xd6+", "d8d6"),
        ("e5xd6ep", "e5d6"),
        ("e7-e8/Q++", "e7e8q"),
        ("O-O-O", "O-O-O"),
    ] {
        assert_eq!(parse_move(line).map(|m| m.notation).as_deref(), Some(uci));
    }
}

#[test]
fn recovers_after_noise_and_refusal() {
    let mut stream = vec![b'a'; 500];
    stream.extend_from_slice(b"\r\n???\r\n>\x17New Game\r\nTakeback\r\n");
    assert_eq!(
        decode(&stream),
        [
            Event::Overflow,
            Event::Refused,
            Event::Ready,
            Event::NewGame,
            Event::Takeback
        ]
    );
}

#[test]
fn a_refused_open_is_retried_only_once_and_only_after_the_prompt() {
    let now = Duration::ZERO;
    let mut osa = Osa::default();
    osa.start(now);
    assert_eq!(osa.outgoing(now), [OPEN]);
    osa.receive(b"\r\n???\r\n>", now);
    assert!(osa.outgoing(now).is_empty());
    osa.receive(b"\x17", now);
    assert_eq!(osa.outgoing(now), [RETRY_OPEN]);
    osa.receive(b"\r\n???\r\n>\x17", now);
    assert!(osa.failure(now).is_some());
    assert!(osa.outgoing(now).is_empty());
    assert!(!osa.recognised());
}

#[test]
fn only_a_committed_move_sends_move_and_rejection_restores_the_board() {
    let now = Duration::ZERO;
    let before = [PieceCode::Empty; 64];
    let mut osa = Osa {
        firmware: Firmware::Other,
        position: Some(before),
        ..Osa::default()
    };
    osa.lights(
        &[Field::new(52).expect("e2"), Field::new(36).expect("e4")],
        now,
    );
    assert!(osa.outgoing(now).is_empty());
    osa.engine_move("e7e8q", &before, false);
    let prompt = b">\x17";
    for command in [
        "BOARD OFF\r",
        "MOVE E7-E8/Q\r",
        "BOARD ON\r",
        "ANALYSIS\r",
        "POSITION\r",
    ] {
        assert_eq!(osa.outgoing(now), [command.as_bytes()]);
        assert!(osa.outgoing(now).is_empty());
        if command.starts_with("MOVE") {
            assert!(matches!(
                osa.receive(b"???\r\n", now).as_slice(),
                [Reading::Note(_)]
            ));
        }
        if command == "POSITION\r" {
            break;
        }
        osa.receive(prompt, now);
    }
    let incomplete = b"r n b q k b n r\r\n>\x17";
    assert!(osa.receive(incomplete, now).is_empty());
    assert_eq!(osa.outgoing(now), [POSITION]);
    assert!(osa.receive(incomplete, now).is_empty());
    assert_eq!(osa.failure(now), Some("OSA incomplete position"));
    osa.start(now);
    assert_eq!(osa.outgoing(now), [OPEN]);
    assert!(osa.failure(Duration::from_secs(6)).is_some());
    assert_eq!(move_command("O-O").expect("short castle"), "MOVE O-O\r");
    assert!(move_command("e2e4\rNEW").is_none());
}

fn idle_board() -> Osa {
    Osa {
        firmware: Firmware::Other,
        position: Some([PieceCode::Empty; 64]),
        poll_at: Some(IDLE_POLL),
        ..Osa::default()
    }
}

fn diagram(first: char) -> String {
    let mut rows = "- - - - - - - -\r\n".repeat(8);
    rows.replace_range(..1, &first.to_string());
    rows.push_str(">\x17");
    rows
}

const START: &[u8] = b"r n b q k b n r\r\np p p p p p p p\r\n\
    - - - - - - - -\r\n- - - - - - - -\r\n- - - - - - - -\r\n- - - - - - - -\r\n\
    P P P P P P P P\r\nR N B Q K B N R\r\n>\x17";

fn board_in_play() -> Osa {
    connected_board(RENAISSANCE, diagram('r').as_bytes())
}

fn connected_board(greeting: &[u8], pieces: &[u8]) -> Osa {
    let mut osa = Osa::default();
    let now = Duration::ZERO;
    osa.start(now);
    assert_eq!(osa.outgoing(now), [OPEN]);
    osa.receive(greeting, now);
    for cmd in ["BOARD ON\r", "ANALYSIS\r"] {
        assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
        osa.receive(b">\x17", now);
    }
    assert_eq!(osa.outgoing(now), [POSITION]);
    osa.receive(pieces, now);
    osa
}

const RENAISSANCE: &[u8] = b"- Saitek OSA (9600 baud), Version 1.5 -\r\n>\x17";
const OSA_14: &[u8] = b"- Saitek OSA (1200 baud), Version 1.4 -\r\n>\x17";
const E4: &[u8] = b"r n b q k b n r\r\np p p p p p p p\r\n\
    - - - - - - - -\r\n- - - - - - - -\r\n- - - - P - - -\r\n- - - - - - - -\r\n\
    P P P P - P P P\r\nR N B Q K B N R\r\n>\x17";

fn after_e4() -> Pieces {
    let mut before = crate::certabo::start_position();
    before.swap(52, 36);
    before
}

fn after_e5() -> Pieces {
    let mut black = after_e4();
    black.swap(12, 28);
    black
}

fn after_d4() -> Reading {
    let mut white = after_e5();
    white.swap(51, 35);
    Reading::Pieces(white)
}

fn black_reply(greeting: &[u8], echo: &[u8]) -> Osa {
    let mut osa = connected_board(greeting, E4);
    let now = Duration::ZERO;
    osa.engine_move("e7e5", &after_e4(), false);
    assert_eq!(osa.outgoing(now), [b"BOARD OFF\r"]);
    assert!(osa.receive(b">\x17", now).is_empty());
    assert_eq!(osa.outgoing(now), [b"MOVE E7-E5\r"]);
    assert!(osa.receive(echo, now).is_empty());
    assert!(osa.receive(b">\x17", now).is_empty());
    osa
}

#[test]
fn stray_byte_instead_of_board_on_prompt_retries_only_the_sensors_once() {
    let mut osa = black_reply(RENAISSANCE, b" e7-e5  00:01\r\n");
    assert_eq!(osa.outgoing(Duration::ZERO), [b"BOARD ON\r"]);
    assert!(osa.receive(b"\x87", Duration::from_millis(16)).is_empty());
    assert!(osa.outgoing(Duration::from_millis(50)).is_empty());
    let now = BOARD_ON_GRACE;
    assert_eq!(osa.failure(now), None);
    assert_eq!(osa.outgoing(now), [b"BOARD ON\r"]);
    assert!(osa.receive(b">\x17", now).is_empty());
    assert_eq!(osa.outgoing(now), [b"ANALYSIS\r"]);
    assert_eq!(osa.receive(b">\x17", now), [Reading::Pieces(after_e5())]);
    assert_eq!(osa.outgoing(now + SOURCE_LIGHT), [b"-\r"]);
}

#[test]
fn a_prompt_after_noise_does_not_repeat_board_on() {
    let mut osa = black_reply(RENAISSANCE, b" e7-e5\r\n");
    assert_eq!(osa.outgoing(Duration::ZERO), [b"BOARD ON\r"]);
    osa.receive(b"\x87", Duration::ZERO);
    assert!(osa.outgoing(BOARD_ON_GRACE / 2).is_empty());
    osa.receive(b"\r\n>\x17", BOARD_ON_GRACE / 2);
    assert_eq!(osa.outgoing(BOARD_ON_GRACE), [b"ANALYSIS\r"]);
}

#[test]
fn a_second_damaged_reply_or_a_lost_move_still_times_out() {
    let mut osa = black_reply(RENAISSANCE, b" e7-e5\r\n");
    for now in [Duration::ZERO, TIMEOUT] {
        assert_eq!(osa.outgoing(now), [b"BOARD ON\r"]);
        osa.receive(b"\x87", now);
    }
    assert!(osa.failure(TIMEOUT * 2).is_some());
    assert!(osa.outgoing(TIMEOUT * 2).is_empty());

    let mut osa = connected_board(RENAISSANCE, E4);
    osa.engine_move("e7e5", &after_e4(), false);
    assert_eq!(osa.outgoing(Duration::ZERO), [b"BOARD OFF\r"]);
    osa.receive(b">\x17", Duration::ZERO);
    assert_eq!(osa.outgoing(Duration::ZERO), [b"MOVE E7-E5\r"]);
    osa.receive(b"\x87", Duration::ZERO);
    assert!(osa.failure(TIMEOUT).is_some());
    assert!(osa.outgoing(TIMEOUT).is_empty());
}

fn confirmed_move() -> Osa {
    let mut osa = black_reply(RENAISSANCE, b" e7-e5  00:01\r\n");
    let now = Duration::ZERO;
    assert_eq!(osa.outgoing(now), [b"BOARD ON\r"]);
    assert!(osa.receive(b">\x17", now).is_empty());
    assert_eq!(osa.outgoing(now), [b"ANALYSIS\r"]);
    assert_eq!(osa.receive(b">\x17", now), [Reading::Pieces(after_e5())]);
    assert!(osa.outgoing(now).is_empty());
    osa
}

fn guiding() -> Osa {
    let mut osa = confirmed_move();
    assert_eq!(osa.outgoing(SOURCE_LIGHT), [b"-\r"]);
    assert!(osa.receive(b">\x17", SOURCE_LIGHT).is_empty());
    osa
}

#[test]
fn the_display_returns_to_sensor_guidance_without_undoing_the_engine_move() {
    let mut osa = guiding();
    let end = SOURCE_LIGHT + SHOW_MOVE;
    let before = end.saturating_sub(Duration::from_millis(1));
    assert!(osa.outgoing(before).is_empty());
    assert_eq!(osa.outgoing(end), [b"ANALYSIS\r"]);
    assert!(osa.receive(b">\x17", end).is_empty());
    assert!(osa.receive(b" e7-e5  00:02\r\n", end).is_empty());
    assert_eq!(osa.receive(b" 2. d2-d4  00:01  \x17", end), [after_d4()]);
    assert!(osa.outgoing(end).is_empty());
}

#[test]
fn two_moves_between_the_diagram_and_prompt_are_both_reported() {
    let mut osa = connected_board(RENAISSANCE, E4);
    assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
    let rows = E4.strip_suffix(b">\x17").expect("diagram ends in a prompt");
    assert!(osa.receive(rows, IDLE_POLL).is_empty());
    assert_eq!(
        osa.receive(b" e7-e5\r\n e7-e5\r\n 2. d2-d4\x17>\x17", IDLE_POLL),
        [Reading::Pieces(after_e5()), after_d4()]
    );
    assert!(osa.outgoing(IDLE_POLL).is_empty());
}

#[test]
fn a_fast_reply_cancels_the_key_or_its_delayed_clear() {
    for mut osa in [confirmed_move(), guiding()] {
        assert_eq!(osa.receive(b" 2. d2-d4\x17", SOURCE_LIGHT), [after_d4()]);
        assert!(osa.outgoing(SOURCE_LIGHT + SHOW_MOVE).is_empty());
    }
}

#[test]
fn losing_the_link_during_guidance_forgets_the_move_on_reopen() {
    let mut osa = guiding();
    let end = SOURCE_LIGHT + SHOW_MOVE;
    assert_eq!(osa.outgoing(end), [b"ANALYSIS\r"]);
    let now = end + TIMEOUT;
    assert!(osa.failure(now).is_some());
    osa.start(now);
    assert_eq!(osa.outgoing(now), [OPEN]);
    osa.receive(RENAISSANCE, now);
    for cmd in ["BOARD ON\r", "ANALYSIS\r"] {
        assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
        osa.receive(b">\x17", now);
    }
    assert_eq!(osa.outgoing(now), [POSITION]);
    assert_eq!(osa.receive(E4, now), [Reading::Pieces(after_e4())]);
    assert!(osa.outgoing(now).is_empty());
}

#[test]
fn a_refused_key_checks_the_diagram_without_repeating_the_move() {
    let mut osa = confirmed_move();
    let now = SOURCE_LIGHT;
    assert_eq!(osa.outgoing(now), [b"-\r"]);
    assert!(matches!(
        osa.receive(b"???\r\n>\x17", now).as_slice(),
        [Reading::Note(_)]
    ));
    assert_eq!(osa.outgoing(now), [POSITION]);
    assert_eq!(osa.receive(E4, now), [Reading::Pieces(after_e4())]);
    assert_eq!(osa.failure(now), None);
    assert_eq!(
        osa.receive(b" e7-e5\r\n", now),
        [Reading::Pieces(after_e5())]
    );
    assert!(osa.outgoing(now).is_empty());
}

#[test]
fn new_game_interrupts_guidance_and_a_real_takeback_still_resynchronises() {
    for event in [b"New Game\r\n".as_slice(), b"Takeback\r\n"] {
        let mut osa = guiding();
        assert!(osa.receive(event, SOURCE_LIGHT).is_empty());
        let now = SOURCE_LIGHT + BOARD_SETTLE;
        let commands = if event.starts_with(b"New") {
            ["ANALYSIS\r", "BOARD ON\r"]
        } else {
            ["BOARD ON\r", "ANALYSIS\r"]
        };
        for cmd in commands {
            assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
            osa.receive(b">\x17", now);
        }
        assert_eq!(osa.outgoing(now), [POSITION]);
        assert!(matches!(
            osa.receive(E4, now).as_slice(),
            [Reading::Pieces(_)]
        ));
        assert!(osa.outgoing(now).is_empty());
    }
}

#[test]
fn only_a_confirmed_renaissance_move_gets_the_display_key() {
    for echo in [b"".as_slice(), b" c7-c5\r\n", b" Ne7-e5\r\n"] {
        let mut osa = black_reply(RENAISSANCE, echo);
        assert_eq!(osa.outgoing(Duration::ZERO), [b"BOARD ON\r"]);
        osa.receive(b">\x17", Duration::ZERO);
        assert_eq!(osa.outgoing(Duration::ZERO), [b"ANALYSIS\r"]);
        osa.receive(b">\x17", Duration::ZERO);
        assert_eq!(osa.outgoing(SOURCE_LIGHT), [POSITION]);
    }
    for greeting in [OSA_14, RENAISSANCE] {
        let echo: &[u8] = if greeting == RENAISSANCE {
            b" e7-e5\r\n .5-.5\r\n"
        } else {
            b" e7-e5\r\n"
        };
        let mut osa = black_reply(greeting, echo);
        assert_eq!(osa.outgoing(Duration::ZERO), [b"BOARD ON\r"]);
        osa.receive(b">\x17", Duration::ZERO);
        assert_eq!(osa.outgoing(Duration::ZERO), [b"ANALYSIS\r"]);
        osa.receive(b">\x17", Duration::ZERO);
        assert!(osa.outgoing(SOURCE_LIGHT).is_empty());
    }
}

#[test]
fn a_late_result_or_a_different_move_suppresses_guidance() {
    let now = Duration::ZERO;
    for late in [b" .5-.5\r\n".as_slice(), b" 2. d2-d4\x17"] {
        let mut osa = black_reply(RENAISSANCE, b" e7-e5\r\n");
        assert!(osa.receive(late, now).is_empty());
        assert_eq!(osa.outgoing(now), [b"BOARD ON\r"]);
        osa.receive(b">\x17", now);
        assert_eq!(osa.outgoing(now), [b"ANALYSIS\r"]);
        let result = osa.receive(b">\x17", now);
        if late.starts_with(b" .") {
            assert!(matches!(
                result.as_slice(),
                [Reading::Pieces(_), Reading::Draw]
            ));
        } else {
            assert!(result.is_empty());
            assert_eq!(osa.outgoing(now), [POSITION]);
        }
    }
}

#[test]
fn repeated_new_game_lines_restart_the_wait_without_reopening_the_link() {
    let mut osa = board_in_play();
    // Both FT232R bursts on the Renaissance ended in a blank line, without a prompt.
    for time in [717_280, 1_479_822] {
        let first = Duration::from_millis(time);
        for (offset, bytes) in [
            (0, b"               New Game\r\n".as_slice()),
            (16, b"             "),
            (32, b"            New G"),
            (48, b"ame\r\n"),
            (240, b"\r\n"),
        ] {
            let now = first + Duration::from_millis(offset);
            assert!(osa.receive(bytes, now).is_empty());
            assert!(osa.outgoing(now).is_empty());
        }
        let now = first + BOARD_SETTLE;
        assert!(osa.outgoing(now).is_empty());
        let now = now + Duration::from_millis(48);
        for cmd in ["ANALYSIS\r", "BOARD ON\r"] {
            assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
            assert!(osa.outgoing(now).is_empty());
            assert!(osa.receive(b">\x17", now).is_empty());
        }
        assert_eq!(osa.outgoing(now), [POSITION]);
        let mut start = crate::certabo::start_position();
        assert_eq!(osa.receive(START, now), [Reading::Pieces(start)]);
        start.swap(52, 36);
        assert_eq!(
            osa.receive(b"  1. e2-e4   00:01  \x17", now),
            [Reading::Pieces(start)]
        );
        assert!(osa.outgoing(now).is_empty());
        assert_eq!(osa.failure(now + TIMEOUT), None);
    }
}

#[test]
fn a_physical_reset_can_interrupt_a_diagram_without_a_prompt() {
    let mut osa = board_in_play();
    assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
    let reset = IDLE_POLL + TIMEOUT.saturating_sub(Duration::from_millis(100));
    osa.receive(b"r n b q k b n r\r\nNew Game\r\n", reset);
    assert_eq!(osa.failure(IDLE_POLL + TIMEOUT), None);
    let now = reset + BOARD_SETTLE;
    for cmd in ["ANALYSIS\r", "BOARD ON\r"] {
        assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
        osa.receive(b">\x17", now);
    }
    assert_eq!(osa.outgoing(now), [POSITION]);
    assert_eq!(
        osa.receive(START, now),
        [Reading::Pieces(crate::certabo::start_position())]
    );
}

#[test]
fn takeback_during_open_restores_white_once_before_reporting_the_start() {
    let now = Duration::ZERO;
    let mut osa = Osa::default();
    osa.start(now);
    assert_eq!(osa.outgoing(now), [OPEN]);
    // Renaissance 1.5, 9600 baud: Takeback arrives before the prompt.
    osa.receive(
        b"- Saitek OSA (9600 baud), Version 1.5 -\r\n  Takeback\r\n>\x17",
        now,
    );
    let now = now + BOARD_SETTLE;
    for cmd in [
        "BOARD ON\r",
        "ANALYSIS\r",
        "POSITION\r",
        "GAME\r",
        "NEW\r",
        "ANALYSIS\r",
        "BOARD ON\r",
    ] {
        assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
        let reply: &[u8] = match cmd {
            "POSITION\r" => START,
            "NEW\r" => b" New Game\r\n>\x17",
            _ => b"\r\n>\x17",
        };
        assert!(osa.receive(reply, now).is_empty());
    }
    assert_eq!(osa.outgoing(now), [POSITION]);
    assert_eq!(
        osa.receive(START, now),
        [Reading::Pieces(crate::certabo::start_position())]
    );
    assert_eq!(osa.outgoing(now + IDLE_POLL), [POSITION]);
    assert!(osa.receive(START, now + IDLE_POLL).is_empty());
    assert!(osa.outgoing(now + IDLE_POLL).is_empty());
}

#[test]
fn a_repetition_or_an_uncertain_history_never_resets_the_game() {
    let now = Duration::ZERO;
    for history in [
        " 1. Ng1-f3  \x17 Ng8-f6\r\n 2. Nf3-g1  \x17 Nf6-g8\r\n",
        "???\r\n",
        "\u{fffd}\r\n",
    ] {
        let mut osa = idle_board();
        osa.receive(b"Takeback\r\n", now);
        let now = now + BOARD_SETTLE;
        for cmd in ["BOARD ON\r", "ANALYSIS\r"] {
            assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
            osa.receive(b">\x17", now);
        }
        assert_eq!(osa.outgoing(now), [POSITION]);
        assert!(osa.receive(START, now).is_empty());
        assert_eq!(osa.outgoing(now), [b"GAME\r"]);
        for chunk in history.as_bytes().chunks(3) {
            assert!(osa.receive(chunk, now).is_empty());
            assert!(osa.outgoing(now).is_empty());
        }
        assert!(osa.receive(b">\x17", now).is_empty());
        assert_eq!(osa.outgoing(now), [POSITION]);
        assert_eq!(
            osa.receive(START, now),
            [Reading::Pieces(crate::certabo::start_position())]
        );
        assert!(osa.outgoing(now).is_empty());
    }
}

#[test]
fn a_black_opening_turns_the_sensors_once_and_waits_for_each_prompt() {
    let now = Duration::ZERO;
    let mut osa = idle_board();
    let start = crate::certabo::start_position();
    osa.position = Some(start);
    osa.engine_move("e2e4", &start, true);
    assert_eq!(osa.outgoing(now), [b"NEW\r"]);
    osa.receive(b"  New Game\r\n", now);
    assert!(osa.outgoing(now).is_empty());
    for command in [
        "BOARD OFF\r",
        "PLAY\r",
        "ANALYSIS\r",
        "MOVE E2-E4\r",
        "BOARD ON\r",
        "ANALYSIS\r",
        "POSITION\r",
    ] {
        osa.receive(b">\x17", now);
        assert_eq!(osa.outgoing(now), [command.as_bytes()]);
    }
}

#[test]
fn player_moves_are_immediate_and_engine_echoes_wait_for_analysis() {
    let mut osa = idle_board();
    let now = Duration::ZERO;
    let mut codes = [PieceCode::Empty; 64];
    codes[52] = PieceCode::WhitePawn;
    codes[12] = PieceCode::BlackPawn;
    osa.position = Some(codes);
    codes.swap(52, 36);
    assert!(osa.receive(b"  1. e2-e", now).is_empty());
    assert_eq!(
        osa.receive(b"4   00:01  \x17", now),
        [Reading::Pieces(codes)]
    );
    assert!(osa.outgoing(now).is_empty());
    osa.engine_move("e7e5", &codes, false);
    assert_eq!(osa.outgoing(now), [b"BOARD OFF\r"]);
    osa.receive(b">\x17", now);
    assert_eq!(osa.outgoing(now), [b"MOVE E7-E5\r"]);
    assert!(osa.receive(b" e7-e5   00:02\r\n>\x17", now).is_empty());
    assert_eq!(osa.position, Some(codes));
    assert_eq!(osa.outgoing(now), [b"BOARD ON\r"]);
    assert!(osa.receive(b">\x17", now).is_empty());
    assert_eq!(osa.outgoing(now), [b"ANALYSIS\r"]);
    codes.swap(12, 28);
    assert_eq!(osa.receive(b">\x17", now), [Reading::Pieces(codes)]);
    assert!(osa.receive(b" e7-e5   00:02\r\n", now).is_empty());
    assert!(osa.outgoing(now).is_empty());
}

#[test]
fn an_absent_or_mismatched_echo_keeps_the_diagram_check() {
    for echo in ["", "c7-c5\r\n", "???\r\ne7-e5\r\n"] {
        let mut osa = idle_board();
        let now = Duration::ZERO;
        let mut codes = [PieceCode::Empty; 64];
        codes[10] = PieceCode::BlackPawn;
        codes[12] = PieceCode::BlackPawn;
        osa.position = Some(codes);
        osa.engine_move("e7e5", &codes, false);
        for command in ["BOARD OFF\r", "MOVE E7-E5\r", "BOARD ON\r", "ANALYSIS\r"] {
            assert_eq!(osa.outgoing(now), [command.as_bytes()]);
            if command.starts_with("MOVE") {
                osa.receive(echo.as_bytes(), now);
            }
            assert!(osa.receive(b">\x17", now).is_empty());
        }
        assert_eq!(osa.position, Some(codes));
        assert_eq!(osa.outgoing(now), [POSITION]);
    }
}

#[test]
fn renaissance_black_capture_is_reported_once_without_a_position_request() {
    let mut osa = idle_board();
    let mut codes = [PieceCode::Empty; 64];
    codes[28] = PieceCode::BlackPawn; // e5
    codes[35] = PieceCode::WhitePawn; // d4
    osa.position = Some(codes);
    // FT232R, Renaissance 1.5 at 9600 baud, both automatic and manual.
    let now = Duration::from_millis(35028);
    assert!(osa.receive(b"                      ", now).is_empty());
    codes[28] = PieceCode::Empty;
    codes[35] = PieceCode::BlackPawn;
    assert_eq!(
        osa.receive(b"e5xd4    00:06\r\n", now),
        [Reading::Pieces(codes)]
    );
    assert!(osa.outgoing(now).is_empty());
    let again = now + Duration::from_millis(64);
    assert!(
        osa.receive(b"                               e5xd4    00:06\r\n", again)
            .is_empty()
    );
    assert!(osa.outgoing(again).is_empty());
    assert_eq!(osa.failure(now + TIMEOUT), None);
}

fn announce_castle(osa: &mut Osa) -> Pieces {
    let now = Duration::ZERO;
    let opening = b"e7-e5\r\n2. Ng1-f3\x17Ng8-f6\r\n3. Bf1-c4\x17Bf8-c5\r\n4. d2-d3\x17";
    let Some(Reading::Pieces(codes)) = osa.receive(opening, now).pop() else {
        panic!("the opening should produce a position");
    };
    osa.engine_move("O-O", &codes, false);
    codes
}

#[test]
fn the_renaissance_reads_the_castle_and_a_quick_reply_from_the_sensors() {
    let mut osa = connected_board(RENAISSANCE, E4);
    let mut codes = announce_castle(&mut osa);
    assert_eq!(
        osa.outgoing(Duration::ZERO),
        [b"$0E001B00087480B5400420020002\r"]
    );
    assert!(osa.receive(b">\x17", Duration::ZERO).is_empty());
    let now = Duration::from_secs(10);
    assert_eq!(osa.outgoing(now), [b"$050010001B\r"]);
    codes.swap(4, 6);
    codes.swap(7, 5);
    let mut reply = codes;
    reply.swap(48, 40);
    assert_eq!(
        osa.receive(b" O-O 00:01\r\n5. a2-a3\x17", now),
        [Reading::Pieces(codes), Reading::Pieces(reply)]
    );
    assert!(osa.outgoing(now).is_empty());
    assert_eq!(osa.failure(now + TIMEOUT), None);
}

#[test]
fn a_castle_on_the_sensors_supersedes_a_pending_lamp_command() {
    for sent in [true, false] {
        let now = Duration::ZERO;
        let mut osa = connected_board(RENAISSANCE, E4);
        let mut codes = announce_castle(&mut osa);
        if sent {
            assert_eq!(osa.outgoing(now).len(), 1);
        }
        codes.swap(4, 6);
        codes.swap(7, 5);
        assert_eq!(
            osa.receive(b" O-O 00:01\r\n", now),
            [Reading::Pieces(codes)]
        );
        assert!(osa.outgoing(now).is_empty());
        assert_eq!(osa.failure(TIMEOUT), None);
        assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
    }
}

#[test]
fn a_refused_or_lost_lamp_command_checks_the_diagram_with_sensors_on() {
    for refused in [true, false] {
        let mut osa = connected_board(RENAISSANCE, E4);
        announce_castle(&mut osa);
        assert_eq!(osa.outgoing(Duration::ZERO).len(), 1);
        let check = if refused {
            assert!(matches!(
                osa.receive(b"???\r\n>\x17", Duration::ZERO).as_slice(),
                [Reading::Note(_)]
            ));
            Duration::ZERO
        } else {
            TIMEOUT
        };
        assert_eq!(osa.failure(check), None);
        assert_eq!(osa.outgoing(check), [POSITION]);
    }
}

#[test]
fn older_saiteks_still_receive_castling_commands() {
    let mut osa = connected_board(OSA_14, E4);
    announce_castle(&mut osa);
    let now = Duration::ZERO;
    assert_eq!(osa.outgoing(now), [b"BOARD OFF\r"]);
    osa.receive(b">\x17", now);
    assert_eq!(osa.outgoing(now), [b"MOVE O-O\r"]);
}

#[test]
fn older_saiteks_translate_uci_castling_and_leave_other_pieces_alone() {
    let now = Duration::ZERO;
    for (piece, command) in [('k', "MOVE O-O-O\r"), ('r', "MOVE E8-C8\r")] {
        let mut rows = diagram('-');
        rows.replace_range(8..9, &piece.to_string());
        let mut osa = connected_board(OSA_14, rows.as_bytes());
        let mut codes = [PieceCode::Empty; 64];
        codes[4] = PieceCode::from_fen_char(piece).expect("a king or rook");
        osa.engine_move("e8c8", &codes, false);
        assert_eq!(osa.outgoing(now), [b"BOARD OFF\r"]);
        osa.receive(b">\x17", now);
        assert_eq!(osa.outgoing(now), [command.as_bytes()]);
    }
}

#[test]
fn a_takeback_instead_of_castling_resynchronises_the_renaissance() {
    let mut osa = connected_board(RENAISSANCE, E4);
    announce_castle(&mut osa);
    osa.receive(b" Takeback\x17", Duration::ZERO);
    assert_eq!(osa.outgoing(BOARD_SETTLE), [b"BOARD ON\r"]);
}

#[test]
fn both_sides_can_castle_in_succession() {
    let now = Duration::ZERO;
    for (castle, rook, king_dest, rook_dest) in [("O-O", 7, 6, 5), ("O-O-O", 0, 2, 3)] {
        let mut osa = idle_board();
        let mut codes = [PieceCode::Empty; 64];
        codes[4] = PieceCode::BlackKing;
        codes[rook] = PieceCode::BlackRook;
        codes[60] = PieceCode::WhiteKing;
        codes[56 + rook] = PieceCode::WhiteRook;
        osa.position = Some(codes);
        for (base, prefix) in [(56, "9. "), (0, "                       ")] {
            codes.swap(base + 4, base + king_dest);
            codes.swap(base + rook, base + rook_dest);
            let line = format!("{prefix}{castle}   00:07\r\n");
            assert_eq!(osa.receive(line.as_bytes(), now), [Reading::Pieces(codes)]);
            assert!(osa.receive(line.as_bytes(), now).is_empty());
            assert!(osa.outgoing(now).is_empty());
        }
    }
}

#[test]
fn en_passant_and_promotion_change_all_affected_squares() {
    use PieceCode::*;
    for (line, from, pawn, victim, taken, to, result) in [
        ("4. e5xd6ep", 28, WhitePawn, 27, BlackPawn, 19, WhitePawn),
        ("d4xe3ep", 35, BlackPawn, 36, WhitePawn, 44, BlackPawn),
        ("8. e7-e8/Q++", 12, WhitePawn, 4, Empty, 4, WhiteQueen),
        ("b2xa1/N+", 49, BlackPawn, 56, WhiteRook, 56, BlackKnight),
    ] {
        let mut codes = [Empty; 64];
        codes[from] = pawn;
        codes[victim] = taken;
        let mut osa = idle_board();
        osa.position = Some(codes);
        codes[from] = Empty;
        codes[victim] = Empty;
        codes[to] = result;
        let now = Duration::ZERO;
        assert_eq!(
            osa.receive(format!("{line}\r").as_bytes(), now),
            [Reading::Pieces(codes)],
            "{line}"
        );
        assert!(osa.outgoing(now).is_empty());
    }
}

#[test]
fn inconsistent_moves_request_the_full_position() {
    for line in [
        "O-O",
        "1. e5xd6ep",
        "1. e5xd6",
        "1. e5xf6",
        "1. e5-f6",
        "1. e5-e6/Q",
        "1. Qe5-e6",
        "1. a2-a4",
    ] {
        let mut osa = idle_board();
        let mut codes = [PieceCode::Empty; 64];
        codes[28] = PieceCode::WhitePawn; // e5
        codes[21] = PieceCode::WhiteKnight; // f6
        osa.position = Some(codes);
        let now = Duration::ZERO;
        assert!(osa.receive(format!("{line}\r").as_bytes(), now).is_empty());
        assert_eq!(osa.outgoing(now), [POSITION], "{line}");
    }
}

#[test]
fn a_move_between_the_last_row_and_prompt_is_included_in_the_poll() {
    let mut osa = idle_board();
    let mut codes = [PieceCode::Empty; 64];
    codes[0] = PieceCode::BlackRook;
    osa.position = Some(codes);
    assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
    let rows = diagram('r').replace(">\x17", "    Ra8-d8   00:20\r\n");
    assert!(osa.receive(rows.as_bytes(), IDLE_POLL).is_empty());
    codes.swap(0, 3);
    assert_eq!(osa.receive(b">\x17", IDLE_POLL), [Reading::Pieces(codes)]);
    assert!(osa.outgoing(IDLE_POLL).is_empty());
}

#[test]
fn a_corrupted_position_is_retried_after_the_prompt_without_reconnecting() {
    let mut osa = idle_board();
    assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
    osa.receive(b"\x87\r\n???\r\n", IDLE_POLL);
    assert!(osa.outgoing(IDLE_POLL).is_empty());
    osa.receive(b">\x17", IDLE_POLL);
    assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
    assert!(osa.receive(diagram('-').as_bytes(), IDLE_POLL).is_empty());
    assert_eq!(osa.failure(IDLE_POLL + TIMEOUT), None);
}

#[test]
fn a_draw_follows_a_player_move_but_does_not_survive_a_reset() {
    let now = Duration::ZERO;
    let mut osa = idle_board();
    let mut codes = [PieceCode::Empty; 64];
    codes[28] = PieceCode::BlackKing;
    osa.position = Some(codes);
    codes.swap(28, 29);
    assert_eq!(
        osa.receive(b"  Ke5-f5   00:10\r\n 1/2-1/2\r\n", now),
        [Reading::Pieces(codes), Reading::Draw]
    );
    let now = now + IDLE_POLL;
    assert_eq!(osa.outgoing(now), [POSITION]);
    assert!(osa.receive(b" .5-.5\r\nNew Game\r\n", now).is_empty());
    assert!(osa.receive(diagram('-').as_bytes(), now).is_empty());
    assert!(osa.outgoing(now).is_empty());
    let now = now + BOARD_SETTLE;
    for command in ["ANALYSIS\r", "BOARD ON\r", "POSITION\r"] {
        assert_eq!(osa.outgoing(now), [command.as_bytes()]);
        if command != "POSITION\r" {
            assert!(osa.receive(b">\x17", now).is_empty());
        }
    }
    assert_eq!(
        osa.receive(diagram('-').as_bytes(), now),
        [Reading::Pieces([PieceCode::Empty; 64])]
    );
}

#[test]
fn idle_poll_waits_for_the_black_move_already_on_the_wire() {
    let mut osa = connected_board(
        b"- Saitek OSA (1200 baud), Version 1.5 -\r\n>\x17",
        b"r - - - k - - r\r\np p - n - p p p\r\n- - - - p n - -\r\nq - - - - - - -\r\n\
          - b - P - - - -\r\nP - N - - N - -\r\n- P - B - P P P\r\nR - - Q K - - R\r\n>\x17",
    );
    // At 1,200 baud the FTDI delivers the blank White column in pairs.
    let start = IDLE_POLL.saturating_sub(Duration::from_millis(81));
    for offset in [0, 16, 32, 49, 65, 81] {
        let now = start + Duration::from_millis(offset);
        assert!(osa.receive(b"  ", now).is_empty());
        assert!(osa.outgoing(now).is_empty());
    }
    let end = IDLE_POLL + Duration::from_millis(400);
    let readings = osa.receive(b"                                Bb4xc3   00:12\r\n", end);
    let [Reading::Pieces(codes)] = readings.as_slice() else {
        panic!("one board update per capture");
    };
    assert_eq!(
        crate::testing::placement(codes),
        "r3k2r/pp1n1ppp/4pn2/q7/3P4/P1b2N2/1P1B1PPP/R2QK2R"
    );
    assert!(osa.receive(b" Bb4xc3   00:12\r\n", end).is_empty());
    assert_eq!(osa.failure(end + TIMEOUT), None);
    osa.engine_move("d2c3", codes, false);
    assert_eq!(osa.outgoing(end + TIMEOUT), [b"BOARD OFF\r"]);
    osa.receive(b">\x17", end + TIMEOUT);
    assert_eq!(osa.outgoing(end + TIMEOUT), [b"MOVE D2-C3\r"]);
}

#[test]
fn a_move_that_reaches_usb_just_after_the_poll_allows_one_read_retry() {
    let retry = IDLE_POLL + TIMEOUT;
    for cable_present in [true, false] {
        let mut osa = connected_board(RENAISSANCE, E4);
        assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
        let now = IDLE_POLL + Duration::from_millis(16);
        assert!(osa.receive(b" e7-e5   00:12\r\n", now).is_empty());
        assert!(osa.outgoing(now).is_empty());
        assert_eq!(osa.failure(retry), None);
        assert_eq!(osa.outgoing(retry), [POSITION]);
        if cable_present {
            assert_eq!(osa.receive(E4, retry), [Reading::Pieces(after_e5())]);
            assert!(osa.receive(b" e7-e5\r\n", retry).is_empty());
            assert_eq!(osa.failure(retry + TIMEOUT), None);
        } else {
            assert!(osa.failure(retry + TIMEOUT).is_some());
        }
        assert!(osa.outgoing(retry + TIMEOUT).is_empty());
    }
}

#[test]
fn a_truncated_move_cannot_hide_a_disconnected_board() {
    let mut osa = connected_board(RENAISSANCE, E4);
    assert!(osa.receive(b"     e7-", IDLE_POLL).is_empty());
    assert!(osa.outgoing(IDLE_POLL).is_empty());
    assert_eq!(osa.outgoing(IDLE_POLL + TIMEOUT), [POSITION]);
    assert!(osa.failure(IDLE_POLL + TIMEOUT * 2).is_some());
}

#[test]
fn idle_poll_detects_a_disconnected_din_cable_without_repeating_snapshots() {
    let mut osa = idle_board();
    assert!(osa.outgoing(Duration::ZERO).is_empty());
    assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
    assert!(osa.receive(diagram('-').as_bytes(), IDLE_POLL).is_empty());
    assert_eq!(osa.outgoing(IDLE_POLL * 2), [POSITION]);
    assert_eq!(
        osa.failure(IDLE_POLL * 2 + TIMEOUT),
        Some("OSA response timed out")
    );
}

#[test]
fn a_changed_position_supersedes_a_reply_during_a_poll() {
    let mut osa = idle_board();
    let before = [PieceCode::Empty; 64];
    assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
    osa.engine_move("e2e4", &before, false);
    let readings = osa.receive(diagram('r').as_bytes(), IDLE_POLL);
    assert!(matches!(readings.as_slice(),[Reading::Pieces(p)] if p[0]==PieceCode::BlackRook));
    assert!(osa.outgoing(IDLE_POLL).is_empty());
    osa.engine_move("e2e4", &before, false);
    assert!(osa.outgoing(IDLE_POLL).is_empty());
}

#[test]
fn a_reset_during_board_off_restores_the_board_and_cancels_the_move() {
    let now = Duration::ZERO;
    let mut osa = idle_board();
    osa.engine_move("e2e4", &[PieceCode::Empty; 64], false);
    assert_eq!(osa.outgoing(now), [b"BOARD OFF\r"]);
    osa.receive(b"New Game\r\n>\x17", now);
    assert!(osa.outgoing(now).is_empty());
    let now = now + BOARD_SETTLE;
    assert_eq!(osa.outgoing(now), [b"ANALYSIS\r"]);
    osa.receive(b">\x17", now);
    assert_eq!(osa.outgoing(now), [b"BOARD ON\r"]);
    osa.receive(b">\x17", now);
    assert_eq!(osa.outgoing(now), [POSITION]);
}
