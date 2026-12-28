//! The card: a folder of the test's own.

use std::collections::BTreeMap;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use femtochess_core::preferences::{self, Preferences};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Chess, Color, Move};

/// An empty card, removed once the test is over.
#[derive(Debug)]
pub(crate) struct Card(PathBuf);

impl Card {
    pub(crate) fn new(name: &str) -> Card {
        let folder = format!("femtochess-app-{name}-{}", std::process::id());
        Card::at(std::env::temp_dir().join(folder))
    }

    /// The same in this folder, emptied first.
    pub(crate) fn at(folder: PathBuf) -> Card {
        // Of a run before, which was stopped.
        if folder.exists() {
            std::fs::remove_dir_all(&folder).expect("the old card should go");
        }
        std::fs::create_dir_all(&folder).expect("a folder for the card");
        Card(folder)
    }

    pub(crate) fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let path = self.join(path);
        std::fs::create_dir_all(path.parent().expect("a file in a folder")).expect("a folder");
        std::fs::write(path, bytes).expect("written");
    }

    pub(crate) fn text(&self, path: &str) -> String {
        std::fs::read_to_string(self.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// Every file, by its path on the card.
    pub(crate) fn files(&self) -> BTreeMap<String, Vec<u8>> {
        fn add(root: &Path, folder: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
            for entry in std::fs::read_dir(folder).expect("a folder of the card") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    add(root, &path, files);
                } else {
                    let name = path.strip_prefix(root).expect("on the card");
                    let bytes = std::fs::read(&path).expect("read");
                    files.insert(name.display().to_string(), bytes);
                }
            }
        }
        let mut files = BTreeMap::new();
        add(self, self, &mut files);
        files
    }

    /// The games saved, as PGN.
    pub(crate) fn games(&self) -> Vec<String> {
        self.files()
            .into_iter()
            .filter(|(path, _)| path.starts_with("games/"))
            .map(|(_, bytes)| String::from_utf8(bytes).expect("a game is text"))
            .collect()
    }

    /// The only game saved.
    pub(crate) fn game(&self) -> String {
        let mut games = self.games();
        assert_eq!(games.len(), 1, "one game saved");
        games.remove(0)
    }

    pub(crate) fn preferences(&self) -> Preferences {
        Preferences::from_toml(&self.text(preferences::PATH)).0
    }

    pub(crate) fn manual_machine(&self, set: &str) {
        let archive = femtochess_retro::rom::archive_set(set);
        self.write(
            &format!("engines/retro/{archive}.zip"),
            femtochess_test_support::rom_archive(archive),
        );
        self.prefer(&Preferences {
            opponent: preferences::Opponent::Vintage,
            vintage: set.into(),
            vintage_level: preferences::default_vintage_level(set),
            vintage_speed: preferences::VintageSpeed::Fast,
            ..Preferences::default()
        });
    }

    pub(crate) fn prefer(&self, preferences: &Preferences) {
        self.write(preferences::PATH, preferences.to_toml());
    }

    /// What stands for Maia's weights and Gaia's network (the stand-ins do not read them).
    pub(crate) fn add_engines(&self) {
        self.write("engines/maia3/maia3-5m.safetensors", "a stand-in");
        self.write(femtochess_gaia::NETWORK, "a stand-in");
    }

    /// One puzzle: a mate in one.
    pub(crate) fn add_puzzle(&self) {
        let mut builder = femtochess_puzzles::Builder::new();
        let added = builder.add(
            "0000H",
            "r4rk1/pp3ppp/8/2bqp2b/3N4/P2Bn2P/1PPN1P2/R1BQ1RK1 w - - 1 15",
            "d1h5 d5g2",
            916,
            femtochess_puzzles::themes(["mateIn1"]),
        );
        assert!(added.is_some());
        let mut bytes = Vec::new();
        builder.write("test", &mut bytes).expect("written");
        self.write(femtochess_puzzles::PATH, bytes);
    }

    /// The opening tree of two games: 1. e4 won at 1600, 1. Nf3 drawn at 1100.
    pub(crate) fn add_tree(&self) {
        let start = Chess::default();
        let first = |uci: &str| -> Move {
            let uci: UciMove = uci.parse().expect("UCI");
            uci.to_move(&start).expect("legal")
        };
        let e4 = TreeGame {
            first: first("e2e4"),
            ratings: (1600, 1650),
            winner: Some(Color::White),
        };
        let nf3 = TreeGame {
            first: first("g1f3"),
            ratings: (1100, 1100),
            winner: None,
        };
        self.add_tree_of("fixture", &[e4, nf3]);
    }

    pub(crate) fn add_tree_of(&self, source: &str, games: &[TreeGame]) {
        let mut builder = femtochess_otree::Builder::new(8, 64);
        for game in games {
            let (white, black) = game.ratings;
            builder.add_game(&[game.first], white, black, game.winner);
        }
        let mut bytes = Vec::new();
        builder.write(&mut bytes, 1, source).expect("written");
        self.write(femtochess_otree::PATH, bytes);
    }
}

/// A game of the opening tree, of one move.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TreeGame {
    pub(crate) first: Move,
    pub(crate) ratings: (u32, u32),
    pub(crate) winner: Option<Color>,
}

impl Deref for Card {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        // What is left goes with the temporary folder.
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("{}: {e}", self.0.display());
        }
    }
}
