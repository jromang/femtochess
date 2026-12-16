//! The files of the games saved on the card, `games/…pgn`: named after the date and time when the
//! board knows them, else numbered by a counter kept in the store (the NVS on a board), so that a
//! board whose clock lost its time does not give the same name to the games of two boots (#160).
//! A name already on the card is never reused.

use std::time::{SystemTime, UNIX_EPOCH};

use femtochess_platform::{DateTime, Store};
use log::warn;

/// The folder of the games, on the card.
pub const DIR: &str = "games";
/// The store's key of the next game's number.
pub const COUNTER: &str = "games.next";
/// The first second of 2026: a clock before it was never set (it starts at 1970).
const KNOWN_FROM: u64 = 1_767_225_600;
/// PGN's date when it is not known.
pub const UNKNOWN_DATE: &str = "????.??.??";

/// The date and time now, if the board's clock was set.
pub fn now() -> Option<DateTime> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    (seconds >= KNOWN_FROM).then(|| DateTime::from_unix(seconds))
}

/// The path of a new game's file: `games/2026-12-16-101500.pgn` when the date is known,
/// `games/game-0001.pgn` (the store's counter) when it is not; a name taken on the card is
/// followed by `-2`, `-3`… (dated) or the next number (numbered).
pub fn new_path(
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

    #[test]
    fn a_counter_that_does_not_parse_starts_again_at_one() {
        let mut store = MemoryStore::default();
        store.set(COUNTER, b"x").expect("set");
        assert_eq!(new_path(None, &mut store, |_| false), "games/game-0001.pgn");
    }

    #[test]
    fn the_date_is_known_on_the_pc() {
        assert!(now().is_some_and(|date| date.year >= 2026));
    }
}
