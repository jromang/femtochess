//! The player's openings read from the card (#101): the PGN files of `repertoires/`, and the
//! opening books.

use std::io::BufReader;
use std::sync::Arc;

use femtochess_core::books;
use femtochess_core::repertoire::{DIR, Source, Tree};
use femtochess_engines::polyglot::Book;
use femtochess_platform::{Files, ReadSeek};
use femtochess_storage::Storage as _;
use femtochess_ui_model::{BookNews, BookRequest, Opened, RepertoireNews, RepertoireRequest};
use log::{info, warn};

use crate::engines;

/// The book of the card that is trained, by its file's name, read a position at a time.
pub(crate) struct Training {
    name: String,
    book: Book<Box<dyn ReadSeek>>,
}

/// What `book` has in the position asked for.
pub(crate) fn look_up(training: Option<&mut Training>, request: BookRequest) -> BookNews {
    let book = training.filter(|training| training.name == request.book);
    let moves = book.map(|training| training.book.moves(&request.position));
    let moves = moves.unwrap_or_else(|| Ok(Vec::new())).unwrap_or_else(|e| {
        warn!("opening book: {e}");
        Vec::new()
    });
    BookNews { request, moves }
}

/// Reads what the openings' screens ask for; a book opened goes to `training`.
pub(crate) fn answer(
    files: &mut dyn Files,
    training: &mut Option<Training>,
    request: RepertoireRequest,
) -> RepertoireNews {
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
                            let name = name.clone();
                            *training = Some(Training { name, book });
                            Opened::Book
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
    use femtochess_core::shakmaty::{Chess, Color, Position};
    use femtochess_engines::polyglot::Entry;
    use femtochess_polyglot::{encode, key};

    #[test]
    fn repertoires_are_read_from_the_card() {
        let root = std::env::temp_dir().join(format!("femtochess-openings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut card = crate::FolderFiles::new(root.clone());
        let RepertoireNews::Files(none) = answer(&mut card, &mut None, RepertoireRequest::Files)
        else {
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

        let RepertoireNews::Files(mut names) =
            answer(&mut card, &mut None, RepertoireRequest::Files)
        else {
            panic!("the files")
        };
        names.sort();
        assert_eq!(names, ["White.PGN", "odd.pgn"]);
        let mut training = None;
        let mut open = |source| {
            let request = RepertoireRequest::Open(source);
            match answer(&mut card.clone(), &mut training, request) {
                RepertoireNews::Opened(_, opened) => opened,
                other @ RepertoireNews::Files(_) => panic!("{other:?}"),
            }
        };
        let file = |name: &str| Source::File(name.into());
        let book = |name: &str| Source::Book(name.into());
        let Opened::File(tree) = open(file("White.PGN")) else {
            panic!("a file")
        };
        assert_eq!(tree.lines(Color::White).len(), 2);
        assert!(matches!(open(file("odd.pgn")), Opened::Unreadable));
        assert!(matches!(open(file("gone.pgn")), Opened::Unreadable));
        assert!(matches!(open(book("a-nobook.bin")), Opened::Unreadable));
        assert!(matches!(open(book("one.bin")), Opened::Book));
        let mut moves = |book: &str| {
            let (book, position) = (book.into(), start.clone());
            look_up(training.as_mut(), BookRequest { book, position }).moves
        };
        assert_eq!(moves("one.bin"), [(e4, 3)]);
        assert_eq!(moves("another.bin"), []);
        let _ = std::fs::remove_dir_all(root);
    }
}
