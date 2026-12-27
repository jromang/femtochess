//! A paired browser can supply moves for one local game. A returning board is observed
//! until its pieces agree with that game and the player explicitly hands control back.
use femtochess_core::board::{Orientation, board_from_codes};
use femtochess_core::commands::Mode;
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::{Move, Position, san::SanPlus, uci::UciMove};
use femtochess_web::Outcome;
use femtochess_web::api::{Reply, WebError};

use crate::{App, activity::Activity, board_io::Reading};

pub(super) enum Input {
    Board,
    Keyboard { game: u64 },
}

impl App {
    pub(super) fn keyboard_available(&self) -> bool {
        matches!(
            self.activity(),
            Activity::Idle | Activity::Playing | Activity::Begun | Activity::Paused
        ) && matches!(self.session.mode(), Mode::Normal | Mode::Brain)
            && self.ui.puzzle().is_none()
            && self.ui.opening_line().is_none()
            && self.session.interrupted_offer().is_none()
            && !self.session.browser_opponent()
    }

    pub(crate) fn keyboard_active(&self) -> bool {
        matches!(self.web.input, Input::Keyboard {game} if game == self.session.game_id())
            && self.keyboard_available()
    }

    pub(super) fn use_keyboard(&mut self) -> Outcome {
        self.is_running()?;
        if !self.keyboard_available() {
            return Err(WebError::NotNow);
        }
        if self.session.phase() == Phase::WaitingForStart {
            let effects = self.session.new_game(self.session.human(), self.now());
            self.run(effects);
        }
        self.web.input = Input::Keyboard {
            game: self.session.game_id(),
        };
        let effects = self.session.keyboard_position(None, self.now());
        self.run(effects);
        Ok(Reply::Done)
    }

    pub(super) fn use_board(&mut self) -> Outcome {
        if !self.keyboard_active() {
            return Err(WebError::NotNow);
        }
        let reading = self.board.reading().ok_or(WebError::BoardDisconnected)?;
        let codes = self
            .board
            .pieces()
            .copied()
            .ok_or(WebError::BoardDisconnected)?;
        let orientation = match reading {
            Reading::Physical => self.session.orientation(),
            Reading::Logical => Orientation::WhiteBottom,
        };
        if board_from_codes(&codes, orientation) != self.session.expected_board() {
            return Err(WebError::BoardMismatch);
        }
        self.web.input = Input::Board;
        let effects = match reading {
            Reading::Physical => self.session.on_board(&codes, self.now()),
            Reading::Logical => self.session.on_logical_board(&codes, self.now()),
        };
        self.run(effects);
        Ok(Reply::Done)
    }

    pub(super) fn parse_move(&self, notation: &str) -> Result<Move, WebError> {
        let notation = notation.trim();
        if notation.len() > 12 || !notation.is_ascii() {
            return Err(WebError::IllegalMove);
        }
        let position = self.session.game().current();
        let played = match UciMove::from_ascii(notation.as_bytes()) {
            Ok(uci) => uci.to_move(position).map_err(|_| WebError::IllegalMove)?,
            Err(_) => SanPlus::from_ascii(notation.as_bytes())
                .map_err(|_| WebError::IllegalMove)?
                .san
                .to_move(position)
                .map_err(|_| WebError::IllegalMove)?,
        };
        Ok(played)
    }

    pub(super) fn enter_move(&mut self, notation: &str) -> Outcome {
        self.is_running()?;
        if !self.keyboard_active() || self.session.phase() != Phase::HumanToMove {
            return Err(WebError::NotNow);
        }
        let played = self.parse_move(notation)?;
        let now = self.now();
        // A flag fall is decided before a move received in the same tick.
        let effects = self.session.on_tick(now);
        self.run(effects);
        if self.session.phase() != Phase::HumanToMove {
            return Err(WebError::GameOver);
        }
        let ply = self.session.game().ply_count();
        let effects = self.session.keyboard_position(Some(played), now);
        self.run(effects);
        if self.session.game().ply_count() == ply {
            return Err(WebError::IllegalMove);
        }
        Ok(Reply::Done)
    }

    pub(super) fn follow_keyboard(&mut self) {
        if !self.keyboard_active() {
            self.web.input = Input::Board;
            return;
        }
        if !self.session.suspended()
            && (matches!(self.session.phase(), Phase::EngineMoveToPlay(_))
                || self.session.actual_board() != Some(self.session.game().current().board()))
        {
            let effects = self.session.keyboard_position(None, self.now());
            self.run(effects);
        }
    }

    pub(super) fn stop_keyboard(&mut self) {
        if self.keyboard_active() {
            self.web.input = Input::Board;
            if let Err(error) = self.pause_for_web() {
                log::warn!("cannot suspend after keyboard disconnection: {error}");
            }
            let effects = self.session.on_board_lost(self.now());
            self.run(effects);
        }
    }
}
