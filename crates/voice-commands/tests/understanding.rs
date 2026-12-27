//! What is understood of a phrase, in every language, with a network made by hand
//! (`femtochess_test_support::Speech`).

use femtochess_i18n::Language;
use femtochess_test_support::{Speech, position};
use femtochess_voice_commands::{
    Answer, Error, Meaning, Network, Order, Question, Recogniser, words,
};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Move};

/// Two knights that go to d2, a pawn that takes on d5 or goes on to e5, and both castles.
const MIDDLE: &str = "r3k2r/ppp2ppp/2n2n2/3p4/4P3/5N2/PPP2PPP/RN2K2R w KQkq - 0 1";
/// A pawn about to be a queen, that would check the king.
const END: &str = "k7/4P3/8/8/8/8/8/K7 w - - 0 1";

fn speech(language: Language) -> (Speech, Recogniser) {
    let speech = Speech::new(language.code(), words(language));
    let recogniser = Recogniser::open(language, &speech.network()[..]).expect("a network");
    (speech, recogniser)
}

fn uci(position: &Chess, uci: &str) -> Move {
    let uci: UciMove = uci.parse().expect("uci");
    uci.to_move(position).expect("legal")
}

/// All that `text` means in French, moves in UCI notation.
fn read(fen: &str, text: &str) -> Vec<String> {
    let position = position(fen);
    let (_, recogniser) = speech(Language::Fr);
    let meanings = recogniser.read(text, &Question::Turn(position, Order::ALL.to_vec()));
    let mut said: Vec<String> = meanings
        .iter()
        .map(|meaning| match meaning {
            Meaning::Move(m) => m.to_uci(shakmaty::CastlingMode::Standard).to_string(),
            Meaning::Order(order) => format!("{order:?}"),
        })
        .collect();
    said.sort();
    said
}

#[test]
fn a_move_is_said_in_many_ways() {
    for text in ["e5", "pion e5", "Echo 5", "echo cinq"] {
        assert_eq!(read(MIDDLE, text), ["e4e5"], "{text}");
    }
    for text in [
        "d5",
        "pion prend d5",
        "pion d5",
        "e prend d5",
        "Echo prend Delta 5",
    ] {
        assert_eq!(read(MIDDLE, text), ["e4d5"], "{text}");
    }
    assert_eq!(read(MIDDLE, "petit roque"), ["e1g1"]);
    assert_eq!(read(MIDDLE, "cavalier g8"), [""; 0], "not legal");
    // Its letters may be mixed with the radio words of another square, never in one move.
    assert_eq!(read(MIDDLE, "roi Echo 2"), ["e1e2"]);
}

#[test]
fn two_pieces_that_go_to_a_square_are_told_apart() {
    assert_eq!(read(MIDDLE, "cavalier d2"), ["b1d2", "f3d2"]);
    assert_eq!(read(MIDDLE, "cavalier b d2"), ["b1d2"]);
    assert_eq!(read(MIDDLE, "cavalier 3 d2"), ["f3d2"]);
    assert_eq!(read(MIDDLE, "cavalier Foxtrot Delta 2"), ["f3d2"]);
    // Where it comes from is only said when it is needed.
    assert_eq!(read(MIDDLE, "cavalier f g5"), [""; 0]);
}

#[test]
fn promotions_and_checks() {
    assert_eq!(read(END, "e8"), ["e7e8q"], "a queen when nothing is said");
    assert_eq!(read(END, "e8 dame échec"), ["e7e8q"]);
    assert_eq!(read(END, "e8, promotion en tour"), ["e7e8r"]);
    assert_eq!(read(END, "pion Echo 8 cavalier"), ["e7e8n"]);
    assert_eq!(read(END, "e8 cavalier échec"), [""; 0], "it gives none");
}

#[test]
fn orders_have_short_and_long_ways() {
    for text in ["indice", "donne-moi un indice"] {
        assert_eq!(read(MIDDLE, text), ["Hint"], "{text}");
    }
    assert_eq!(read(MIDDLE, "Où est la dame ?"), ["WhereIsTheQueen"]);
    let (_, recogniser) = speech(Language::Fr);
    let asked = &Question::Orders(vec![Order::Yes, Order::No]);
    assert_eq!(recogniser.read("oui", asked), [Meaning::Order(Order::Yes)]);
    assert_eq!(recogniser.read("indice", asked), []);
}

/// The lines of every language are the phrases that this crate builds.
#[test]
fn every_language_says_its_moves() {
    let position = position(MIDDLE);
    let said = [
        (
            Language::En,
            "knight foxtrot delta 2",
            "castles queenside",
            "bishop",
        ),
        (
            Language::Fr,
            "cavalier foxtrot delta 2",
            "grand roque",
            "fou",
        ),
        (
            Language::De,
            "springer foxtrot delta 2",
            "lange rochade",
            "läufer",
        ),
        (
            Language::Nl,
            "paard foxtrot delta 2",
            "lange rokade",
            "loper",
        ),
        (
            Language::Es,
            "caballo foxtrot delta 2",
            "enroque largo",
            "alfil",
        ),
        (
            Language::It,
            "cavallo foxtrot delta 2",
            "arrocco lungo",
            "alfiere",
        ),
    ];
    assert_eq!(said.map(|(language, ..)| language), Language::ALL);
    let long = "r3k2r/ppp2ppp/2n2n2/3p4/4P3/5N2/PPP2PPP/R3K2R w KQkq - 0 1";
    let long = femtochess_test_support::position(long);
    for (language, knight, castles, bishop) in said {
        let (speech, recogniser) = speech(language);
        let hear = |position: &Chess, text: &str| {
            let sound = speech.say(text.split(' '));
            recogniser.understand(
                &sound,
                &Question::Turn(position.clone(), Order::ALL.to_vec()),
            )
        };
        let Answer::Heard(heard) = hear(&position, knight) else {
            panic!("{language:?}: {knight}");
        };
        assert_eq!(heard.meaning, Meaning::Move(uci(&position, "f3d2")));
        assert!(heard.words.ends_with(" Foxtrot Delta 2"), "{}", heard.words);
        let Answer::Heard(heard) = hear(&long, castles) else {
            panic!("{language:?}: {castles}");
        };
        assert_eq!(heard.meaning, Meaning::Move(uci(&long, "e1c1")));
        assert_eq!(hear(&position, bishop), Answer::Missed, "a piece alone");
    }
}

#[test]
fn the_same_phrase_for_two_moves_is_asked_about() {
    let position = position(MIDDLE);
    let (speech, recogniser) = speech(Language::Fr);
    let sound = speech.say(["cavalier", "d", "2"]);
    let Answer::Unsure(two) =
        recogniser.understand(&sound, &Question::Turn(position.clone(), Vec::new()))
    else {
        panic!("not asked");
    };
    let [b, f] = ["b1d2", "f3d2"].map(|m| uci(&position, m));
    assert!(two == [b, f] || two == [f, b], "{two:?}");
    // The file is then enough, in both ways, or "no".
    let question = &Question::Which(position, two);
    for (said, meaning) in [
        ("bravo", Meaning::Move(b)),
        ("f", Meaning::Move(f)),
        ("non", Meaning::Order(Order::No)),
    ] {
        let Answer::Heard(heard) = recogniser.understand(&speech.say([said]), question) else {
            panic!("{said}");
        };
        assert_eq!(heard.meaning, meaning, "{said}");
    }
}

#[test]
fn silence_is_not_a_phrase() {
    let (_, recogniser) = speech(Language::En);
    let question = &Question::Orders(Order::ALL.to_vec());
    for sound in [Vec::new(), vec![0.0; 16_000]] {
        assert_eq!(recogniser.understand(&sound, question), Answer::Missed);
    }
}

#[test]
fn a_file_that_is_not_a_network_is_refused() {
    let file = Speech::new("fr", words(Language::Fr)).network();
    let read = |file: &[u8]| Network::read(file).map(|_| ());
    assert!(read(&file).is_ok());
    assert!(matches!(read(b"RIFF1234"), Err(Error::Format)));
    assert!(matches!(read(&file[..file.len() - 1]), Err(Error::Data(_))));
    assert!(matches!(
        read(&[&file[..], &[0]].concat()),
        Err(Error::Format)
    ));
    let network = Recogniser::open(Language::En, &file[..]);
    assert!(matches!(network, Err(Error::Language(code)) if code == "fr"));
    let few = Speech::new("fr", ["roi".to_string()]).network();
    assert!(matches!(
        Recogniser::open(Language::Fr, &few[..]),
        Err(Error::Word(_))
    ));
}
