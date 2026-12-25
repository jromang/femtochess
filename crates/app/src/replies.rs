//! What the engines answer: the opponent's moves, the hints, the end of the tutor's searches.

use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{CastlingMode, Position};
use log::{info, warn};

use crate::{ASK_AGAIN, App};

impl App {
    /// Follows the engines' answers.
    pub(super) fn follow_replies(&mut self) {
        while let Ok(reply) = self.replies.try_recv() {
            let now = self.now();
            // The tutor's own searches answer nobody.
            if self.tutor.owns(reply.id) {
                self.tutor_searched(reply.id);
                continue;
            }
            if self.hinting == Some(reply.id) {
                self.hinting = None;
            }
            // A hint, not a move of the game.
            if reply.id != 0 && reply.id == self.session.hint_id() {
                if let Err(e) = &reply.result {
                    warn!("hint: {e}");
                }
                if let Ok(Some(result)) = reply.result {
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
                // The hint given: Maia, put away for it, comes back while the player thinks.
                if !self.session.watching() {
                    self.bring_back();
                }
                continue;
            }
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
                    continue;
                }
            };
            self.run(effects);
        }
    }
}
