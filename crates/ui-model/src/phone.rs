//! A phone app on the board: the local game waits, and the screen shows what the app asks for.

use std::time::Duration;

use femtochess_core::board::Orientation;
use femtochess_core::session::{Effect, Session};
use femtochess_core::shakmaty::{Board, Color, Square};

use crate::board::board_view;
use crate::{BoardView, Language, Mark, Ui, text};

/// A phone app uses the board: what it asks to show, since the board has no lights.
#[derive(Clone, Debug, PartialEq)]
pub struct PhoneView {
    pub title: String,
    pub status: String,
    pub board: BoardView,
    /// "The app asks", when squares are lit.
    pub asks: String,
    pub from: String,
    pub to: String,
    pub hint: String,
}

pub(crate) fn phone_view(lang: Language, session: &Session, lights: &[Square]) -> PhoneView {
    let board = session
        .board_seen(session.orientation())
        .unwrap_or_else(Board::empty);
    let facing = match session.orientation() {
        Orientation::WhiteBottom => Color::White,
        Orientation::BlackBottom => Color::Black,
    };
    let marks: Vec<(Square, Mark)> = lights.iter().map(|&s| (s, Mark::Target)).collect();
    let arrow = match lights {
        [from, to, ..] => Some((*from, *to)),
        _ => None,
    };
    PhoneView {
        title: text::phone_app(lang),
        status: text::phone_app_connected(lang),
        board: board_view(&board, facing, &marks, &[], arrow),
        asks: if lights.is_empty() {
            String::new()
        } else {
            text::app_asks(lang)
        },
        from: lights.first().map(Square::to_string).unwrap_or_default(),
        to: lights.get(1).map(|s| format!("→ {s}")).unwrap_or_default(),
        hint: if lights.is_empty() {
            text::phone_hint(lang)
        } else {
            text::phone_lights(lang)
        },
    }
}

impl Ui {
    /// A phone app connected: the local game is suspended while the app uses the board.
    pub fn phone_connected(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        self.draft = None;
        self.vintage_picker = None;
        self.setup = None;
        self.room = None;
        self.study = None;
        self.phone = Some(Vec::new());
        session.suspend(now)
    }

    /// The app left: the local game goes on.
    pub fn phone_disconnected(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        match self.phone.take() {
            Some(_) => session.resume(now),
            None => Vec::new(),
        }
    }

    /// The squares the app asks to light (from, then to, for a move); none to clear them.
    pub fn phone_lights(&mut self, squares: Vec<Square>) {
        if let Some(lights) = self.phone.as_mut() {
            *lights = squares;
        }
    }

    /// Whether a phone app uses the board.
    pub fn phone_mode(&self) -> bool {
        self.phone.is_some()
    }

    /// The squares a phone app asks to light, while one uses the board.
    pub fn lit_by_phone(&self) -> Option<&[Square]> {
        self.phone.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::preferences::{Opponent, Preferences};
    use femtochess_core::session::{Session, Settings};
    use femtochess_core::shakmaty::{Board, Square};

    use crate::{Ui, View, view};

    #[test]
    fn a_phone_app_suspends_the_game_and_its_lights_are_shown() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 5);
        let t = Duration::from_millis;
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            t(0),
        );
        ui.phone_connected(&mut s, t(10));
        assert!(s.suspended());
        ui.phone_lights(vec![Square::E7, Square::E5]);
        let View::PhoneApp(v) = view(&s, &ui, "Maia", t(20)) else {
            panic!("phone view")
        };
        assert_eq!((v.from.as_str(), v.to.as_str()), ("e7", "→ e5"));
        assert!(v.board.arrow.is_some());
        ui.phone_disconnected(&mut s, t(30));
        assert!(!s.suspended());
        assert!(matches!(view(&s, &ui, "Maia", t(40)), View::Game(_)));
    }
}
