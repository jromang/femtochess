//! The opening book screen: the books of the card, in the order of `books.ini`, a page at a
//! time. The first two pages are the board's third and fourth ranks: an extra black queen on a
//! book's square picks it too ([`femtochess_core::commands`]).

use femtochess_core::books::Books;
use femtochess_core::pgn::Annotation;
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::{FinishedGame, Session};

use crate::settings::SettingsPage;
use crate::{Choice, ClockTile, Language, Ui, text};

/// Books on a page: two columns of four.
pub(crate) const PER_PAGE: usize = 8;
const COLUMNS: usize = 2;

/// The opening book screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BooksView {
    pub title: String,
    /// The pages, by number.
    pub pages: Vec<Choice>,
    /// The page's books: the name, and the square that picks it on the board.
    pub tiles: Vec<ClockTile>,
    /// Tiles in a row.
    pub columns: usize,
}

/// The page of the chosen book, else the first.
pub(crate) fn page_of(books: &Books, prefs: &Preferences) -> usize {
    prefs
        .book
        .as_deref()
        .and_then(|file| books.position(file))
        .map_or(0, |i| i / PER_PAGE)
}

/// The number of pages.
pub(crate) fn pages(books: &Books) -> usize {
    books.len().div_ceil(PER_PAGE)
}

/// The square that picks the book at `index` on the board: a3 … h3, a4 … h4.
fn square(index: usize) -> Option<String> {
    let file = char::from(b'a' + (index % 8) as u8);
    (index < 16).then(|| format!("{file}{}", 3 + index / 8))
}

pub(crate) fn books_view(
    lang: Language,
    books: &Books,
    prefs: &Preferences,
    page: usize,
) -> BooksView {
    let page = page.min(pages(books).saturating_sub(1));
    BooksView {
        title: text::opening_book(lang),
        pages: (0..pages(books))
            .map(|p| Choice {
                label: (p + 1).to_string(),
                selected: p == page,
                enabled: true,
            })
            .collect(),
        tiles: books
            .iter()
            .enumerate()
            .skip(page * PER_PAGE)
            .take(PER_PAGE)
            .map(|(i, book)| ClockTile {
                label: book.name.clone(),
                sub: square(i).unwrap_or_default(),
                selected: prefs.book.as_deref() == Some(book.file.as_str()),
            })
            .collect(),
        columns: COLUMNS,
    }
}

/// The settings list's line for the book.
pub(crate) fn summary(lang: Language, books: &Books, prefs: &Preferences) -> String {
    let name = match prefs.book.as_deref() {
        Some(file) => books.name_of(file).to_string(),
        None => text::no_book(lang),
    };
    if prefs.opponent == Opponent::HumanLike {
        format!("{name} · {}", text::not_for_maia(lang))
    } else {
        name
    }
}

impl Ui {
    pub(crate) fn another_reply(&self, session: &Session) -> Option<crate::Action> {
        (session.can_try_another_reply()
            && !self.led_by_voice(session)
            && self.broadcast_status(session).is_none())
        .then(|| {
            crate::Action::new(
                self.language().text("another-reply"),
                crate::Command::AnotherReply,
            )
        })
    }

    /// Use the weights at the time of play, even if a different book is on the card.
    pub fn note_book_moves(&self, finished: &FinishedGame, notes: &mut Vec<Option<Annotation>>) {
        if finished.game.book_moves().is_empty() {
            return;
        }
        notes.resize(finished.game.ply_count(), None);
        for mark in finished.game.book_moves() {
            if let Some(note) = notes.get_mut(mark.index) {
                note.get_or_insert_default()
                    .append(text::book_move(self.language(), mark.share));
            }
        }
    }

    /// The books' page, on the chosen book's; none without books.
    pub(crate) fn books_page(&self) -> Option<SettingsPage> {
        self.books_page_at(page_of(&self.card.books, &self.prefs))
    }

    pub(crate) fn books_page_at(&self, page: usize) -> Option<SettingsPage> {
        (page < pages(&self.card.books)).then_some(SettingsPage::Books(page))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Found, View, view};
    use femtochess_core::commands::BoardCommand;
    use femtochess_core::session::{Session, Settings};
    use std::time::Duration;

    const EN: Language = Language::En;

    fn picochess_books() -> Books {
        let names = [
            "Perfect_2019",
            "No_book",
            "Flank",
            "Semi_Open",
            "Open",
            "Closed",
            "Indian",
            "Fun",
            "Varied",
            "Gm_1950",
            "Performance",
            "Stockfish",
            "Anand",
            "Korchnoi",
            "Larsen",
            "Pro",
            "Gm_2001",
        ];
        let ini: String = names
            .iter()
            .enumerate()
            .map(|(i, n)| format!("[{i:02}.bin]\nlarge = {n}\n"))
            .collect();
        Books::from_ini(&ini)
    }

    #[test]
    fn picks_a_book_on_the_screen() {
        let mut s = Session::new(Settings::default());
        let prefs = Preferences {
            book: Some("08.bin".into()),
            ..Preferences::default()
        };
        let mut ui = Ui::new(prefs, vec![Opponent::HumanLike], 1);
        ui.found(Found::Books(picochess_books()));
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenNewGame, t);
        ui.apply(&mut s, Command::OpenSettings, t);
        let View::Settings(list) = view(&s, &ui, "Maia", t) else {
            panic!("settings")
        };
        let row = list
            .rows
            .iter()
            .find(|r| r.command == Command::OpenBooks)
            .expect("a book row");
        assert_eq!(row.value, format!("Varied · {}", text::not_for_maia(EN)));

        // The chosen book's page: the fourth rank.
        ui.apply(&mut s, Command::OpenBooks, t);
        let View::Books(page) = view(&s, &ui, "Maia", t) else {
            panic!("books")
        };
        assert_eq!(page.pages.len(), 3);
        assert!(page.pages[1].selected);
        assert_eq!(
            (page.tiles[0].label.as_str(), page.tiles[0].sub.as_str()),
            ("Varied", "a4")
        );
        assert!(page.tiles[0].selected && !page.tiles[1].selected);

        ui.apply(&mut s, Command::BooksPage(2), t);
        let View::Books(page) = view(&s, &ui, "Maia", t) else {
            panic!("books")
        };
        assert_eq!(page.tiles.len(), 1);
        assert_eq!(
            (page.tiles[0].label.as_str(), page.tiles[0].sub.as_str()),
            ("Gm 2001", ""),
            "only sixteen squares"
        );
        let applied = ui.apply(&mut s, Command::PickBook(0), t);
        assert!(applied.preferences_changed);
        assert_eq!(ui.preferences().book.as_deref(), Some("16.bin"));
        assert!(
            matches!(view(&s, &ui, "Maia", t), View::Settings(_)),
            "back to the list"
        );
    }

    #[test]
    fn picks_a_book_on_the_board() {
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        ui.found(Found::Books(picochess_books()));
        let mut session = Session::new(Settings::default());
        let applied =
            ui.on_board_command(&mut session, BoardCommand::Book(2), Duration::from_secs(5));
        assert!(applied.preferences_changed);
        assert_eq!(ui.preferences().book.as_deref(), Some("02.bin"));
        assert_eq!(
            ui.notice(Duration::from_secs(6)),
            Some(text::book_chosen(EN, "Flank", true).as_str())
        );
        assert_eq!(ui.notice(Duration::from_secs(9)), None, "a short notice");
        // No book on that square: nothing changes.
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        assert!(
            !ui.on_board_command(&mut session, BoardCommand::Book(15), Duration::ZERO)
                .preferences_changed
        );
    }
}
