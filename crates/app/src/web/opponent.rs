//! A browser with an invitation never enters the paired command dispatcher.

use femtochess_core::{commands::Mode, session::Phase, shakmaty::Color};
use femtochess_web::{
    Outcome,
    api::{OpponentMove, Reply, WebError},
};

use crate::App;

impl App {
    pub(super) fn invite_player(&mut self, white: bool) -> Outcome {
        self.is_running()?;
        self.no_game_in_progress()?;
        if !self.keyboard_available() || self.keyboard_active() {
            return Err(WebError::NotNow);
        }
        if self.board.pieces().is_none() {
            return Err(WebError::BoardDisconnected);
        }
        let local = if white { Color::Black } else { Color::White };
        let effects = self.session.invite_browser(local, self.now());
        self.run(effects);
        if !self.session.browser_opponent() {
            return Err(WebError::NotNow);
        }
        Ok(Reply::State(Box::new(self.web_state(true))))
    }

    pub(super) fn end_invitation(&mut self) -> Outcome {
        if !self.session.browser_opponent() {
            return Err(WebError::NotNow);
        }
        self.stop_invitation();
        Ok(Reply::Done)
    }

    pub(super) fn stop_invitation(&mut self) {
        if self.session.browser_opponent() {
            let effects = self.session.leave(Mode::Normal, self.now());
            self.run(effects);
        }
    }

    pub(super) fn invited_player(&mut self, game: u64, played: Option<OpponentMove>) -> Outcome {
        if !self.session.browser_opponent() || game != self.session.game_id() {
            return Err(WebError::AccessEnded);
        }
        if let Some(request) = played {
            self.may_command(&request.game)?;
            self.is_running()?;
            if !self.session.browser_turn() {
                return Err(WebError::NotNow);
            }
            let m = self.parse_move(&request.notation)?;
            let effects = self.session.on_browser_move(m, self.now());
            self.run(effects);
            if matches!(self.session.phase(), Phase::Over(_)) {
                return Err(WebError::GameOver);
            }
        }
        Ok(Reply::State(Box::new(self.web_state(true))))
    }
}
