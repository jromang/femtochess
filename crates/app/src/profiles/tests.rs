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
        book_play: BookPlay::default(),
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

#[test]
fn the_book_choices_survive_the_profile_file() {
    let mut entries = profiles();
    entries[0].book_play = BookPlay {
        selection: femtochess_core::books::Selection::Highest,
        minimum: 20.try_into().expect("a percentage"),
        moves: std::num::NonZeroU8::new(6),
    };
    let text = encode(&entries).expect("a profile file");
    assert_eq!(read(&text), (entries, Vec::new()));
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
    assert!(matches!(&problems[..], [Problem::Entry { key, .. }] if key == "[1]"));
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

/// Each value that the device does not take is a cause of its own.
#[test]
fn a_profile_that_is_not_valid_says_why() {
    let list: Vec<Value> = serde_json::from_str(RELEASED).expect("a list");
    let cause = |key: &str, value: Value| {
        let mut entry = list[1].clone();
        entry[key] = value;
        decode(entry, &profiles()[..1]).expect_err(key)
    };
    assert!(matches!(cause("name", "\n".into()), ProfileError::Name(_)));
    assert!(matches!(
        cause("clock", "5+x".into()),
        ProfileError::Clock(_)
    ));
    assert!(matches!(cause("tutor", "?".into()), ProfileError::Tutor(_)));
    assert!(matches!(cause("elo", 9.into()), ProfileError::Elo(9)));
    assert!(matches!(
        cause("bookFile", "../b".into()),
        ProfileError::File(_)
    ));
    let level = cause("level", 200.into());
    assert!(matches!(level, ProfileError::Level { level: 200, .. }));
    let twice = cause("name", profiles()[0].name.clone().into());
    assert!(matches!(twice, ProfileError::Twice(_)));
    let unreadable = cause("elo", "many".into());
    assert!(matches!(unreadable, ProfileError::Unreadable(_)));
}
