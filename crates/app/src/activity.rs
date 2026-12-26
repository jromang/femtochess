//! What the device is doing, stated in one place.

use femtochess_core::commands::Mode;
use femtochess_core::session::{Phase, Session};
use femtochess_ui_model::Ui;

/// What the device is doing: the first that applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Activity {
    /// A game of Lichess is on the board, going on or over.
    Online,
    /// A phone's app uses the board.
    Phone,
    /// A release is looked for, downloaded, or waits to be installed.
    Updating,
    /// A recorded game is replayed on the board.
    Replaying,
    /// Gaia watches the board.
    Watching,
    /// A game is in progress, paused or not, or one that a power cut interrupted is offered.
    Playing,
    /// Nothing is played: the board is read without being interpreted.
    Paused,
    /// No move is played yet, but a clock runs or Gaia thinks on the player's time.
    Begun,
    Idle,
}

impl Activity {
    pub(crate) fn of(session: &Session, ui: &Ui) -> Activity {
        if session.remote() {
            Activity::Online
        } else if ui.phone_mode() {
            Activity::Phone
        } else if !ui.update_idle() {
            Activity::Updating
        } else if session.replaying() {
            Activity::Replaying
        } else if session.watching() {
            Activity::Watching
        } else if ui.game_in_progress(session) {
            Activity::Playing
        } else if session.suspended() {
            Activity::Paused
        } else if session.clock().running().is_some()
            || session.phase() == Phase::HumanToMove && session.mode() == Mode::Brain
        {
            Activity::Begun
        } else {
            Activity::Idle
        }
    }
}
