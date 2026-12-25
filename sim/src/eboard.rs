//! The emulated e-board's window: a piece is lifted by a click on it and put down by a click on
//! a square, which the emulator reports to the reader exactly as a real board would.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::shakmaty::Board;
use femtochess_eboard_proto::{BoardEmulator, Field, PieceCode};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::links::lock;
use femtochess_ui::{EboardWindow, SquareData, SquareMark};

struct Hand {
    board: Arc<Mutex<BoardEmulator>>,
    /// The piece in the hand and the field it was lifted from.
    held: Option<(PieceCode, Field)>,
}

impl Hand {
    fn click(&mut self, field: Field) {
        let mut board = lock(&self.board);
        match self.held.take() {
            None => {
                let piece = board.get(field);
                if !piece.is_empty() {
                    board.set(field, PieceCode::Empty);
                    self.held = Some((piece, field));
                }
            }
            Some((piece, _)) => {
                // A capture: the piece on the square leaves the board first, as by hand.
                if !board.get(field).is_empty() {
                    board.set(field, PieceCode::Empty);
                }
                board.set(field, promoted(piece, field));
            }
        }
    }

    fn set_all(&mut self, squares: &[PieceCode; Field::COUNT]) {
        self.held = None;
        lock(&self.board).set_all(squares);
    }
}

/// A pawn put down on an edge rank becomes a queen (the player swaps it).
fn promoted(piece: PieceCode, field: Field) -> PieceCode {
    let edge = field.rank() == 0 || field.rank() == 7;
    match piece {
        PieceCode::WhitePawn if edge => PieceCode::WhiteQueen,
        PieceCode::BlackPawn if edge => PieceCode::BlackQueen,
        other => other,
    }
}

fn figures(code: PieceCode) -> (&'static str, &'static str, bool) {
    match code.fen_char() {
        Some('K') => ("♚", "♔", true),
        Some('Q') => ("♛", "♕", true),
        Some('R') => ("♜", "♖", true),
        Some('B') => ("♝", "♗", true),
        Some('N') => ("♞", "♘", true),
        Some('P') => ("♟", "♙", true),
        Some('k') => ("♚", "", false),
        Some('q') => ("♛", "", false),
        Some('r') => ("♜", "", false),
        Some('b') => ("♝", "", false),
        Some('n') => ("♞", "", false),
        Some('p') => ("♟", "", false),
        _ => ("", "", false),
    }
}

fn render(w: &EboardWindow, hand: &Hand) {
    let (squares, plugged) = {
        let board = lock(&hand.board);
        (*board.squares(), board.plugged())
    };
    w.set_plugged(plugged);
    let data: Vec<SquareData> = Field::all()
        .map(|field| {
            let (solid, outline, white) = figures(squares[field.index()]);
            SquareData {
                col: i32::from(field.file()),
                row: 7 - i32::from(field.rank()),
                dark: (field.file() + field.rank()) % 2 == 0,
                solid: solid.into(),
                outline: outline.into(),
                white,
                ghost: false,
                mark: SquareMark::None,
            }
        })
        .collect();
    w.set_squares(ModelRc::from(Rc::new(VecModel::from(data))));
    let (lifted, text) = match hand.held {
        Some((piece, field)) => {
            let (solid, outline, white) = figures(piece);
            let figure = if white { outline } else { solid };
            (
                field.index() as i32,
                format!("In your hand: {figure} — click a square to put it down"),
            )
        }
        None => (-1, "Click a piece to lift it".to_string()),
    };
    w.set_lifted(lifted);
    w.set_hand(SharedString::from(text));
}

/// Opens the emulated board's window, with the pieces in the starting position.
pub(crate) fn open(board: Arc<Mutex<BoardEmulator>>) -> Result<EboardWindow, slint::PlatformError> {
    let w = EboardWindow::new()?;
    let hand = Rc::new(RefCell::new(Hand { board, held: None }));
    hand.borrow_mut()
        .set_all(&codes_from_board(&Board::new(), Orientation::WhiteBottom));
    render(&w, &hand.borrow());

    let on = |action: fn(&mut Hand)| {
        let hand = hand.clone();
        let weak = w.as_weak();
        move || {
            action(&mut hand.borrow_mut());
            if let Some(w) = weak.upgrade() {
                render(&w, &hand.borrow());
            }
        }
    };
    w.on_start_position(on(|h| {
        h.set_all(&codes_from_board(&Board::new(), Orientation::WhiteBottom));
    }));
    w.on_reversed_start(on(|h| {
        h.set_all(&codes_from_board(&Board::new(), Orientation::BlackBottom));
    }));
    w.on_clear_board(on(|h| h.set_all(&[PieceCode::Empty; Field::COUNT])));
    w.on_drop_held(on(|h| h.held = None));
    w.on_toggle_plug(on(|h| {
        let mut board = lock(&h.board);
        let plugged = board.plugged();
        board.plug(!plugged);
    }));
    {
        let hand = hand.clone();
        let weak = w.as_weak();
        w.on_square_clicked(move |index| {
            if let Some(field) = u8::try_from(index).ok().and_then(Field::new) {
                hand.borrow_mut().click(field);
            }
            if let Some(w) = weak.upgrade() {
                render(&w, &hand.borrow());
            }
        });
    }
    Ok(w)
}
