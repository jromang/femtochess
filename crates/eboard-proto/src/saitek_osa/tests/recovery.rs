use super::*;

#[test]
fn a_partial_move_holds_off_both_display_commands() {
    for (mut osa, at) in [
        (confirmed_move(), SOURCE_LIGHT),
        (guiding(), SOURCE_LIGHT + SHOW_MOVE),
    ] {
        assert!(osa.receive(b"  2. d2", at).is_empty());
        assert!(osa.outgoing(at).is_empty());
        let end = at + Duration::from_millis(150);
        assert_eq!(osa.receive(b"-d4    00:01  \x17", end), [after_d4()]);
        assert!(osa.outgoing(end).is_empty());
        assert_eq!(osa.failure(end + TIMEOUT), None);
        assert_eq!(osa.outgoing(end + IDLE_POLL), [POSITION]);
    }
}

#[test]
fn a_move_can_interrupt_guidance_without_a_prompt() {
    for report in [
        b"  2. d2-d4\x17".as_slice(),
        b"  2.       2. d2-d4   00:02  \x17",
    ] {
        for (mut osa, at, command) in [
            (confirmed_move(), SOURCE_LIGHT, "-\r"),
            (guiding(), SOURCE_LIGHT + SHOW_MOVE, "ANALYSIS\r"),
        ] {
            assert_eq!(osa.outgoing(at), [command.as_bytes()]);
            assert!(osa.receive(report, at).is_empty());
            assert!(osa.outgoing(at).is_empty());
            let check = at + TIMEOUT;
            assert_eq!(osa.failure(check), None);
            assert_eq!(osa.outgoing(check), [POSITION]);
            let d4 = b"r n b q k b n r\r\np p p p - p p p\r\n- - - - - - - -\r\n- - - - p - - -\r\n\
                       - - - P P - - -\r\n- - - - - - - -\r\nP P P - - P P P\r\nR N B Q K B N R\r\n>\x17";
            assert_eq!(osa.receive(d4, check), [after_d4()]);
            assert!(osa.outgoing(check).is_empty());
        }
    }
}

#[test]
fn takeback_abandons_a_partial_poll_and_waits_for_the_last_repeat() {
    let mut osa = connected_board(RENAISSANCE, E4);
    assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
    let first = IDLE_POLL + TIMEOUT.saturating_sub(Duration::from_millis(100));
    osa.receive(b"r n b q k b n r\r\n Takeback\r\n", first);
    assert!(osa.outgoing(first).is_empty());
    let last = first + Duration::from_millis(200);
    assert_eq!(osa.failure(last), None);
    osa.receive(b" T TTTTTTTTakeback\r\n>\x17", last);
    assert!(osa.outgoing(first + BOARD_SETTLE).is_empty());
    let settled = last + BOARD_SETTLE;
    for command in ["BOARD ON\r", "ANALYSIS\r"] {
        assert_eq!(osa.outgoing(settled), [command.as_bytes()]);
        osa.receive(b">\x17", settled);
    }
    assert_eq!(osa.outgoing(settled), [POSITION]);
    assert_eq!(osa.receive(E4, settled), [Reading::Pieces(after_e4())]);
    assert!(osa.outgoing(settled).is_empty());
}

fn refused(osa: &mut Osa) {
    let now = Duration::ZERO;
    for command in ["BOARD OFF\r", "MOVE E7-E5\r", "BOARD ON\r", "ANALYSIS\r"] {
        assert_eq!(osa.outgoing(now), [command.as_bytes()]);
        if command.starts_with("MOVE") {
            assert!(matches!(
                osa.receive(b"???\r\n", now).as_slice(),
                [Reading::Note(_)]
            ));
        }
        osa.receive(b">\x17", now);
    }
    assert_eq!(osa.outgoing(now), [POSITION]);
}

fn refused_reply() -> Osa {
    let mut osa = connected_board(RENAISSANCE, E4);
    osa.engine_move("e7e5", &after_e4(), false);
    refused(&mut osa);
    osa
}

#[test]
fn a_refused_move_gets_one_more_attempt_after_a_matching_diagram() {
    let mut osa = refused_reply();
    let now = Duration::ZERO;
    assert!(osa.receive(E4, now).is_empty());
    let mut updates = Vec::new();
    for cmd in ["BOARD OFF\r", "MOVE E7-E5\r", "BOARD ON\r", "ANALYSIS\r"] {
        assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
        if cmd.starts_with("MOVE") {
            updates.extend(osa.receive(b" e7-e5\r\n", now));
        }
        updates.extend(osa.receive(b">\x17", now));
    }
    assert_eq!(updates, [Reading::Pieces(after_e5())]);
    assert_eq!(osa.outgoing(SOURCE_LIGHT), [b"-\r"]);
}

#[test]
fn a_second_refusal_leaves_the_sensors_ready_for_a_manual_move() {
    let mut osa = refused_reply();
    let now = Duration::ZERO;
    osa.receive(E4, now);
    refused(&mut osa);
    osa.receive(E4, now);
    assert!(osa.outgoing(now).is_empty());
    assert_eq!(osa.failure(TIMEOUT), None);
    assert_eq!(
        osa.receive(b" e7-e5\r\n", TIMEOUT),
        [Reading::Pieces(after_e5())]
    );
}

#[test]
fn a_changed_diagram_or_a_move_in_flight_cancels_the_retry() {
    let now = Duration::ZERO;
    let mut osa = refused_reply();
    assert_eq!(
        osa.receive(START, now),
        [Reading::Pieces(crate::certabo::start_position())]
    );
    assert!(osa.outgoing(now).is_empty());

    let mut osa = refused_reply();
    osa.receive(b" e7-e5\r\n", now);
    assert_eq!(osa.receive(E4, now), [Reading::Pieces(after_e5())]);
    assert!(osa.outgoing(now).is_empty());
    assert_eq!(osa.receive(b" 2. d2-d4\x17", now), [after_d4()]);
    assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
}

#[test]
fn a_refusal_without_a_prompt_restores_sensors_before_checking_the_position() {
    let mut osa = connected_board(RENAISSANCE, E4);
    osa.engine_move("e7e5", &after_e4(), false);
    let now = Duration::ZERO;
    assert_eq!(osa.outgoing(now), [b"BOARD OFF\r"]);
    osa.receive(b">\x17", now);
    assert_eq!(osa.outgoing(now), [b"MOVE E7-E5\r"]);
    osa.receive(b"???\r\n", now);
    assert!(osa.outgoing(now).is_empty());
    assert_eq!(osa.failure(TIMEOUT), None);
    for cmd in ["BOARD ON\r", "ANALYSIS\r"] {
        assert_eq!(osa.outgoing(TIMEOUT), [cmd.as_bytes()]);
        osa.receive(b">\x17", TIMEOUT);
    }
    assert_eq!(osa.outgoing(TIMEOUT), [POSITION]);
    assert!(osa.failure(TIMEOUT * 2).is_some());
}

#[test]
fn a_draw_or_takeback_cancels_a_refused_move() {
    let now = Duration::ZERO;
    let mut osa = refused_reply();
    osa.receive(b" .5-.5\r\n", now);
    assert_eq!(osa.receive(E4, now), [Reading::Draw]);
    assert!(osa.outgoing(now).is_empty());

    let mut osa = refused_reply();
    osa.receive(b"Takeback\r\n", now);
    for cmd in ["BOARD ON\r", "ANALYSIS\r"] {
        assert_eq!(osa.outgoing(BOARD_SETTLE), [cmd.as_bytes()]);
        osa.receive(b">\x17", BOARD_SETTLE);
    }
    assert_eq!(osa.outgoing(BOARD_SETTLE), [POSITION]);
    assert_eq!(osa.receive(E4, BOARD_SETTLE), [Reading::Pieces(after_e4())]);
    assert!(osa.outgoing(BOARD_SETTLE).is_empty());
}

#[test]
fn retrying_the_opening_preserves_the_sensor_flip() {
    let now = Duration::ZERO;
    let mut osa = connected_board(RENAISSANCE, START);
    for cmd in ["GAME\r", "NEW\r", "ANALYSIS\r", "BOARD ON\r"] {
        assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
        osa.receive(b">\x17", now);
    }
    assert_eq!(osa.outgoing(now), [POSITION]);
    osa.receive(START, now);
    osa.engine_move("e2e4", &crate::certabo::start_position(), true);
    for cmd in [
        "NEW\r",
        "BOARD OFF\r",
        "PLAY\r",
        "ANALYSIS\r",
        "MOVE E2-E4\r",
        "BOARD ON\r",
        "ANALYSIS\r",
    ] {
        assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
        if cmd.starts_with("MOVE") {
            osa.receive(b"???\r\n", now);
        }
        osa.receive(b">\x17", now);
    }
    assert_eq!(osa.outgoing(now), [POSITION]);
    osa.receive(START, now);
    assert_eq!(osa.outgoing(now), [b"BOARD OFF\r"]);
    osa.receive(b">\x17", now);
    assert_eq!(osa.outgoing(now), [b"MOVE E2-E4\r"]);
}
