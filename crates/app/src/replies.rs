//! What the engines answer: the opponent's moves, the hints, the end of the tutor's searches.

use std::time::Duration;

use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{CastlingMode, Position};
use femtochess_engines::worker::Reply;
use log::{info, warn};

use crate::roster::Role;
use crate::{App, MIN_THINKING};

/// How long after an engine failed it is asked for its move again.
const ASK_AGAIN: Duration = Duration::from_secs(5);

/// What the game waits for from its engines.
#[derive(Debug, Default)]
pub(crate) struct Answers {
    /// The opponent's answer, given to the game from this time on ([`MIN_THINKING`]).
    kept: Option<Reply>,
    from: Duration,
    /// When the opponent, which failed, is asked for its move again.
    ask_again: Option<Duration>,
    /// The hint Gaia is searching, until it answers (or its Gaia is gone): the tutor's judge
    /// waits for it on the same Gaia.
    pub(crate) hint: Option<u64>,
}

impl Answers {
    /// A search starts: its answer is not given at once.
    pub(crate) fn wait(&mut self, now: Duration) {
        self.from = now + MIN_THINKING;
    }

    /// The player wants the answer as soon as it comes.
    pub(crate) fn hurry(&mut self, now: Duration) {
        self.from = now;
    }

    /// The answer that may be given now.
    fn due(&mut self, now: Duration) -> Option<Reply> {
        let from = self.from;
        self.kept.take_if(|_| now >= from)
    }

    /// Whether the opponent, which failed, is to be asked again now: once.
    pub(crate) fn asks_again(&mut self, now: Duration) -> bool {
        self.ask_again.take_if(|at| now >= *at).is_some()
    }
}

impl App {
    /// Follows the engines' answers.
    pub(super) fn follow_replies(&mut self) {
        while let Some(reply) = self.roster.next_reply() {
            // The tutor's own searches answer nobody.
            if self.tutor.owns(reply.id) {
                self.tutor_searched(reply.id);
                continue;
            }
            if self.answers.hint == Some(reply.id) {
                self.answers.hint = None;
            }
            // A hint, not a move of the game.
            if self.session.hint_id() == Some(reply.id) {
                self.give_hint(&reply);
            } else {
                self.answers.kept = Some(reply);
            }
        }
        let now = self.now();
        if let Some(reply) = self.answers.due(now) {
            // Its search was cancelled meanwhile, or its engine put away: nobody waits for it.
            if self.roster.has(Role::Opponent, reply.id) {
                self.give_answer(reply);
            }
        }
    }

    fn give_hint(&mut self, reply: &Reply) {
        match &reply.result {
            Ok(Some(result)) => {
                let position = self.session.game().current();
                if position.is_legal(result.best) {
                    info!(
                        "game: the hint, {} ({})",
                        SanPlus::from_move(position.clone(), result.best),
                        result.best.to_uci(CastlingMode::Standard)
                    );
                }
                self.ui.on_hint(&self.session, reply.id, result.best);
            }
            Ok(None) => {}
            Err(e) => warn!("hint: {e}"),
        }
        // The hint given: Maia, put away for it, comes back while the player thinks.
        if !self.session.watching() {
            self.roster.bring_back(self.maia_settings());
        }
    }

    /// The opponent's answer, given to the game.
    fn give_answer(&mut self, reply: Reply) {
        let now = self.now();
        self.roster.show_who_answers(reply.engine);
        let effects = match reply.result {
            Ok(Some(result)) => self.session.on_engine_move(reply.id, result.best, now),
            // No move in a position that has some: the engine gives up.
            Ok(None) => self.session.on_engine_gave_up(reply.id, now),
            // The computer it runs on does not answer: the game waits for it.
            Err(e) => {
                warn!("engine: {e}");
                if self.session.on_engine_failed(reply.id, now) {
                    self.answers.ask_again = Some(now + ASK_AGAIN);
                }
                return;
            }
        };
        self.run(effects);
    }
}
