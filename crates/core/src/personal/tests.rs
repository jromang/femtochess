use std::collections::BTreeMap;

use super::*;

/// A record of a second version, with every kind of value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Sample {
    count: u32,
    #[serde(with = "by_name")]
    side: Color,
    list: Vec<u8>,
    files: BTreeMap<String, Entry>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Entry {
    lines: u32,
    known: u32,
}

impl Default for Sample {
    fn default() -> Sample {
        Sample {
            count: 7,
            side: Color::White,
            list: Vec::new(),
            files: BTreeMap::new(),
        }
    }
}

impl Record for Sample {
    const VERSION: i64 = 2;
}

fn keys(problems: &[Problem]) -> Vec<&str> {
    problems
        .iter()
        .map(|p| match p {
            Problem::Value { key, .. } => key.as_str(),
            _ => "",
        })
        .collect()
}

#[test]
fn a_version_is_written_and_an_unknown_one_is_not_read() {
    let sample = Sample {
        count: 3,
        ..Sample::default()
    };
    let text = sample.to_text();
    assert!(text.contains("version = 2\n"), "{text}");
    assert_eq!(Sample::from_text(&text), (sample.clone(), Vec::new()));
    // The first version said nothing of it.
    let (read, problems) = Sample::from_text("count = 3");
    assert_eq!((read, problems.len()), (sample, 0));
    let (read, problems) = Sample::from_text("version = 3\ncount = 3");
    assert_eq!(read, Sample::default());
    assert_eq!(problems, [Problem::Newer { version: 3 }]);
    for odd in ["version = 'x'\ncount = 3", "version = 0\ncount = 3"] {
        let (read, problems) = Sample::from_text(odd);
        assert_eq!(read.count, 3);
        assert_eq!(keys(&problems), ["version"]);
    }
}

/// A wrong value costs itself, however deep it is.
#[test]
fn what_is_valid_is_read() {
    let text = "count = -1\nside = 'black'\nlist = [1, 300, 2, 'x']\nother = 1\n\
                [files.'a.pgn']\nlines = 3\nknown = 'two'\n[files.'b.pgn']\nlines = 4\n";
    let (read, problems) = Sample::from_text(text);
    let entry = |lines| Entry { lines, known: 0 };
    let expected = Sample {
        count: 7,
        side: Color::Black,
        list: vec![1, 2],
        files: BTreeMap::from([("a.pgn".into(), entry(3)), ("b.pgn".into(), entry(4))]),
    };
    assert_eq!(read, expected);
    assert_eq!(
        keys(&problems),
        ["count", "files.a.pgn.known", "list", "list"]
    );
    assert!(problems.iter().all(Problem::loses));
}

/// A file cut in the middle of a line, or with a sector of something else.
#[test]
fn the_lines_that_are_toml_are_read() {
    let (read, problems) = Sample::from_text("count = 3\nside = 'bl");
    assert_eq!((read.count, read.side), (3, Color::White));
    assert!(matches!(problems[..], [Problem::Line { line: 2, .. }]));
    let noise = "\u{1}\u{2} = [\n".repeat(200);
    let (read, problems) = Sample::from_text(&noise);
    assert_eq!(read, Sample::default());
    assert!(problems.len() <= MOST_LINES + 1, "an end");
    assert_eq!(text(b"a\xffb").1, Some(Problem::NotText));
}
