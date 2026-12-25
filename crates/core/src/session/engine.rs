//! The engine's work: its searches, its analysis, its hints, and the mode that says which.

use std::time::Duration;

use shakmaty::{Color, Move, Position};

use super::{Announcement, ClockLimits, Effect, Phase, SearchLimits, Session};
use crate::clock::Cadence;
use crate::commands::Mode;
use crate::game::GameEnd;

impl Session {
    /// The engine's reply to the search `id`.
    pub fn on_engine_move(&mut self, id: u64, m: Move, now: Duration) -> Vec<Effect> {
        let effects = self.engine_moved(id, m, now);
        self.flush(effects)
    }

    pub(super) fn engine_moved(&mut self, id: u64, m: Move, now: Duration) -> Vec<Effect> {
        if self.phase != Phase::EngineThinking
            || id != self.search_id
            || !self.game.current().is_legal(m)
        {
            return Vec::new();
        }
        // Its clock stopped with the board: the move still completes it (the increment).
        if self.lost
            && let Some(color) = self.paused.take()
        {
            self.clock.start(color, now);
        }
        self.clock.complete_move(now);
        self.phase = Phase::EngineMoveToPlay(m);
        let chosen = self.describe(m, true);
        self.announce(Announcement::EngineMove(chosen));
        self.recheck(now)
    }

    /// The engine found no move for the search `id` although there are legal ones: it gives up
    /// (a historical program resigns, or proposes a move the rules forbid).
    pub fn on_engine_gave_up(&mut self, id: u64, now: Duration) -> Vec<Effect> {
        if self.phase != Phase::EngineThinking
            || id != self.search_id
            || self.game.current().legal_moves().is_empty()
        {
            return Vec::new();
        }
        let loser = self.game.current().turn();
        let effects = self.game_over(GameEnd::Resignation { loser }, now);
        self.flush(effects)
    }

    /// The engine failed over the search `id` (the computer it runs on does not answer), which
    /// is no resignation: the game waits, its clock stopped, until [`Session::ask_again`].
    /// Whether it does: not for a search the session no longer waits for.
    pub fn on_engine_failed(&mut self, id: u64, now: Duration) -> bool {
        if self.phase != Phase::EngineThinking || id != self.search_id {
            return false;
        }
        self.clock.stop(now);
        self.paused = None;
        // Whatever it might still say no longer counts.
        self.search_id += 1;
        self.engine_lost = true;
        true
    }

    /// The game waits for an engine that failed.
    pub fn engine_lost(&self) -> bool {
        self.engine_lost
    }

    /// Asks the engine that failed for its move again.
    pub fn ask_again(&mut self, now: Duration) -> Vec<Effect> {
        if !self.engine_lost {
            return Vec::new();
        }
        let effects = self.continue_play(now);
        self.flush(effects)
    }

    /// The mode: against the engine, or the engine watching. Applies at once: a game in progress
    /// goes on in the new mode (the engine's search or analysis stops, the side to move is the
    /// engine's or the player's). Not during an online game; once it is over, for the next.
    pub fn set_mode(&mut self, mode: Mode, now: Duration) -> Vec<Effect> {
        let online = self.remote && !matches!(self.phase, Phase::Over(_));
        if online || mode == self.settings.mode {
            return Vec::new();
        }
        let was_watching = self.watching();
        self.settings.mode = mode;
        // For the game after the one replayed.
        if self.replaying() {
            return Vec::new();
        }
        let playing = matches!(
            self.phase,
            Phase::HumanToMove | Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        );
        // Gaia's analysis helped, before the change or after it.
        if playing && self.game.ply_count() > 0 && (was_watching || self.watching()) {
            self.aids.hint = true;
        }
        let mut effects = self.cancel_search();
        if was_watching && !self.watching() {
            effects.extend(self.stop_analysis());
        }
        if playing {
            effects.extend(self.continue_play(now));
        }
        self.flush(effects)
    }

    /// The engine watches: the player plays both sides and every position is analysed. Not
    /// online (fair play).
    pub fn watching(&self) -> bool {
        self.settings.mode.watching() && !self.remote && !self.replaying()
    }

    /// The analysis running, whose news count: 0 for none.
    pub fn analysis_id(&self) -> u64 {
        self.analysis_id
    }

    /// The player asks for a hint on their turn, against the engine. Never online.
    pub fn hint(&mut self) -> Vec<Effect> {
        if self.remote || self.phase != Phase::HumanToMove || self.watching() {
            return Vec::new();
        }
        self.search_id += 1;
        self.hint_id = self.search_id;
        self.aids.hint = true;
        vec![Effect::Hint {
            id: self.hint_id,
            position: self.game.current().clone(),
            history: self.game.positions().to_vec(),
        }]
    }

    /// The hint asked for last, whose reply counts while the position is the same: 0 for none.
    pub fn hint_id(&self) -> u64 {
        self.hint_id
    }

    /// The clocks run: not while the engine analyses, but while it observes; not in a replay.
    pub(super) fn timed_play(&self) -> bool {
        if self.replaying() {
            return false;
        }
        !self.watching() || self.settings.mode == Mode::Observe
    }

    pub(super) fn stop_analysis(&mut self) -> Vec<Effect> {
        if self.analysis_id == 0 {
            return Vec::new();
        }
        self.analysis_id = 0;
        vec![Effect::StopAnalysis]
    }

    /// The engine plays now, with what it found so far. Not online.
    pub fn move_now(&mut self) -> Vec<Effect> {
        if self.phase == Phase::EngineThinking && !self.remote {
            self.aids.moved_now = true;
            vec![Effect::MoveNow]
        } else {
            Vec::new()
        }
    }

    /// What the engine may spend on its move, from the time control and the clocks.
    pub(super) fn search_limits(&self, now: Duration) -> SearchLimits {
        let engine = !self.human;
        match self.settings.cadence {
            Cadence::MoveTime(time) => SearchLimits {
                movetime: Some(time),
                ..SearchLimits::default()
            },
            // As a tournament's clock: the engine spends more on the moves that need it.
            Cadence::MoveAverage(_) => SearchLimits {
                clock: self
                    .clock
                    .on_average(engine)
                    .map(|(left, moves)| ClockLimits {
                        white: left,
                        black: left,
                        increment: Duration::ZERO,
                        moves_to_go: Some(moves),
                    }),
                ..SearchLimits::default()
            },
            Cadence::Depth(depth) => SearchLimits {
                depth: Some(depth),
                ..SearchLimits::default()
            },
            Cadence::Nodes(nodes) => SearchLimits {
                nodes: Some(nodes),
                ..SearchLimits::default()
            },
            Cadence::Game(_) | Cadence::Tournament { .. } => SearchLimits {
                clock: Some(ClockLimits {
                    white: self.clock.remaining(Color::White, now),
                    black: self.clock.remaining(Color::Black, now),
                    increment: self.clock.increment(),
                    moves_to_go: self.clock.moves_to_go(engine),
                }),
                ..SearchLimits::default()
            },
        }
    }

    pub(super) fn cancel_search(&mut self) -> Vec<Effect> {
        self.engine_lost = false;
        if self.phase == Phase::EngineThinking {
            self.search_id += 1;
            vec![Effect::CancelSearch]
        } else if std::mem::take(&mut self.pondering) {
            vec![Effect::CancelSearch]
        } else {
            Vec::new()
        }
    }
}
