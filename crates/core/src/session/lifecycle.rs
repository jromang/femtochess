//! How a game starts, goes on, waits and ends, and the sides of its players.

use std::time::Duration;

use shakmaty::{Chess, Color, Position};

use super::{Aids, Announcement, Effect, FinishedGame, Note, Phase, Session, facing};
use crate::board::Orientation;
use crate::clock::{Cadence, ChessClock};
use crate::commands::Mode;
use crate::game::{Game, GameEnd};

impl Session {
    /// The time control of the next game.
    pub fn set_cadence(&mut self, cadence: Cadence) {
        self.settings.cadence = cadence;
    }

    /// Time passes: shows corrections after the delay, and ends the game on time.
    pub fn on_tick(&mut self, now: Duration) -> Vec<Effect> {
        let effects = self.ticked(now);
        self.flush(effects)
    }

    pub(super) fn ticked(&mut self, now: Duration) -> Vec<Effect> {
        if let Some(m) = &mut self.mismatch
            && !self.lost
            && !m.shown
            && now.saturating_sub(m.since) >= self.settings.mismatch_delay
        {
            m.shown = true;
            // Online, the server's clocks do not stop.
            if !self.remote {
                self.paused = self.clock.running();
                self.clock.stop(now);
            }
            self.announce(Announcement::BoardWrong);
        }
        if let Some(loser) = self.clock.flagged(now).filter(|_| !self.remote) {
            return self.game_over(GameEnd::Timeout { loser }, now);
        }
        Vec::new()
    }

    /// Starts a new game from the starting position (the board must then show it).
    pub fn new_game(&mut self, human: Color, now: Duration) -> Vec<Effect> {
        if self.logical_board {
            self.orientation = match human {
                Color::White => Orientation::WhiteBottom,
                Color::Black => Orientation::BlackBottom,
            };
        }
        let mut effects = self.start_game(human, now);
        self.sync = true;
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// The player goes on with `game` against the engine, from its last position: a new game in
    /// `mode`, its first moves the ones already there, on new clocks; saved once a move is
    /// played. `orientation` is how the pieces stand. Not during an online game.
    pub fn play_on(
        &mut self,
        game: &Game,
        human: Color,
        orientation: Orientation,
        mode: Mode,
        now: Duration,
    ) -> Vec<Effect> {
        if game.end().is_some() || (self.remote && !matches!(self.phase, Phase::Over(_))) {
            return Vec::new();
        }
        let mut effects = self.load(game, game.ply_count(), human, now);
        self.orientation = orientation;
        self.actual = self.board_seen(orientation);
        self.human = human;
        self.turned = human != facing(orientation);
        self.settings.mode = mode;
        self.set_note(Note::NewGame, now);
        self.announce(Announcement::NewGame);
        effects.extend(self.continue_play(now));
        // A piece still in the hand, or a wrong board, is put right first.
        self.sync = true;
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// The game in progress left for `game`'s first `plies` moves; what goes on from there is the
    /// caller's to say.
    pub(super) fn load(
        &mut self,
        game: &Game,
        plies: usize,
        human: Color,
        now: Duration,
    ) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        effects.extend(self.stop_analysis());
        effects.extend(self.leave_interrupted());
        if self.unsaved() {
            effects.push(self.finished(None));
        }
        self.forget_record();
        self.setting_up = false;
        self.remote = false;
        self.game_id += 1;
        self.game = game.clone();
        self.game.undo(game.ply_count().saturating_sub(plies));
        self.loaded = self.game.moves().to_vec();
        self.orientation = self.closest_orientation(self.game.current().board(), human);
        self.human = facing(self.orientation);
        self.turned = false;
        self.switches.clear();
        self.aids = Aids::default();
        self.actual = self.board_seen(self.orientation);
        self.cadence = self.settings.cadence;
        self.clock.stop(now);
        self.clock = ChessClock::for_cadence(self.settings.cadence);
        self.mismatch = None;
        self.paused = None;
        self.sync = false;
        self.command = None;
        self.note = None;
        self.hint_id = 0;
        effects
    }

    /// Whether the game is suspended.
    pub fn suspended(&self) -> bool {
        self.setting_up
    }

    /// Suspends the game (to set up a position, or while a phone app uses the board): the search
    /// stops, the clocks stop, the board is read without being interpreted.
    pub fn suspend(&mut self, now: Duration) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        effects.extend(self.stop_analysis());
        self.clock.stop(now);
        self.mismatch = None;
        self.paused = None;
        self.sync = false;
        self.setting_up = true;
        self.flush(effects)
    }

    /// During temporary exploration a physical trial move or takeback must never
    /// be scored when we leave setup, including after a browser disconnect.
    pub fn require_position_on_resume(&mut self) {
        if self.setting_up && matches!(self.phase, Phase::HumanToMove | Phase::EngineThinking) {
            self.sync = true;
        }
    }

    /// Ends a suspension without a new game: the game goes on where it was.
    pub fn resume(&mut self, now: Duration) -> Vec<Effect> {
        if !self.setting_up {
            return Vec::new();
        }
        self.setting_up = false;
        self.actual = self.board_seen(self.orientation);
        let mut effects = match self.phase {
            Phase::EngineThinking | Phase::HumanToMove => self.continue_play(now),
            _ => Vec::new(),
        };
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Starts a game from `start`, set up on the board seen with `orientation`; the player plays
    /// the side facing them.
    pub fn new_game_from(
        &mut self,
        start: Chess,
        orientation: Orientation,
        now: Duration,
    ) -> Vec<Effect> {
        self.setting_up = false;
        self.orientation = orientation;
        self.actual = self.board_seen(orientation);
        let human = match orientation {
            Orientation::WhiteBottom => Color::White,
            Orientation::BlackBottom => Color::Black,
        };
        let mut effects = self.start_from(start, human, now);
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// The player leaves the game, for `mode` (an analysis started for once, given up): it ends
    /// without a result, reported unfinished if moves were played; the board is then read as at
    /// start, the starting position making a game ready. Not during an online game.
    pub fn leave(&mut self, mode: Mode, now: Duration) -> Vec<Effect> {
        if self.remote && !matches!(self.phase, Phase::Over(_)) {
            return Vec::new();
        }
        let mut effects = self.cancel_search();
        effects.extend(self.stop_analysis());
        if self.unsaved() {
            effects.push(self.finished(None));
        }
        self.forget_record();
        self.clock.stop(now);
        self.setting_up = false;
        self.settings.mode = mode;
        self.remote = false;
        self.phase = Phase::WaitingForStart;
        self.game = Game::new();
        self.switches.clear();
        self.aids = Aids::default();
        if self.turned {
            self.take_other_side();
        }
        self.mismatch = None;
        self.paused = None;
        self.sync = false;
        self.command = None;
        self.hint_id = 0;
        // A lost board is read when it is back.
        if !self.lost
            && let Some(codes) = self.codes
        {
            effects.extend(self.board_changed(&codes, now));
        }
        self.flush(effects)
    }

    /// The game ends: the engine and the clock stop for good, and the game is saved.
    pub(super) fn game_over(&mut self, end: GameEnd, now: Duration) -> Vec<Effect> {
        // Online, no engine works: the opponent is the server's.
        let mut effects = if self.remote {
            Vec::new()
        } else {
            self.cancel_search()
        };
        effects.extend(self.stop_analysis());
        self.clock.stop(now);
        self.paused = None;
        self.engine_lost = false;
        self.phase = Phase::Over(end);
        self.announce(Announcement::GameOver(end));
        effects.push(self.finished(Some(end)));
        effects
    }

    /// Whether the player may switch sides: on their turn, against the engine.
    pub fn can_switch_sides(&self) -> bool {
        self.phase == Phase::HumanToMove
            && !self.remote
            && !self.setting_up
            && !self.watching()
            && !self.replaying()
    }

    /// The engine takes the player's side, and plays; the player has the other one. The pieces
    /// stay as they stand, and each colour keeps its clock.
    pub fn switch_sides(&mut self, now: Duration) -> Vec<Effect> {
        if !self.can_switch_sides() {
            return Vec::new();
        }
        let mut effects = self.cancel_search();
        self.switches.push(self.game.ply_count());
        self.aids.switched = true;
        self.take_other_side();
        effects.extend(self.continue_play(now));
        self.flush(effects)
    }

    pub(super) fn take_other_side(&mut self) {
        self.human = !self.human;
        self.turned = !self.turned;
    }

    /// The sides were switched just now: the engine's move that followed is not on the board
    /// yet.
    pub fn can_switch_back(&self) -> bool {
        matches!(
            self.phase,
            Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        ) && !self.remote
            && self.switches.last() == Some(&self.game.ply_count())
    }

    /// The player takes their side back: it is their turn again.
    pub fn switch_back(&mut self, now: Duration) -> Vec<Effect> {
        if !self.can_switch_back() {
            return Vec::new();
        }
        let mut effects = self.cancel_search();
        self.switches.pop();
        self.aids.switched = !self.switches.is_empty();
        self.take_other_side();
        effects.extend(self.continue_play(now));
        // The engine's move may be half made on the board.
        self.sync = true;
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Takes back to the human's previous turn; the board must then be set back. Not online.
    pub fn undo(&mut self, now: Duration) -> Vec<Effect> {
        if self.remote {
            return Vec::new();
        }
        let plies = match self.phase {
            Phase::WaitingForStart => return Vec::new(),
            Phase::EngineThinking | Phase::EngineMoveToPlay(_) | Phase::Replayed => 1,
            // Both sides are the player's.
            Phase::HumanToMove if self.watching() => 1,
            Phase::HumanToMove => 2,
            Phase::Over(_) if self.game.current().turn() == self.human => 2,
            Phase::Over(_) => 1,
        };
        // Before the game goes on: a replay says its next move once the board is right.
        self.sync = true;
        let mut effects = self.take_back(plies, now);
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    pub(super) fn start_game(&mut self, human: Color, now: Duration) -> Vec<Effect> {
        self.start_from(Chess::default(), human, now)
    }

    pub(super) fn start_from(&mut self, start: Chess, human: Color, now: Duration) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        effects.extend(self.stop_analysis());
        effects.extend(self.leave_interrupted());
        self.setting_up = false;
        self.remote = false;
        if self.unsaved() {
            effects.push(self.finished(None));
        }
        self.forget_record();
        self.game_id += 1;
        self.game = Game::from_position(start);
        self.human = human;
        self.turned = false;
        self.switches.clear();
        self.aids = Aids::default();
        self.cadence = self.settings.cadence;
        self.clock = ChessClock::for_cadence(self.settings.cadence);
        self.mismatch = None;
        self.paused = None;
        self.sync = false;
        self.set_note(Note::NewGame, now);
        self.announce(Announcement::NewGame);
        effects.extend(self.continue_play(now));
        effects
    }

    pub(super) fn after_move(&mut self, now: Duration) -> Vec<Effect> {
        let mover = !self.game.current().turn();
        if self.clock.running() == Some(mover) {
            self.clock.complete_move(now);
        } else if !self.remote && self.game.ply_count() == 1 && self.timed_play() {
            // The game's first move, made before any clock ran: it counts on the mover's clock
            // (its increment, a tournament's moves), without time spent.
            self.clock.start(mover, now);
            self.clock.complete_move(now);
        }
        // The end of a game replayed is said, the game neither over nor saved.
        if self.replaying() {
            if let Some(end) = self.game.end() {
                self.announce(Announcement::GameOver(end));
            }
            return self.continue_play(now);
        }
        if let Some(end) = self.game.end() {
            return self.game_over(end, now);
        }
        self.continue_play(now)
    }

    /// Hands the move to the side to move and starts its clock.
    pub(super) fn continue_play(&mut self, now: Duration) -> Vec<Effect> {
        self.engine_lost = false;
        let turn = self.game.current().turn();
        // A hint asked for in the position before is no longer one.
        self.hint_id = 0;
        if let Some(moves) = &self.replay {
            self.clock.stop(now);
            self.phase = match moves.get(self.game.ply_count()) {
                Some(&m) => Phase::EngineMoveToPlay(m),
                None => Phase::Replayed,
            };
            self.announce_replayed();
            return Vec::new();
        }
        if self.setting_up {
            // The engine and the clock wait for [`Session::resume`].
            self.clock.stop(now);
            self.phase = if self.watching() || turn == self.human {
                Phase::HumanToMove
            } else {
                Phase::EngineThinking
            };
            return Vec::new();
        }
        if self.timed_play() {
            self.start_clock(turn, now);
        } else {
            self.clock.stop(now);
        }
        if self.watching() {
            // The player plays both sides; the engine analyses.
            self.phase = Phase::HumanToMove;
            self.search_id += 1;
            self.analysis_id = self.search_id;
            vec![Effect::Analyze {
                id: self.analysis_id,
                position: self.game.current().clone(),
                history: self.game.positions().to_vec(),
            }]
        } else if turn == self.human {
            self.phase = Phase::HumanToMove;
            if self.settings.mode == Mode::Brain && !self.remote {
                // The engine thinks on the player's time: its next search starts from what
                // it found (Gaia keeps its table from one search to the next).
                self.search_id += 1;
                self.pondering = true;
                return vec![Effect::Ponder {
                    id: self.search_id,
                    position: self.game.current().clone(),
                    history: self.game.positions().to_vec(),
                }];
            }
            Vec::new()
        } else if self.remote {
            // The opponent's move comes from the server.
            self.phase = Phase::EngineThinking;
            Vec::new()
        } else {
            self.phase = Phase::EngineThinking;
            // Its search replaces the thinking on the player's time.
            self.pondering = false;
            self.search_id += 1;
            vec![Effect::Search {
                id: self.search_id,
                position: self.game.current().clone(),
                history: self.game.positions().to_vec(),
                limits: self.search_limits(now),
            }]
        }
    }

    pub(super) fn take_back(&mut self, plies: usize, now: Duration) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        self.clock.stop(now);
        let taken = self.game.undo(plies);
        self.aids.taken_back |= taken > 0;
        let played = self.game.ply_count();
        self.switches.retain(|&at| at <= played);
        self.set_note(Note::TakenBack(taken), now);
        self.announce(Announcement::TakenBack(taken));
        effects.extend(self.continue_play(now));
        effects
    }

    /// The game in progress, to save when the program stops (`None` without a move, or when
    /// the game is over and already reported).
    pub fn game_in_progress(&self) -> Option<FinishedGame> {
        self.unsaved().then(|| self.record(None))
    }

    /// The game as it is, over or not.
    pub fn game_so_far(&self) -> FinishedGame {
        self.record(match self.phase {
            Phase::Over(end) => Some(end),
            _ => None,
        })
    }

    /// The game in progress has moves to save: not one being replayed, nor one from a recorded
    /// game without a move of its own.
    pub(super) fn unsaved(&self) -> bool {
        !matches!(self.phase, Phase::Over(_) | Phase::WaitingForStart)
            && !self.replaying()
            && self.game.ply_count() > 0
            && !self.loaded.starts_with(self.game.moves())
    }

    pub(super) fn finished(&self, end: Option<GameEnd>) -> Effect {
        Effect::GameFinished(self.record(end))
    }

    pub(super) fn record(&self, end: Option<GameEnd>) -> FinishedGame {
        FinishedGame {
            id: self.game_id,
            game: self.game.clone(),
            human: self.human,
            switches: self.switches.clone(),
            aids: self.aids,
            recorded: !self.loaded.is_empty(),
            end,
            online: self.remote,
        }
    }

    /// Starts `color`'s clock once a move is played: a game made ready (the pieces set up, a new
    /// game) waits for its first move, whoever plays it; online, the server's clocks run as it
    /// says. While the board is lost or shown wrong (not online), once it is right.
    pub(super) fn start_clock(&mut self, color: Color, now: Duration) {
        if !self.remote && self.game.ply_count() == 0 {
            self.clock.stop(now);
            self.paused = None;
        } else if !self.remote && (self.lost || self.corrections().is_some()) {
            self.clock.stop(now);
            self.paused = Some(color);
        } else {
            self.clock.start(color, now);
        }
    }
}
