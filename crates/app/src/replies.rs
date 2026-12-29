//! What the engines answer: the opponent's moves, the hints, the end of the tutor's searches.

use std::time::Duration;

use femtochess_core::session::Failure;
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{CastlingMode, Position};
use femtochess_engines::{Choice, EngineError};
use femtochess_ui_model::{EngineNews, HostEvent};
use log::{info, warn};

use crate::request::{Reply, RequestId};
use crate::roster::Role;
use crate::{App, MIN_THINKING};

/// How long after an engine failed it is asked for its move again.
const ASK_AGAIN: Duration = Duration::from_secs(5);

/// What the game waits for from its engines.
#[derive(Debug, Default)]
pub(crate) struct Answers {
    /// The opponent's answer, given to the game from this time on ([`MIN_THINKING`]).
    kept: Option<(u64, Reply)>,
    from: Duration,
    /// When the opponent, which failed, is asked for its move again.
    ask_again: Option<Duration>,
    /// Why the opponent failed last, until it answers: logged once.
    failure: Option<String>,
    /// The last hint asked for, until it is answered ([`App::hinting`]): the tutor's judge waits
    /// for it on the same Gaia.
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
    fn due(&mut self, now: Duration) -> Option<(u64, Reply)> {
        let from = self.from;
        self.kept.take_if(|_| now >= from)
    }

    /// The opponent failed: it is asked for its move again a little later.
    pub(crate) fn failed(&mut self, now: Duration) {
        self.ask_again = Some(now + ASK_AGAIN);
    }

    /// Logs why the opponent failed, unless it did for the same reason just before.
    fn log_failure(&mut self, why: &EngineError) {
        let why = why.to_string();
        if self.failure.as_ref() != Some(&why) {
            warn!("engine: {why}");
            self.failure = Some(why);
        }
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
            let id = match reply.id {
                RequestId::Session(id) => id,
                // The tutor's own searches answer nobody, a trial's analysis neither.
                RequestId::Tutor(_) => {
                    self.tutor_searched(reply.id);
                    continue;
                }
                RequestId::Trial(_) => continue,
            };
            if self.answers.hint == Some(id) {
                self.answers.hint = None;
            }
            // A hint, not a move of the game.
            if self.session.hint_id() == Some(id) {
                self.give_hint(id, &reply);
            } else if self.roster.has(Role::Opponent, reply.id) {
                self.answers.kept = Some((id, reply));
            }
            // Else a hint overtaken by a move, or a search cancelled: the opponent's answer, which
            // may be kept already, stays.
        }
        let now = self.now();
        if let Some((id, reply)) = self.answers.due(now) {
            // Its search was cancelled meanwhile, or its engine put away: nobody waits for it.
            if self.roster.has(Role::Opponent, reply.id) {
                self.give_answer(id, reply);
            }
        }
    }

    fn give_hint(&mut self, id: u64, reply: &Reply) {
        match &reply.result {
            Ok(Some(result)) => {
                let position = self.session.game().current();
                let best = result.best();
                if position.is_legal(best) {
                    info!(
                        "game: the hint, {} ({})",
                        SanPlus::from_move(position.clone(), best),
                        best.to_uci(CastlingMode::Standard)
                    );
                }
                self.tell(HostEvent::Engine(EngineNews::Hint { id, best }));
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
    fn give_answer(&mut self, id: u64, reply: Reply) {
        let now = self.now();
        self.roster.show_who_answers(reply.engine);
        if reply.result.is_ok() {
            self.answers.failure = None;
        }
        let effects = match reply.result {
            Ok(Some(Choice::Book(replies))) => self.session.on_book_reply(id, replies, now),
            Ok(Some(Choice::Calculated(result))) => {
                self.session.on_engine_move(id, result.best, now)
            }
            Ok(None) if self.session.taking_up() => self.session.on_game_taken_up(id, now),
            // No move in a position that has some: the engine gives up.
            Ok(None) => self.session.on_engine_gave_up(id, now),
            // It would say the same again: the game waits for another opponent, or for moves taken
            // back.
            Err(e @ EngineError::OtherGame(_)) => {
                self.answers.log_failure(&e);
                self.session.on_engine_failed(id, Failure::OtherGame, now);
                return;
            }
            // The computer it runs on does not answer, or the machine failed: the game waits.
            Err(e) => {
                self.answers.log_failure(&e);
                if self.session.on_engine_failed(id, Failure::NoAnswer, now) {
                    self.answers.failed(now);
                }
                return;
            }
        };
        self.run(effects);
    }
}
