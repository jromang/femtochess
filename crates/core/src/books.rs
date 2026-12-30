//! The engines' opening books on the card, in `books/engine/`, listed and named by `books.ini`:
//! PicoChess's file, one section per book file with `small`, `medium` and `large` texts for
//! displays of different widths. Its order is the menu's, and the board's: the first sixteen
//! books are chosen with an extra black queen on a3 … h4 ([`crate::commands`]).

/// The folder of the books on the card.
pub const DIR: &str = "books/engine";

/// The list of the books, on the card.
pub const INI: &str = "books/engine/books.ini";

/// PicoChess's book without a move, "No book" in the list.
pub const EMPTY: &str = "a-nobook.bin";

pub use femtochess_polyglot::{BookMove, BookPlay, BookReplies, BookShare, Selection, Share};

/// A book of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookInfo {
    /// Its file in [`DIR`].
    pub file: String,
    /// Its name for the screen ("Perfect 2019").
    pub name: String,
}

/// The books, in the list's order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Books {
    books: Vec<BookInfo>,
}

impl Books {
    /// The books `books.ini` lists; a book without a name is named after its file.
    pub fn from_ini(text: &str) -> Books {
        let mut books: Vec<BookInfo> = Vec::new();
        // Each book's texts, the longest first.
        let mut texts: Vec<[Option<String>; 3]> = Vec::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with([';', '#']) {
                continue;
            }
            if let Some(file) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                books.push(BookInfo {
                    file: file.trim().to_string(),
                    name: String::new(),
                });
                texts.push([None, None, None]);
            } else if let (Some((key, value)), Some(texts)) =
                (line.split_once('='), texts.last_mut())
            {
                let slot = match key.trim() {
                    "large" => 0,
                    "medium" => 1,
                    "small" => 2,
                    _ => continue,
                };
                texts[slot] = Some(value.trim().replace('_', " "));
            }
        }
        for (book, texts) in books.iter_mut().zip(texts) {
            book.name = texts
                .into_iter()
                .flatten()
                .find(|t| !t.is_empty())
                .unwrap_or_else(|| stem(&book.file).to_string());
        }
        Books { books }
    }

    pub fn len(&self) -> usize {
        self.books.len()
    }

    pub fn is_empty(&self) -> bool {
        self.books.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&BookInfo> {
        self.books.get(index)
    }

    pub fn iter(&self) -> impl Iterator<Item = &BookInfo> {
        self.books.iter()
    }

    /// The position of `file` in the list.
    pub fn position(&self, file: &str) -> Option<usize> {
        self.books.iter().position(|b| b.file == file)
    }

    /// The name of `file`: the list's, else the file's without its extension.
    pub fn name_of<'a>(&'a self, file: &'a str) -> &'a str {
        self.position(file)
            .map_or_else(|| stem(file), |i| self.books[i].name.as_str())
    }
}

fn stem(file: &str) -> &str {
    file.strip_suffix(".bin").unwrap_or(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_picochess_list() {
        let books = Books::from_ini(
            "[Perfect2019.bin]\nsmall = rfect2\nmedium = Rfect201\nlarge = Perfect_2019\n\n\
             ; a comment\n[a-nobook.bin]\nsmall = nobook\nlarge = No_book\n\n[x.bin]\n",
        );
        let names: Vec<_> = books
            .iter()
            .map(|b| (b.file.as_str(), b.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("Perfect2019.bin", "Perfect 2019"),
                ("a-nobook.bin", "No book"),
                ("x.bin", "x")
            ]
        );
        assert_eq!(books.position("a-nobook.bin"), Some(1));
        assert_eq!(books.name_of("Perfect2019.bin"), "Perfect 2019");
        assert_eq!(books.name_of("mine.bin"), "mine");
    }
}
