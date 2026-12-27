//! The files of the games saved on the card, `games/…pgn`: named after the local date and time
//! (the player's time zone) when the board knows them, else numbered by a counter kept in the
//! store (the NVS on a board), so that a board whose clock lost its time does not give the same
//! name to the games of two boots (#160). A name already on the card is never reused.
//!
//! The same files listed and read back for the games' screens (#91, [`answer`]), with the PGN
//! files copied there.

use std::cmp::Reverse;
use std::io::{BufRead, BufReader, SeekFrom};
use std::sync::Arc;

use femtochess_core::record::{Record, next_game};
use femtochess_platform::{DateTime, Files, Store};
use femtochess_storage::Storage as _;
use femtochess_ui_model::{Entry, GamesNews, GamesRequest};
use log::warn;

/// The folder of the games, on the card.
pub(crate) const DIR: &str = "games";
/// The store's key of the next game's number.
pub(crate) const COUNTER: &str = "games.next";
/// PGN's date when it is not known.
pub(crate) const UNKNOWN_DATE: &str = "????.??.??";

/// The path of a new game's file: `games/2026-12-16-101500.pgn` when the date is known,
/// `games/game-0001.pgn` (the store's counter) when it is not; a name taken on the card is
/// followed by `-2`, `-3`… (dated) or the next number (numbered).
pub(crate) fn new_path(
    date: Option<&DateTime>,
    store: &mut dyn Store,
    taken: impl Fn(&str) -> bool,
) -> String {
    match date {
        Some(date) => {
            let stem = format!("{DIR}/{}", date.stamp());
            let mut path = format!("{stem}.pgn");
            let mut n = 2;
            while taken(&path) {
                path = format!("{stem}-{n}.pgn");
                n += 1;
            }
            path
        }
        None => {
            // A counter that does not read starts again: the names taken are passed over.
            let mut number = store
                .get(COUNTER)
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .and_then(|text| text.trim().parse::<u32>().ok())
                .unwrap_or(1)
                .max(1);
            let numbered = |n: u32| format!("{DIR}/game-{n:04}.pgn");
            while taken(&numbered(number)) {
                number = number.saturating_add(1);
            }
            let next = number.saturating_add(1).to_string();
            if let Err(e) = store.set(COUNTER, next.as_bytes()) {
                warn!("the games' counter not kept: {e}");
            }
            numbered(number)
        }
    }
}

/// Where a file the board saved stands among them: the dated ones by date, before the numbered
/// ones, by number (as [`new_path`] names them); none for another file.
fn saved(name: &str) -> Option<(bool, String, u32)> {
    let stem = name.strip_suffix(".pgn")?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some(number) = stem.strip_prefix("game-").filter(|n| digits(n)) {
        return Some((false, String::new(), number.parse().ok()?));
    }
    let parts: Vec<&str> = stem.split('-').collect();
    let lengths: Vec<usize> = parts.iter().map(|p| p.len()).collect();
    if !parts.iter().all(|p| digits(p)) || lengths.get(..4) != Some(&[4, 2, 2, 6]) {
        return None;
    }
    let again = match parts.get(4..)? {
        [] => 1,
        [n] => n.parse().ok()?,
        _ => return None,
    };
    Some((true, parts[..4].concat(), again))
}

/// The games' folder in two: the files the board saved, the newest first, and the other PGN
/// files, by name (not the hidden ones that a Mac leaves beside its copies).
fn sorted(names: Vec<String>) -> (Vec<String>, Vec<String>) {
    let mut played = Vec::new();
    let mut others = Vec::new();
    for name in names {
        if let Some(place) = saved(&name) {
            played.push((place, name));
        } else if name.to_ascii_lowercase().ends_with(".pgn") && !name.starts_with('.') {
            others.push(name);
        }
    }
    played.sort_by(|a, b| Reverse(&a.0).cmp(&Reverse(&b.0)));
    others.sort_by_key(|name| name.to_lowercase());
    let path = |name: String| format!("{DIR}/{name}");
    (
        played.into_iter().map(|(_, name)| path(name)).collect(),
        others.into_iter().map(path).collect(),
    )
}

/// Up to `count` games of `file` from the byte `from`, and where the next one starts.
fn read(
    files: &dyn Files,
    file: &str,
    from: u64,
    count: usize,
) -> std::io::Result<(Vec<Option<Record>>, Option<u64>)> {
    let mut opened = files.open(file)?;
    opened.seek(SeekFrom::Start(from))?;
    let mut reader = BufReader::with_capacity(4096, opened);
    let mut at = from;
    let mut records = Vec::new();
    while records.len() < count {
        let Some(found) = next_game(&mut reader)? else {
            return Ok((records, None));
        };
        at += found.read;
        records.push(Record::read(&found.text).filter(|record| !record.is_empty()));
    }
    let more = !reader.fill_buf()?.is_empty();
    Ok((records, more.then_some(at)))
}

fn share(files: &dyn Files, path: &str) -> Result<String, femtochess_ui_model::ShareReadError> {
    use femtochess_ui_model::ShareReadError;
    if path.strip_prefix("games/").and_then(saved).is_none() {
        return Err(ShareReadError::Invalid);
    }
    let file = files.open(path).map_err(|error| {
        warn!("{path}: {error}");
        ShareReadError::Unavailable
    })?;
    let bytes = femtochess_bounded::read_whole(file, "PGN", femtochess_core::record::LONGEST)
        .map_err(|error| {
            warn!("{path}: {error}");
            ShareReadError::Unavailable
        })?;
    let mut reader = bytes.as_slice();
    let found = next_game(&mut reader)
        .map_err(|error| {
            warn!("{path}: {error}");
            ShareReadError::Invalid
        })?
        .ok_or(ShareReadError::Invalid)?;
    if !reader.iter().all(u8::is_ascii_whitespace) {
        return Err(ShareReadError::Invalid);
    }
    String::from_utf8(found.text).map_err(|_| ShareReadError::Invalid)
}

/// Reads what the games' screens ask for. A file that cannot be read has its row without a game.
pub(crate) fn answer(files: &mut dyn Files, request: GamesRequest) -> GamesNews {
    let entry = |file: &str, record: Option<Record>, several| Entry {
        file: file.to_string(),
        record: record.map(Arc::new),
        several,
    };
    let failed = |file: &str, e: std::io::Error| warn!("{file}: {e}");
    match request {
        GamesRequest::Share(path) => GamesNews::Share(share(files, &path)),
        GamesRequest::Files => {
            let names = files.list_kept(DIR).unwrap_or_else(|e| {
                failed(DIR, e);
                Vec::new()
            });
            let (played, others) = sorted(names);
            GamesNews::Files { played, others }
        }
        GamesRequest::Firsts(names) => GamesNews::Firsts(
            names
                .iter()
                .map(|file| match read(files, file, 0, 1) {
                    Ok((mut records, next)) => entry(file, records.pop().flatten(), next.is_some()),
                    Err(e) => {
                        failed(file, e);
                        entry(file, None, false)
                    }
                })
                .collect(),
        ),
        GamesRequest::Of { file, from, count } => {
            let (records, next) = read(files, &file, from, count).unwrap_or_else(|e| {
                failed(&file, e);
                (Vec::new(), None)
            });
            GamesNews::Of {
                entries: records
                    .into_iter()
                    .map(|record| entry(&file, record, false))
                    .collect(),
                next,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[derive(Debug, Default)]
    struct MemoryStore(HashMap<String, Vec<u8>>);

    impl Store for MemoryStore {
        fn get(&self, key: &str) -> Option<Vec<u8>> {
            self.0.get(key).cloned()
        }

        fn set(&mut self, key: &str, value: &[u8]) -> std::io::Result<()> {
            self.0.insert(key.into(), value.into());
            Ok(())
        }

        fn remove(&mut self, key: &str) -> std::io::Result<()> {
            self.0.remove(key);
            Ok(())
        }
    }

    #[test]
    fn games_without_a_date_are_numbered_across_boots() {
        let mut store = MemoryStore::default();
        let none = |_: &str| false;
        assert_eq!(new_path(None, &mut store, none), "games/game-0001.pgn");
        // Another boot: the counter was kept.
        assert_eq!(new_path(None, &mut store, none), "games/game-0002.pgn");
        assert_eq!(store.get(COUNTER), Some(b"3".to_vec()));
    }

    #[test]
    fn a_name_on_the_card_is_never_reused() {
        // The store forgotten (the NVS erased), the card's games kept.
        let mut store = MemoryStore::default();
        let taken = |path: &str| path == "games/game-0001.pgn" || path == "games/game-0002.pgn";
        assert_eq!(new_path(None, &mut store, taken), "games/game-0003.pgn");
        assert_eq!(store.get(COUNTER), Some(b"4".to_vec()));

        let date = DateTime::from_unix(1_797_033_600 + 37_200);
        let taken = |path: &str| path == "games/2026-12-12-102000.pgn";
        assert_eq!(
            new_path(Some(&date), &mut store, taken),
            "games/2026-12-12-102000-2.pgn"
        );
        let none = |_: &str| false;
        assert_eq!(
            new_path(Some(&date), &mut store, none),
            "games/2026-12-12-102000.pgn"
        );
        // A dated name leaves the counter alone.
        assert_eq!(store.get(COUNTER), Some(b"4".to_vec()));
    }

    /// The board's games, the newest first, apart from the files copied there.
    #[test]
    fn the_folder_is_sorted() {
        let names = [
            "game-0002.pgn",
            "2026-12-16-101500.pgn",
            "World Championship.PGN",
            "2026-12-16-101500-10.pgn",
            "._best.pgn",
            "2026-12-16-101500-2.pgn",
            "game-0010.pgn",
            "best.pgn",
            "2027-01-01-000000.pgn",
            "notes.txt",
            "2026-12.pgn",
        ];
        let (played, others) = sorted(names.map(String::from).to_vec());
        assert_eq!(
            played,
            [
                "games/2027-01-01-000000.pgn",
                "games/2026-12-16-101500-10.pgn",
                "games/2026-12-16-101500-2.pgn",
                "games/2026-12-16-101500.pgn",
                "games/game-0010.pgn",
                "games/game-0002.pgn",
            ]
        );
        assert_eq!(
            others,
            [
                "games/2026-12.pgn",
                "games/best.pgn",
                "games/World Championship.PGN"
            ]
        );
    }

    /// A file of several games: told by its first, then read a few at a time from where the ones
    /// before ended; a file of one game, one of none, one that is not there.
    #[test]
    fn games_are_read_from_the_card() {
        let root = std::env::temp_dir().join(format!("femtochess-games-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut card = crate::FolderFiles::new(root.clone());
        let many: String = (1..=5)
            .map(|i| format!("[White \"W{i}\"]\n\n1. e4 {{ [%clk 1:00] }} *\n\n"))
            .collect();
        card.write("games/many.pgn", many.as_bytes())
            .expect("written");
        card.write("games/one.pgn", b"1. d4 d5 1-0\n")
            .expect("written");
        card.write("games/none.pgn", b"\n\n").expect("written");
        let files = ["many", "one", "none", "gone"].map(|n| format!("games/{n}.pgn"));
        let GamesNews::Firsts(firsts) = answer(&mut card, GamesRequest::Firsts(files.to_vec()))
        else {
            panic!("the first games")
        };
        let told: Vec<_> = firsts
            .iter()
            .map(|e| (e.record.is_some(), e.several))
            .collect();
        assert_eq!(
            told,
            [(true, true), (true, false), (false, false), (false, false)]
        );

        let mut from = Some(0);
        let mut names = Vec::new();
        while let Some(at) = from {
            let GamesNews::Of { entries, next } = answer(
                &mut card,
                GamesRequest::Of {
                    file: files[0].clone(),
                    from: at,
                    count: 2,
                },
            ) else {
                panic!("the games")
            };
            assert!(entries.len() <= 2);
            names.extend(
                entries
                    .iter()
                    .filter_map(|e| Some(e.record.as_ref()?.tags.white.clone())),
            );
            from = next;
        }
        assert_eq!(names, ["W1", "W2", "W3", "W4", "W5"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_counter_that_does_not_parse_starts_again_at_one() {
        let mut store = MemoryStore::default();
        store.set(COUNTER, b"x").expect("set");
        assert_eq!(new_path(None, &mut store, |_| false), "games/game-0001.pgn");
    }
}
