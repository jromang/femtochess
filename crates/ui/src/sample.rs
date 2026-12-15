//! A screen to check the drawing with, the same on the boards and on the PC, so that their frames'
//! checksums compare (`platform::checksum`).

use std::time::Duration;

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::{Session, Settings};
use femtochess_core::shakmaty::Board;
use femtochess_ui_model::{self as ui_model, Ui, View};

/// The screen of a game about to start against Maia: the pieces on their squares, the default
/// preferences.
pub fn start_of_game() -> View {
    let mut session = Session::new(Settings::default());
    let ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    session.on_board(
        &codes_from_board(&Board::new(), Orientation::WhiteBottom),
        Duration::ZERO,
    );
    ui_model::view(&session, &ui, "Maia", Duration::ZERO)
}
