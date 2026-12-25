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
    let entries: Vec<Value> = serde_json::from_str(RELEASED).expect("JSON");
    let read: Vec<PlayingProfile> = entries.iter().filter_map(decode).collect();
    assert_eq!(read, profiles());
    let written: Vec<Value> = profiles().iter().map(encode).collect();
    assert_eq!(serde_json::to_string(&written).expect("JSON"), RELEASED);
}
