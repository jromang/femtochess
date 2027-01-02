use super::*;

const READ: &[u8] = b"$050010001B\r";
const HELD: &str = "$1A011B00010880808647FF007480B54004201D801C00744C0044";
const ROOK: &str = "$1A011B000108C0800077FF007780B84004201E801100884C0044";
const NOW: Duration = Duration::from_secs(1);

fn watching() -> Osa {
    let mut osa = connected_board(RENAISSANCE, E4);
    announce_castle(&mut osa);
    assert_eq!(osa.outgoing(Duration::ZERO).len(), 1);
    assert!(osa.receive(b">\x17", Duration::ZERO).is_empty());
    assert!(osa.outgoing(Duration::ZERO).is_empty());
    assert_eq!(osa.outgoing(NOW), [READ]);
    osa
}

fn reply(osa: &mut Osa, line: &str) {
    for chunk in format!("\r\n{line}\r\n>\x17").as_bytes().chunks(4) {
        assert!(osa.receive(chunk, NOW).is_empty());
    }
}

fn destination() -> Osa {
    let mut osa = watching();
    reply(&mut osa, HELD);
    assert_eq!(osa.outgoing(NOW), [READ]);
    reply(&mut osa, HELD);
    assert_eq!(osa.outgoing(NOW), [b"$0E001B00087680B7400420000000\r"]);
    osa
}

#[test]
fn the_board_keeps_control_after_the_destination_lights() {
    for status in [HELD, ROOK] {
        let mut osa = destination();
        reply(&mut osa, "");
        assert_eq!(osa.outgoing(NOW), [READ]);
        reply(&mut osa, status);
        assert!(osa.outgoing(NOW + TIMEOUT).is_empty());
        assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
    }
}

#[test]
fn a_late_destination_write_restores_native_rook_guidance() {
    let mut osa = destination();
    reply(&mut osa, "");
    assert_eq!(osa.outgoing(NOW), [READ]);
    reply(
        &mut osa,
        "$1A011B000108C0800077FF007680B740042000000000874C0044",
    );
    assert_eq!(osa.outgoing(NOW), [b"ANALYSIS\r"]);
    reply(&mut osa, "");
    assert!(matches!(
        osa.receive(b" O-O 00:01\r\n", NOW).as_slice(),
        [Reading::Pieces(_)]
    ));
}

#[test]
fn a_missing_destination_prompt_restores_the_lamps_and_checks_the_position() {
    let mut osa = destination();
    let later = NOW + TIMEOUT;
    assert_eq!(osa.failure(later), None);
    assert_eq!(osa.outgoing(later), [b"ANALYSIS\r"]);
    assert!(osa.receive(b">\x17", later).is_empty());
    assert_eq!(osa.outgoing(later), [POSITION]);
}

#[test]
fn a_quick_king_move_or_uncertain_read_leaves_the_lamps_alone() {
    for line in [
        ROOK,
        "$1A011B00010880000640FF006403A52004200D030C00854C0044",
        "$1A011B00010880808647FF00",
        "$1A011B00010880808647FF007480B54004201D801C00744C004Z",
        "",
    ] {
        let mut osa = watching();
        reply(&mut osa, HELD);
        assert_eq!(osa.outgoing(NOW), [READ]);
        reply(&mut osa, line);
        assert!(osa.outgoing(NOW + TIMEOUT).is_empty());
    }
}

#[test]
fn a_delayed_prompt_cannot_trigger_a_destination_write() {
    let mut osa = watching();
    reply(&mut osa, HELD);
    assert_eq!(osa.outgoing(NOW), [READ]);
    assert!(
        osa.receive(format!("{HELD}\r\n").as_bytes(), NOW)
            .is_empty()
    );
    let later = NOW + Duration::from_secs(3);
    assert!(osa.receive(b">\x17", later).is_empty());
    assert!(osa.outgoing(later).is_empty());
}

#[test]
fn a_partial_sensor_report_takes_priority_over_polling() {
    let mut osa = watching();
    reply(
        &mut osa,
        "$1A011B000108008000FFFF006900A940042000000000894C0044",
    );
    assert!(osa.receive(b"  O-", NOW).is_empty());
    assert!(osa.outgoing(NOW + NOW).is_empty());
    assert!(matches!(
        osa.receive(b"O 00:01\r\n", NOW + NOW).as_slice(),
        [Reading::Pieces(_)]
    ));
    assert!(osa.outgoing(NOW + TIMEOUT).is_empty());
}
