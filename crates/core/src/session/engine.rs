//! The engine's work: its searches, its analysis, its hints, and the mode that says which.

use std::time::Duration;

use shakmaty::{Color, Move, Position};

use super::book::BookTurn;
use super::play::Work;
use super::{Announcement, ClockLimits, Effect, Failure, Link, Phase, SearchLimits, Session};
use crate::books::BookReplies;
use crate::clock::Cadence;
use crate::commands::Mode;
use crate::game::GameEnd;

impl Session {
    /// The engine's reply to the search `id`.
    pub fn on_engine_move(&mut self, id: u64, m: Move, now: Duration) -> Vec<Effect> {
        self.engine_reply(id, m, BookTurn::None, now)
    }

    /// A book hit belongs only to the same legal answer to the outstanding request.
    pub fn on_book_reply(&mut self, id: u64, replies: BookReplies, now: Duration) -> Vec<Effect> {
        self.engine_reply(
            id,
            replies.selected().best,
            BookTurn::Replies(Box::new(replies)),
            now,
        )
    }

    fn engine_reply(&mut self, id: u64, m: Move, book: BookTurn, now: Duration) -> Vec<Effect> {
        if self.play.work != Work::Search(id) || !self.play.game.current().is_legal(m) {
            return self.flush(Vec::new());
        }
        self.play.work = Work::Idle;
        // Its clock stopped with the board: the move still completes it (the increment).
        if self.link == Link::Lost
            && let Some(color) = self.play.paused.take()
        {
            self.play.clock.start(color, now);
        }
        self.play.book = match self.play.book {
            BookTurn::Invalidated(old) if old == id => BookTurn::None,
            _ => book,
        };
        let effects = self.accept_reply(m, now);
        self.flush(effects)
    }

    /// A disconnected or mismatched board must be corrected before an invited move can count.
    pub fn browser_turn(&self) -> bool {
        self.browser_opponent()
            && self.phase() == Phase::EngineThinking
            && !self.suspended
            && !self.board_lost()
            && !self.play.sync
            && self.actual_board() == Some(self.game().current().board())
    }

    pub fn on_browser_move(&mut self, m: Move, now: Duration) -> Vec<Effect> {
        if !self.browser_turn() || !self.game().current().is_legal(m) {
            return Vec::new();
        }
        let mut effects = self.on_tick(now);
        if self.browser_turn() {
            effects.extend(self.accept_reply(m, now));
        }
        self.flush(effects)
    }

    fn accept_reply(&mut self, m: Move, now: Duration) -> Vec<Effect> {
        self.complete_clock(self.play.game.ply_count(), now);
        self.play.phase = Phase::EngineMoveToPlay(m);
        let chosen = self.describe(m, true);
        self.announce(Announcement::EngineMove(chosen));
        self.recheck(now)
    }

    /// The engine found no move for the search `id` although there are legal ones: it gives up
    /// (a historical program resigns, or proposes a move the rules forbid).
    pub fn on_engine_gave_up(&mut self, id: u64, now: Duration) -> Vec<Effect> {
        if self.play.work != Work::Search(id) || self.play.game.current().legal_moves().is_empty() {
            return Vec::new();
        }
        self.play.work = Work::Idle;
        let loser = self.play.game.current().turn();
        let effects = self.game_over(GameEnd::Resignation { loser }, now);
        self.flush(effects)
    }

    /// The engine has taken up the game ([`Effect::TakeUp`]): its move is asked for, and its clock
    /// starts.
    pub fn on_game_taken_up(&mut self, id: u64, now: Duration) -> Vec<Effect> {
        if self.play.work != Work::TakeUp(id) {
            return Vec::new();
        }
        self.play.followed = true;
        let effects = self.continue_play(now);
        self.flush(effects)
    }

    /// The engine goes through a game that it did not play so far, before it thinks over its move.
    pub fn taking_up(&self) -> bool {
        matches!(self.play.work, Work::TakeUp(_))
    }

    /// Another engine plays from now on, or the same at another level: it has not played the game
    /// so far. The one before is no longer waited for; the caller asks this one, with
    /// [`Session::ask_again`], if the game waits.
    pub fn on_engine_replaced(&mut self) {
        self.book_changed();
        self.play.followed = self.play.game.ply_count() == 0;
    }

    /// The engine failed over the search `id`, or over the game that it was to take up, which is
    /// no resignation: the game waits, its clock stopped, until [`Session::ask_again`]. Whether
    /// it does: not for a request the session no longer waits for.
    pub fn on_engine_failed(&mut self, id: u64, why: Failure, now: Duration) -> bool {
        if ![Work::Search(id), Work::TakeUp(id)].contains(&self.play.work) {
            return false;
        }
        self.play.clock.stop(now);
        self.play.paused = None;
        self.play.work = Work::Failed(why);
        true
    }

    /// The game waits for an engine that failed.
    pub fn engine_lost(&self) -> bool {
        self.engine_failure().is_some()
    }

    /// Why it waits for it.
    pub fn engine_failure(&self) -> Option<Failure> {
        match self.play.work {
            Work::Failed(why) => Some(why),
            _ => None,
        }
    }

    /// Asks the engine that failed for its move again.
    pub fn ask_again(&mut self, now: Duration) -> Vec<Effect> {
        if !self.engine_lost() {
            return Vec::new();
        }
        let effects = self.continue_play(now);
        self.flush(effects)
    }

    /// The mode: against the engine, or the engine watching. Applies at once: a game in progress
    /// goes on in the new mode (the engine's search or analysis stops, the side to move is the
    /// engine's or the player's). Not during an online game; once it is over, for the next.
    pub fn set_mode(&mut self, mode: Mode, now: Duration) -> Vec<Effect> {
        let online = self.play.online();
        if online
            || (self.browser_opponent() || self.two_players()) && self.play.playing()
            || mode == self.settings.mode
        {
            return Vec::new();
        }
        let was_watching = self.watching();
        self.settings.mode = mode;
        // For the game after the one replayed.
        if self.replaying() {
            return Vec::new();
        }
        let playing = self.play.playing();
        // Gaia's analysis helped, before the change or after it.
        if playing && self.play.game.ply_count() > 0 && (was_watching || self.watching()) {
            self.play.aids.hint = true;
        }
        // An analysis that goes on is replaced by the next, not stopped.
        let mut effects = if self.watching() && was_watching {
            Vec::new()
        } else {
            self.stop_engine()
        };
        if playing {
            effects.extend(self.continue_play(now));
        }
        self.flush(effects)
    }

    /// The engine watches: the player plays both sides and every position is analysed. Not
    /// online (fair play).
    pub fn watching(&self) -> bool {
        self.settings.mode.watching() && !self.play.remote() && !self.replaying()
    }

    /// The analysis running, whose news count.
    pub fn analysis_id(&self) -> Option<u64> {
        match self.play.work {
            Work::Analysis(id) => Some(id),
            _ => None,
        }
    }

    /// The player asks for a hint on their turn, against the engine. Never online.
    pub fn hint(&mut self) -> Vec<Effect> {
        if self.play.remote()
            || self.two_players()
            || self.browser_opponent()
            || self.play.phase != Phase::HumanToMove
            || self.watching()
        {
            return Vec::new();
        }
        let id = self.next_request();
        self.play.hint = Some(id);
        self.play.aids.hint = true;
        vec![Effect::Hint {
            id,
            position: self.play.game.current().clone(),
            history: self.play.game.positions().to_vec(),
        }]
    }

    /// The hint asked for last, whose reply counts while the position is the same.
    pub fn hint_id(&self) -> Option<u64> {
        self.play.hint
    }

    /// The clocks run: not while the engine analyses, but while it observes; not in a replay.
    pub(super) fn timed_play(&self) -> bool {
        if self.replaying() {
            return false;
        }
        !self.watching() || self.settings.mode == Mode::Observe
    }

    /// The engine thinks over its move, and may be hurried.
    pub fn can_move_now(&self) -> bool {
        matches!(self.play.work, Work::Search(_))
    }

    /// The engine plays now, with what it found so far. Not online.
    pub fn move_now(&mut self) -> Vec<Effect> {
        if self.can_move_now() {
            self.play.aids.moved_now = true;
            vec![Effect::MoveNow]
        } else {
            Vec::new()
        }
    }

    /// What the engine may spend on its move, from the time control and the clocks.
    pub(super) fn search_limits(&self, now: Duration) -> SearchLimits {
        let engine = !self.play.human;
        match self.settings.cadence {
            Cadence::MoveTime(time) => SearchLimits {
                movetime: Some(time),
                ..SearchLimits::default()
            },
            // As a tournament's clock: the engine spends more on the moves that need it.
            Cadence::MoveAverage(_) => SearchLimits {
                clock: self
                    .play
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
            Cadence::Game(_) | Cadence::Tournament { .. } | Cadence::Odds(_) => SearchLimits {
                clock: Some(ClockLimits {
                    white: self.play.clock.remaining(Color::White, now),
                    black: self.play.clock.remaining(Color::Black, now),
                    increment: self.play.clock.increment(),
                    moves_to_go: self.play.clock.moves_to_go(engine),
                }),
                ..SearchLimits::default()
            },
        }
    }

    /// A number for a request to the engine.
    pub(super) fn next_request(&mut self) -> u64 {
        self.request += 1;
        self.request
    }

    /// Whatever the engine does, it stops, and its answer no longer counts.
    pub(super) fn stop_engine(&mut self) -> Vec<Effect> {
        match std::mem::replace(&mut self.play.work, Work::Idle) {
            Work::Idle | Work::Failed(_) => Vec::new(),
            Work::Search(_) | Work::TakeUp(_) | Work::Ponder => vec![Effect::CancelSearch],
            Work::Analysis(_) => vec![Effect::StopAnalysis],
        }
    }
}
