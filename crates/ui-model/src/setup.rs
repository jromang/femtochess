//! The position setup: the board as it stands, the side to move and the castling rights, for a
//! game from there.

use std::time::Duration;

use femtochess_core::board::Orientation;
use femtochess_core::session::{Effect, Session};
use femtochess_core::shakmaty::{
    Bitboard, Board, CastlingMode, Chess, Color, FromSetup, PositionError, PositionErrorKinds,
    Setup, Square,
};

use crate::board::board_view;
use crate::command::SetupCommand;
use crate::navigation::Touch;
use crate::{BoardView, Choice, Language, Ui, text};

/// The position setup screen.
#[derive(Clone, Debug, PartialEq)]
pub struct SetupView {
    pub title: String,
    /// The board as read, from the side facing the player.
    pub board: BoardView,
    pub turn_label: String,
    /// White to move, Black to move.
    pub turns: Vec<Choice>,
    pub castling_label: String,
    /// White O-O, White O-O-O, Black O-O, Black O-O-O (labels without the colour).
    pub castling: Vec<Choice>,
    pub flip: String,
    pub start: String,
    /// What is wrong with the position, after a Start that failed; else a hint.
    pub message: String,
    pub error: bool,
}

/// The setup screen's choices.
#[derive(Clone, Debug)]
pub(crate) struct SetupDraft {
    orientation: Orientation,
    turn: Color,
    /// Castling rights the player set; `None` follows where king and rooks stand.
    castling: [Option<bool>; 4],
    error: Option<String>,
}

/// King square and rook square of each castling right, in [`crate::Command::ToggleCastling`] order.
const CASTLING: [(Square, Square); 4] = [
    (Square::E1, Square::H1),
    (Square::E1, Square::A1),
    (Square::E8, Square::H8),
    (Square::E8, Square::A8),
];

impl SetupDraft {
    /// The castling rights in effect on `board`.
    fn castling(&self, board: &Board) -> [bool; 4] {
        let mut rights = [false; 4];
        for (i, &(king, rook)) in CASTLING.iter().enumerate() {
            let color = if i < 2 { Color::White } else { Color::Black };
            let plausible = board.piece_at(king) == Some(color.king())
                && board.piece_at(rook) == Some(color.rook());
            rights[i] = self.castling[i].unwrap_or(plausible);
        }
        rights
    }

    /// The position to start from: `board` with the choices made; else what is wrong with it.
    fn position(&self, board: Board) -> Result<Chess, PositionErrorKinds> {
        let mut rooks = Bitboard::EMPTY;
        for (on, &(_, rook)) in self.castling(&board).iter().zip(&CASTLING) {
            if *on {
                rooks.add(rook);
            }
        }
        let setup = Setup {
            board,
            turn: self.turn,
            castling_rights: rooks,
            ..Setup::empty()
        };
        Chess::from_setup(setup, CastlingMode::Standard)
            .or_else(PositionError::ignore_invalid_castling_rights)
            .map_err(|error| error.kinds())
    }
}

impl Ui {
    pub(crate) fn setup_command(&mut self, command: SetupCommand, touch: &mut Touch<'_>) {
        let lang = self.language();
        let Some(setup) = self.stack.setup.as_mut() else {
            return;
        };
        let session = &mut *touch.session;
        let board = session.board_seen(setup.orientation);
        match command {
            SetupCommand::SetupTurn(turn) => {
                setup.turn = turn;
                setup.error = None;
            }
            SetupCommand::ToggleCastling(right) => {
                if let Some(board) = board
                    && let Some(&on) = setup.castling(&board).get(right)
                {
                    setup.castling[right] = Some(!on);
                    setup.error = None;
                }
            }
            SetupCommand::FlipBoard => {
                setup.orientation = match setup.orientation {
                    Orientation::WhiteBottom => Orientation::BlackBottom,
                    Orientation::BlackBottom => Orientation::WhiteBottom,
                };
                if !session.logical_board() {
                    setup.castling = [None; 4];
                }
                setup.error = None;
            }
            SetupCommand::StartFromSetup => {
                match setup.position(board.unwrap_or_else(Board::empty)) {
                    Ok(position) => {
                        let orientation = setup.orientation;
                        self.stack.setup = None;
                        self.show_game();
                        touch.applied.effects =
                            session.new_game_from(position, orientation, touch.now);
                    }
                    Err(wrong) => setup.error = Some(text::position_error(lang, wrong)),
                }
            }
        }
    }

    /// Opens the position setup screen, the board read as it stands: the game is suspended.
    pub(crate) fn open_setup(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        self.stack.setup = Some(SetupDraft {
            orientation: session.orientation(),
            turn: Color::White,
            castling: [None; 4],
            error: None,
        });
        session.suspend(now)
    }
}

pub(crate) fn setup_view(lang: Language, session: &Session, setup: &SetupDraft) -> SetupView {
    let board = session
        .board_seen(setup.orientation)
        .unwrap_or_else(Board::empty);
    let facing = match setup.orientation {
        Orientation::WhiteBottom => Color::White,
        Orientation::BlackBottom => Color::Black,
    };
    let rights = setup.castling(&board);
    let choice = |label: String, selected: bool| Choice {
        label,
        selected,
        enabled: true,
    };
    SetupView {
        title: text::set_up_position(lang),
        turn_label: text::to_move_label(lang),
        turns: vec![
            choice(text::white(lang), setup.turn == Color::White),
            choice(text::black(lang), setup.turn == Color::Black),
        ],
        castling_label: text::castling(lang),
        castling: vec![
            choice("O-O".into(), rights[0]),
            choice("O-O-O".into(), rights[1]),
            choice("O-O".into(), rights[2]),
            choice("O-O-O".into(), rights[3]),
        ],
        flip: text::flip(lang),
        start: text::start(lang),
        message: setup
            .error
            .clone()
            .unwrap_or_else(|| text::setup_hint(lang)),
        error: setup.error.is_some(),
        board: board_view(&board, facing, &[], &[], None),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::preferences::{Opponent, Preferences};
    use femtochess_core::session::{Effect, Session, Settings};
    use femtochess_core::shakmaty::{Board, Color, Position, PositionErrorKinds, Square};

    use crate::{Command, Language, Ui, View, text, view};

    const EN: Language = Language::En;

    #[test]
    fn a_position_is_set_up_and_checked() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 3);
        let t = Duration::from_millis;
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            t(0),
        );
        ui.apply(&mut s, Command::OpenSetup, t(10));

        // Kings only: castling is not offered, and a lone pawn on the back rank is refused.
        let mut board = Board::empty();
        board.set_piece_at(Square::E1, Color::White.king());
        board.set_piece_at(Square::E8, Color::Black.king());
        board.set_piece_at(Square::A8, Color::White.pawn());
        s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(20));
        let View::Setup(v) = view(&s, &ui, "Maia", t(30)) else {
            panic!("setup view")
        };
        assert!(v.castling.iter().all(|c| !c.selected));
        ui.apply(&mut s, Command::StartFromSetup, t(40));
        let View::Setup(v) = view(&s, &ui, "Maia", t(50)) else {
            panic!("still the setup view")
        };
        assert!(v.error);
        assert_eq!(
            v.message,
            text::position_error(EN, PositionErrorKinds::PAWNS_ON_BACKRANK)
        );

        // Fixed, Black to move, and a castling right asked without its rook: dropped.
        board.discard_piece_at(Square::A8);
        board.set_piece_at(Square::H1, Color::White.rook());
        s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(60));
        ui.apply(&mut s, Command::SetupTurn(Color::Black), t(70));
        ui.apply(&mut s, Command::ToggleCastling(3), t(80));
        let applied = ui.apply(&mut s, Command::StartFromSetup, t(90));
        assert!(
            applied
                .effects
                .iter()
                .any(|e| matches!(e, Effect::Search { .. }))
        );
        let start = &s.game().positions()[0];
        assert_eq!(start.turn(), Color::Black);
        assert_eq!(
            femtochess_core::shakmaty::fen::Fen::from_position(
                start,
                femtochess_core::shakmaty::EnPassantMode::Legal
            )
            .to_string(),
            "4k3/8/8/8/8/8/8/4K2R b K - 0 1"
        );
    }
}
