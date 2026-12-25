//! `--snapshots DIR`: a short game on the emulated board, against the opponent of the card or of
//! `--engine`: a move and its answer, the board unplugged and a move made meanwhile, a piece
//! knocked over, the result declared, then a new game.

use std::time::Duration;

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::{Board, Color, Role, Square};
use femtochess_eboard_proto::{BoardEmulator, PieceCode};
use femtochess_ui::{GameTouches, HomeTouches, ScreenId};
use slint::{ComponentHandle, Model};

use super::{Picture, Stage, Step};
use crate::links::lock;

const SOON: Duration = Duration::from_millis(300);
const SETTLED: Duration = Duration::from_millis(500);

impl Stage<'_> {
    /// A hand on the emulated board.
    fn on_the_board(&self, hand: impl FnOnce(&mut BoardEmulator)) {
        if let Some(emulated) = self.emulated {
            hand(&mut lock(&emulated.board));
        }
    }

    fn set_up(&self, pieces: &Board) {
        let codes = codes_from_board(pieces, Orientation::WhiteBottom);
        self.on_the_board(|board| board.set_all(&codes));
    }

    fn move_piece(&self, from: Square, to: Square) {
        let field = |square| Orientation::WhiteBottom.field(square);
        self.on_the_board(|board| {
            let piece = board.get(field(from));
            board.set(field(from), PieceCode::Empty);
            board.set(field(to), piece);
        });
    }
}

/// The pieces as the game has them.
fn as_expected(stage: &Stage<'_>) {
    stage.set_up(&stage.app.session().expected_board());
}

fn engine_moved(stage: &Stage<'_>) -> bool {
    matches!(stage.phase(), Phase::EngineMoveToPlay(_)) && !stage.app.session().board_lost()
}

/// The player's turn, the pieces in their places.
fn your_turn(stage: &Stage<'_>) -> bool {
    let session = stage.app.session();
    session.phase() == Phase::HumanToMove && session.corrections().is_none()
}

pub(super) const STEPS: [Step; 12] = [
    // The starting position read: a game ready.
    Step {
        after: Duration::from_millis(1500),
        when: |stage| stage.shows(ScreenId::Home) && your_turn(stage),
        picture: Picture::Eboard("eboard"),
        then: |_| {},
    },
    Step {
        after: Duration::ZERO,
        when: |stage| stage.shows(ScreenId::Home),
        picture: Picture::Device("home"),
        then: |stage| stage.move_piece(Square::E2, Square::E4),
    },
    Step {
        after: SOON,
        when: engine_moved,
        picture: Picture::Device("engine-move"),
        then: as_expected,
    },
    // The board unplugged, a move made meanwhile, and the board back.
    Step {
        after: SETTLED,
        when: your_turn,
        picture: Picture::Device("your-move"),
        then: |stage| stage.on_the_board(|board| board.plug(false)),
    },
    Step {
        after: SOON,
        when: |stage| stage.app.session().board_lost(),
        picture: Picture::Device("board-lost"),
        then: |stage| {
            stage.move_piece(Square::D2, Square::D4);
            stage.on_the_board(|board| board.plug(true));
        },
    },
    Step {
        after: SOON,
        when: engine_moved,
        picture: Picture::Device("board-back"),
        then: as_expected,
    },
    // A knight knocked over, and put back.
    Step {
        after: SETTLED,
        when: your_turn,
        picture: Picture::None,
        then: |stage| stage.move_piece(Square::G1, Square::D5),
    },
    Step {
        after: SOON,
        when: |stage| stage.app.session().corrections().is_some(),
        picture: Picture::Device("fix-the-board"),
        then: as_expected,
    },
    // The two kings in the centre, on e4 and d5: White wins.
    Step {
        after: SETTLED,
        when: your_turn,
        picture: Picture::None,
        then: |stage| {
            let mut kings = Board::empty();
            kings.set_piece_at(Square::E4, Role::King.of(Color::White));
            kings.set_piece_at(Square::D5, Role::King.of(Color::Black));
            stage.set_up(&kings);
        },
    },
    Step {
        after: SETTLED,
        when: |stage| matches!(stage.phase(), Phase::Over(_)),
        picture: Picture::Device("game-over"),
        then: to_home,
    },
    Step {
        after: SOON,
        when: |stage| stage.shows(ScreenId::Home),
        picture: Picture::None,
        then: |stage| stage.touch(|d| d.global::<HomeTouches>().invoke_play()),
    },
    Step {
        after: SOON,
        when: |stage| stage.shows(ScreenId::NewGame),
        picture: Picture::Device("new-game"),
        then: |_| {},
    },
];

/// The button of the finished game that leads Home, by its label.
fn to_home(stage: &Stage<'_>) {
    let home = femtochess_ui_model::text::home(stage.app.ui().language());
    let buttons = stage.device.get_game_actions();
    let place = buttons.iter().position(|button| button.label == home);
    if let Some(place) = place.and_then(|place| i32::try_from(place).ok()) {
        stage.touch(move |d| d.global::<GameTouches>().invoke_pick_action(place));
    }
}
