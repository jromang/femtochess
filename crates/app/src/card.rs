//! The card's files that stay open: the opening tree, the puzzles, the opening book trained.

use std::io::ErrorKind;
use std::sync::{Arc, Mutex, PoisonError};

use femtochess_core::shakmaty::Chess;
use femtochess_otree::{Tree, TreeMove};
use femtochess_platform::{Files, ReadSeek};
use femtochess_puzzles::{Puzzle, Puzzles, Request};
use log::{info, warn};

use crate::repertoires::Training;

type CardFile = Box<dyn ReadSeek>;

/// The opening tree, which the comparison of moves reads from a thread of its own.
pub(crate) type SharedTree = Arc<Mutex<Tree<CardFile>>>;

/// The whole of a file that a card may lack; one that is there and cannot be read is logged.
pub(crate) fn whole(files: &impl Files, path: &str) -> Option<Vec<u8>> {
    match files.read(path) {
        Ok(bytes) => Some(bytes),
        Err(e) => {
            if e.kind() != ErrorKind::NotFound {
                warn!("{path}: {e}");
            }
            None
        }
    }
}

/// The card's opening tree, if it has one that can be read.
pub(crate) fn opening_tree(files: &impl Files) -> Option<Tree<CardFile>> {
    let tree = files.open(femtochess_otree::PATH);
    match tree.map_err(Into::into).and_then(Tree::open) {
        Ok(tree) => {
            let header = tree.header();
            info!(
                "opening tree: {} positions from {} games ({})",
                header.positions, header.games, header.source
            );
            Some(tree)
        }
        Err(e) => {
            if !e.is_missing() {
                warn!("{e}");
            }
            None
        }
    }
}

/// The card's puzzles, if it has some that can be read.
pub(crate) fn puzzles(files: &impl Files) -> Option<Puzzles<CardFile>> {
    let puzzles = files.open(femtochess_puzzles::PATH);
    match puzzles.map_err(Into::into).and_then(Puzzles::open) {
        Ok(puzzles) => {
            info!("puzzles: {} ({})", puzzles.len(), puzzles.source());
            Some(puzzles)
        }
        Err(e) => {
            if !e.is_missing() {
                warn!("{e}");
            }
            None
        }
    }
}

/// The card's files that stay open, read a part at a time for the screens.
pub(crate) struct OpenFiles {
    tree: Option<SharedTree>,
    puzzles: Option<Puzzles<CardFile>>,
    /// The opening book trained, once one is.
    pub(crate) training: Option<Training>,
}

impl OpenFiles {
    pub(crate) fn new(
        tree: Option<Tree<CardFile>>,
        puzzles: Option<Puzzles<CardFile>>,
    ) -> OpenFiles {
        OpenFiles {
            tree: tree.map(|tree| Arc::new(Mutex::new(tree))),
            puzzles,
            training: None,
        }
    }

    pub(crate) fn tree(&self) -> Option<SharedTree> {
        self.tree.clone()
    }

    /// The moves the tree has in a position: none when it cannot be read, as when it does not know
    /// the position.
    pub(crate) fn moves_in_tree(&self, position: &Chess) -> Vec<TreeMove> {
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        // A reader that panicked leaves the tree as it was: each lookup starts from the header.
        let mut tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
        tree.moves(position).unwrap_or_else(|e| {
            warn!("{e}");
            Vec::new()
        })
    }

    /// The puzzle asked for: none when none is as asked, or the file cannot be read.
    pub(crate) fn pick_puzzle(&mut self, request: Request) -> Option<Puzzle> {
        self.puzzles.as_mut()?.answer(request).unwrap_or_else(|e| {
            warn!("{e}");
            None
        })
    }
}
