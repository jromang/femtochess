use std::collections::BTreeMap;

use femtochess_platform::ReadSeek;

use super::*;

const PATH: &str = "config/settings.toml";

/// A FAT card that loses its power: it renames only to a free name, and from its `power`th change
/// on, nothing more reaches it. The write under way then leaves its first half.
#[derive(Clone, Debug, Default)]
struct Card {
    files: BTreeMap<String, Vec<u8>>,
    power: Option<usize>,
}

impl Card {
    fn with(files: &[(&str, &str)]) -> Card {
        let files = files
            .iter()
            .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()));
        Card {
            files: files.collect(),
            power: None,
        }
    }

    /// One change more, if there is power for it.
    fn spend(&mut self) -> io::Result<()> {
        match &mut self.power {
            None => Ok(()),
            Some(0) => Err(io::Error::other("no power")),
            Some(left) => {
                *left -= 1;
                Ok(())
            }
        }
    }

    fn kept(&mut self) -> Option<String> {
        let read = self.read_kept(PATH).expect("read");
        read.map(|bytes| String::from_utf8(bytes).expect("text"))
    }
}

impl Files for Card {
    fn write(&mut self, path: &str, data: &[u8]) -> io::Result<()> {
        let last = self.power == Some(0);
        let whole = self.spend();
        if whole.is_ok() {
            self.files.insert(path.into(), data.into());
        } else if last {
            self.files
                .insert(path.into(), data[..data.len() / 2].into());
        }
        whole
    }

    fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        let found = self.files.get(path).cloned();
        found.ok_or_else(|| io::ErrorKind::NotFound.into())
    }

    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek>> {
        Ok(Box::new(io::Cursor::new(self.read(path)?)))
    }

    fn create(&mut self, _: &str) -> io::Result<Box<dyn io::Write + Send>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        assert!(!self.files.contains_key(to), "FAT: {to} is taken");
        self.spend()?;
        let file = self.files.remove(from).ok_or(io::ErrorKind::NotFound)?;
        self.files.insert(to.into(), file);
        Ok(())
    }

    fn remove(&mut self, path: &str) -> io::Result<()> {
        if self.files.contains_key(path) {
            self.spend()?;
            self.files.remove(path);
        }
        Ok(())
    }

    fn exists(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    fn list(&self, path: &str) -> io::Result<Vec<String>> {
        let folder = format!("{path}/");
        let names = self.files.keys().filter_map(|p| p.strip_prefix(&folder));
        Ok(names.map(String::from).collect())
    }

    fn free_space(&self) -> io::Result<u64> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// Every card that `run` leaves when its power is cut, at each of its changes in turn, and the one
/// it leaves when it is not.
fn cut_everywhere(card: &Card, run: impl Fn(&mut Card) -> io::Result<()>) -> Vec<Card> {
    let mut left = Vec::new();
    for power in 0.. {
        let mut card = card.clone();
        card.power = Some(power);
        let done = run(&mut card);
        // A change that only tidies up may be the one cut, which is no failure.
        let whole = card.power != Some(0);
        card.power = None;
        left.push(card);
        if whole {
            done.expect("nothing cut");
            return left;
        }
    }
    left
}

/// Whenever the power is cut, and cut again while the card is put right, the file is the old one or
/// the new one; and the next one is written.
#[test]
fn a_power_cut_leaves_the_old_file_or_the_new_one() {
    let left_behind = [
        ("nothing", vec![]),
        ("half a file", vec![("config/settings.toml.part", "ne")]),
        (
            "an older file",
            vec![("config/settings.toml.replaced", "older")],
        ),
    ];
    for (what, others) in &left_behind {
        let mut files = vec![(PATH, "old")];
        files.extend(others);
        let card = Card::with(&files);
        let cards = cut_everywhere(&card, |card| card.write_atomic(PATH, b"new"));
        assert!(cards.len() >= 4, "{what}: every step was cut");
        let mut seen = Vec::new();
        for card in cards {
            for mut card in cut_everywhere(&card, |card| card.read_kept(PATH).map(drop)) {
                let kept = card.kept().expect("a file");
                assert!(["old", "new"].contains(&kept.as_str()), "{what}: {kept}");
                seen.push(kept);
                card.write_atomic(PATH, b"next").expect("written");
                assert_eq!(card.kept().as_deref(), Some("next"), "{what}");
                assert_eq!(card.files.len(), 1, "{what}: {:?}", card.files);
            }
        }
        assert!(seen.iter().any(|k| k == "old") && seen.iter().any(|k| k == "new"));
    }
}

/// The first file ever written is there whole, or not at all.
#[test]
fn a_first_file_is_whole_or_missing() {
    for mut card in cut_everywhere(&Card::default(), |card| card.write_atomic(PATH, b"new")) {
        assert!([None, Some("new".into())].contains(&card.kept()));
    }
}

/// A file staged under a name of its own, as a transfer's: the half of another write is not taken
/// for it.
#[test]
fn a_staged_file_takes_the_place_of_the_old_one() {
    let staged = Card::with(&[
        (PATH, "old"),
        ("config/settings.toml.part", "ha"),
        ("config/.1f.part", "new"),
    ]);
    let run = |card: &mut Card| card.put_in_place("config/.1f.part", PATH);
    for mut card in cut_everywhere(&staged, run) {
        let kept = card.kept().expect("a file");
        assert!(["old", "new"].contains(&kept.as_str()), "{kept}");
    }
}

#[test]
fn a_folder_is_listed_once_its_files_are_in_place() {
    let mut card = Card::with(&[
        ("repertoires/a.pgn.replaced", "old"),
        ("repertoires/b.pgn", "new"),
        ("repertoires/b.pgn.replaced", "old"),
        ("repertoires/c.pgn", "c"),
    ]);
    let names = card.list_kept("repertoires").expect("listed");
    assert_eq!(names, ["a.pgn", "b.pgn", "c.pgn"]);
    assert_eq!(card.files["repertoires/b.pgn"], b"new");
}

/// The damaged file stays until it is written again; the same one is not kept twice.
#[test]
fn a_damaged_file_is_kept_aside() {
    let mut card = Card::with(&[(PATH, "elo = ")]);
    assert!(card.copy_aside(PATH, b"elo = ").expect("kept"));
    assert!(!card.copy_aside(PATH, b"elo = ").expect("kept"));
    assert_eq!(card.kept().as_deref(), Some("elo = "));
    assert!(card.copy_aside(PATH, b"elo = x").expect("kept"));
    assert_eq!(card.files[&aside(PATH)], b"elo = x");
    card.move_aside(PATH).expect("moved");
    assert_eq!(card.kept(), None);
    assert_eq!(card.files[&aside(PATH)], b"elo = ");
}
