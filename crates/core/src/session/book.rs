//! Trying another reply keeps the original position, clock charge and book draw.

use std::time::Duration;

use shakmaty::Position;

use super::play::Work;
use super::{Announcement, Effect, Phase, Session};
use crate::books::{BookReplies, BookShare};

#[derive(Clone, Debug, Default)]
pub(super) enum BookTurn {
    #[default]
    None,
    /// The answer may already be on its way from a book that has since been replaced.
    Invalidated(u64),
    Replies(Box<BookReplies>),
}

impl BookTurn {
    pub(super) fn replies(&self) -> Option<&BookReplies> {
        match self {
            Self::Replies(replies) => Some(replies),
            Self::None | Self::Invalidated(_) => None,
        }
    }
}

impl Session {
    pub fn book_share(&self) -> Option<BookShare> {
        Some(self.book_replies()?.selected().share)
    }

    pub fn book_replies(&self) -> Option<&BookReplies> {
        self.play.book.replies()
    }

    pub fn book_changed(&mut self) {
        self.play.book = match self.play.work {
            Work::Search(id) => BookTurn::Invalidated(id),
            _ => BookTurn::None,
        };
    }

    pub fn can_try_another_reply(&self) -> bool {
        let Some(replies) = self.book_replies() else {
            return false;
        };
        if self.play.remote()
            || self.browser_opponent()
            || self.two_players()
            || self.replaying()
            || self.watching()
            || self.suspended
            || self.board_lost()
            || self.play.sync
            || self.actual_board() != Some(self.game().current().board())
        {
            return false;
        }
        let chosen = replies.selected().best;
        let before = match self.phase() {
            Phase::EngineMoveToPlay(m) if m == chosen => self.game().current(),
            Phase::HumanToMove if self.game().moves().last() == Some(&chosen) => {
                let Some(position) = self.game().positions().iter().rev().nth(1) else {
                    return false;
                };
                position
            }
            _ => return false,
        };
        replies
            .next_reply()
            .is_some_and(|next| next.best != chosen && before.is_legal(next.best))
    }

    /// After confirmation the pieces have to catch up with the new line. An intermediate
    /// diagram must not be mistaken for the player substituting a move of their own.
    pub fn another_reply(&mut self, now: Duration) -> Vec<Effect> {
        if !self.can_try_another_reply() {
            return Vec::new();
        }
        let mut effects = self.on_tick(now);
        if !self.can_try_another_reply() {
            return effects;
        }
        let BookTurn::Replies(replies) = &mut self.play.book else {
            return effects;
        };
        let Some(next) = replies.advance() else {
            return effects;
        };
        effects.extend(self.stop_engine());
        self.play.hint = None;
        self.play.aids.hint = true;
        self.note = None;
        if self.phase() == Phase::HumanToMove {
            self.play.clock.stop(now);
            self.play.game.undo(1);
            self.play.sync = true;
        }
        self.play.phase = Phase::EngineMoveToPlay(next.best);
        self.announce(Announcement::EngineMove(self.describe(next.best, true)));
        effects.extend(self.recheck(now));
        self.flush(effects)
    }
}
