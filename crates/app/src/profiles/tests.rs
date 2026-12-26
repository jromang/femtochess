use super::*;

/// The profiles as 0.2.7 and the releases after it wrote them.
const RELEASED: &str = include_str!("released-0.2.7.json");

fn profiles() -> Vec<PlayingProfile> {
    let club = PlayingProfile {
        name: "Club [B90] é".into(),
        opponent: Opponent::HumanLike,
        color: ColorChoice::Black,
        elo: 1650,
        vintage: "turochamp".into(),
        level: 1,
        module: "auto".into(),
        cadence: Cadence::parse("5+3").expect("a time control"),
        voice: None,
        book: Some("h-varied.bin".into()),
        tutor: TutorLevel::Mistakes,
    };
    let vintage = PlayingProfile {
        name: "Mephisto".into(),
        opponent: Opponent::Vintage,
        color: ColorChoice::Random,
        vintage: "mm4".into(),
        level: 2,
        module: "hg170".into(),
        voice: Some("fr-siwis".into()),
        book: None,
        tutor: TutorLevel::Off,
        ..club.clone()
    };
    vec![club, vintage]
}

#[test]
fn the_releases_file_is_read_and_written_the_same() {
    assert_eq!(read(RELEASED), (profiles(), Vec::new()));
    assert_eq!(encode(&profiles()).expect("JSON"), RELEASED);
}

/// Brackets are characters as others in a name: a full list of them is read back.
#[test]
fn names_may_hold_brackets() {
    let full: Vec<PlayingProfile> = (0..MAX_PROFILES)
        .map(|i| PlayingProfile {
            name: format!("[{{\"{i}\\"),
            ..profiles().remove(0)
        })
        .collect();
    let text = encode(&full).expect("JSON");
    assert_eq!(read(&text), (full, Vec::new()));
}

/// A profile that is not valid costs itself; what is no list costs nothing but time.
#[test]
fn what_is_valid_is_read() {
    let damaged = RELEASED.replace(
        "\"elo\":1650,\"engine\":\"Vintage\"",
        "\"elo\":9,\"engine\":\"Vintage\"",
    );
    let (kept, problems) = read(&damaged);
    assert_eq!(kept, profiles()[..1]);
    assert!(matches!(&problems[..], [Problem::Value { key, .. }] if key == "[1]"));
    let twice = RELEASED.replace("Mephisto", "Club [B90] é");
    assert_eq!(read(&twice).0.len(), 1);
    let (kept, problems) = read("{\"version\":2,\"profiles\":[{}]}");
    assert!(kept.is_empty());
    assert_eq!(problems, [Problem::Newer { version: 2 }]);
    let deep = "[".repeat(MAX_BYTES);
    let long = " ".repeat(MAX_BYTES + 1);
    for odd in ["", "bad", "1", &RELEASED[..40], &deep, &long] {
        let (kept, problems) = read(odd);
        assert!(kept.is_empty());
        assert!(matches!(problems[..], [Problem::Unread { .. }]), "{odd}");
    }
}
