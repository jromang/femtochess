//! What the engines answer: the opponent's moves, the hints, the end of the tutor's searches.

use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{CastlingMode, Position};
use femtochess_engines::worker::{EngineWorker, Reply};
use femtochess_ui_model::{EngineNews, HostEvent};
use log::{info, warn};

use crate::{ASK_AGAIN, App};

impl App {
    /// Follows the engines' answers.
    pub(super) fn follow_replies(&mut self) {
        while let Ok(reply) = self.replies.try_recv() {
            // The tutor's own searches answer nobody.
            if self.tutor.owns(reply.id) {
                self.tutor_searched(reply.id);
                continue;
            }
            if self.hinting == Some(reply.id) {
                self.hinting = None;
            }
            // A hint, not a move of the game.
            if self.session.hint_id() == Some(reply.id) {
                self.give_hint(&reply);
            } else {
                self.answer = Some(reply);
            }
        }
        let now = self.now();
        if let Some(reply) = self.answer.take_if(|_| now >= self.answer_from) {
            // Its search was cancelled meanwhile, or its engine put away: nobody waits for it.
            let asked = self.engine.as_ref().and_then(EngineWorker::current_id);
            if asked == Some(reply.id) {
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
                let (id, best) = (reply.id, result.best);
                self.tell(HostEvent::Engine(EngineNews::Hint { id, best }));
            }
            Ok(None) => {}
            Err(e) => warn!("hint: {e}"),
        }
        // The hint given: Maia, put away for it, comes back while the player thinks.
        if !self.session.watching() {
            self.bring_back();
        }
    }

    /// The opponent's answer, given to the game.
    fn give_answer(&mut self, reply: Reply) {
        let now = self.now();
        self.show_who_answers(reply.engine);
        let effects = match reply.result {
            Ok(Some(result)) => self.session.on_engine_move(reply.id, result.best, now),
            // No move in a position that has some: the engine gives up.
            Ok(None) => self.session.on_engine_gave_up(reply.id, now),
            // The computer it runs on does not answer: the game waits for it.
            Err(e) => {
                warn!("engine: {e}");
                if self.session.on_engine_failed(reply.id, now) {
                    self.ask_again = Some(now + ASK_AGAIN);
                }
                return;
            }
        };
        self.run(effects);
    }
}
