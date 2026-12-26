//! The player's openings read from the card (#101): the PGN files of `repertoires/`, and the
//! opening books.

use std::io::BufReader;
use std::sync::{Arc, Mutex};

use femtochess_core::books;
use femtochess_core::repertoire::{BookMoves, DIR, Source, Tree};
use femtochess_core::shakmaty::{Chess, Move};
use femtochess_engines::polyglot::Book;
use femtochess_platform::{Files, ReadSeek};
use femtochess_storage::Storage as _;
use femtochess_ui_model::{Opened, RepertoireNews, RepertoireRequest};
use log::{info, warn};

use crate::engines;

/// A book of the card, read a position at a time.
struct CardBook(Book<Box<dyn ReadSeek>>);

impl std::fmt::Debug for CardBook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CardBook({} entries)", self.0.len())
    }
}

impl BookMoves for CardBook {
    fn moves(&mut self, position: &Chess) -> Vec<(Move, u16)> {
        self.0.moves(position).unwrap_or_else(|e| {
            warn!("opening book: {e}");
            Vec::new()
        })
    }
}

/// Reads what the openings' screens ask for.
pub(crate) fn answer(files: &mut dyn Files, request: RepertoireRequest) -> RepertoireNews {
    match request {
        RepertoireRequest::Files => {
            let mut names = files.list_kept(DIR).unwrap_or_else(|e| {
                warn!("{DIR}: {e}");
                Vec::new()
            });
            // Not the hidden ones that a Mac leaves beside its copies.
            names.retain(|n| n.to_ascii_lowercase().ends_with(".pgn") && !n.starts_with('.'));
            RepertoireNews::Files(names)
        }
        RepertoireRequest::Open(source) => {
            let opened = match &source {
                Source::File(name) => file(files, name),
                Source::Book(name) => {
                    let opened = files.open(&format!("{}/{name}", books::DIR));
                    match engines::open_book(opened, name) {
                        Some(book) if !book.is_empty() => {
                            Opened::Book(Arc::new(Mutex::new(CardBook(book))))
                        }
                        _ => Opened::Unreadable,
                    }
                }
            };
            RepertoireNews::Opened(source, opened)
        }
    }
}

fn file(files: &dyn Files, name: &str) -> Opened {
    let path = format!("{DIR}/{name}");
    let read = files
        .open(&path)
        .and_then(|source| Tree::read(BufReader::new(source)));
    match read {
        Ok(tree) => {
            info!("repertoire {name}: {} moves", tree.len());
            if tree.cut() {
                warn!("repertoire {name}: too long, or not PGN to its end: the rest is left out");
            }
            if tree.others() > 0 {
                let others = tree.others();
                warn!("repertoire {name}: {others} games from another position, left out");
            }
            Opened::File(Arc::new(tree))
        }
        Err(e) => {
            warn!("{path}: {e}");
            Opened::Unreadable
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::shakmaty::{Color, Position};
    use femtochess_engines::polyglot::Entry;
    use femtochess_polyglot::{encode, key};

    #[test]
    fn repertoires_are_read_from_the_card() {
        let root = std::env::temp_dir().join(format!("femtochess-openings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut card = crate::FolderFiles::new(root.clone());
        let RepertoireNews::Files(none) = answer(&mut card, RepertoireRequest::Files) else {
            panic!("the files")
        };
        assert!(none.is_empty(), "no folder yet");

        let mut write = |path: &str, data: &[u8]| card.write(path, data).expect("written");
        write(
            "repertoires/White.PGN",
            b"1. e4 e5 ( 1... c5 2. c3 ) 2. Nf3 *",
        );
        write("repertoires/._White.PGN", b"x");
        write("repertoires/notes.txt", b"x");
        write("repertoires/odd.pgn", &[0xff; 300]);
        let start = Chess::default();
        let e4 = start.legal_moves()[0];
        let entry = Entry {
            key: key(&start),
            raw_move: encode(e4),
            weight: 3,
            learn: 0,
        };
        write("books/engine/one.bin", &entry.to_bytes());
        write("books/engine/a-nobook.bin", b"");

        let RepertoireNews::Files(mut names) = answer(&mut card, RepertoireRequest::Files) else {
            panic!("the files")
        };
        names.sort();
        assert_eq!(names, ["White.PGN", "odd.pgn"]);
        let open = |source| match answer(&mut card.clone(), RepertoireRequest::Open(source)) {
            RepertoireNews::Opened(_, opened) => opened,
            other @ RepertoireNews::Files(_) => panic!("{other:?}"),
        };
        let file = |name: &str| open(Source::File(name.into()));
        let book = |name: &str| open(Source::Book(name.into()));
        let Opened::File(tree) = file("White.PGN") else {
            panic!("a file")
        };
        assert_eq!(tree.lines(Color::White).len(), 2);
        assert!(matches!(file("odd.pgn"), Opened::Unreadable));
        assert!(matches!(file("gone.pgn"), Opened::Unreadable));
        let Opened::Book(one) = book("one.bin") else {
            panic!("a book")
        };
        assert_eq!(one.lock().expect("alone").moves(&start), [(e4, 3)]);
        assert!(matches!(book("a-nobook.bin"), Opened::Unreadable));
        let _ = std::fs::remove_dir_all(root);
    }
}
