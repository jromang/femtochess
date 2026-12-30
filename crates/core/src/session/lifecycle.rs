//! How a game starts, goes on, waits and ends, and the sides of its players.

use std::time::Duration;

use shakmaty::{Chess, Color, Position};

use super::play::{Kind, Play, Work};
use super::{Announcement, Effect, FinishedGame, Link, Note, Phase, Session, facing};
use crate::board::Orientation;
use crate::clock::Cadence;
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
        if let Some(m) = &mut self.play.mismatch
            && self.link != Link::Lost
            && !m.shown
            && now.saturating_sub(m.since) >= self.settings.mismatch_delay
        {
            m.shown = true;
            // Online, the server's clocks do not stop.
            if !self.play.remote() {
                self.play.paused = self.play.clock.running();
                self.play.clock.stop(now);
            }
            self.announce(Announcement::BoardWrong);
        }
        if let Some(loser) = self.play.clock.flagged(now).filter(|_| !self.play.remote()) {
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
        let mut effects = self.start_from(Chess::default(), human, now);
        self.play.sync = true;
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    pub fn browser_opponent(&self) -> bool {
        self.play.kind == Kind::Browser
    }

    pub fn two_players(&self) -> bool {
        self.play.kind == Kind::Pair
    }

    /// A shared board uses the same move detection and clocks for both colours.
    pub fn pair_game(&mut self, human: Color, now: Duration) -> Vec<Effect> {
        if self.play.online() || self.browser_opponent() {
            return Vec::new();
        }
        let mut effects = self.begin(Play::new(
            Kind::Pair,
            Game::new(),
            human,
            self.settings.cadence,
        ));
        self.settings.mode = Mode::Normal;
        self.set_note(Note::NewGame, now);
        self.announce(Announcement::NewGame);
        self.play.sync = true;
        effects.extend(self.continue_play(now));
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// The board player faces a human who plays the other colour from a browser.
    pub fn invite_browser(&mut self, human: Color, now: Duration) -> Vec<Effect> {
        if self.play.online() || self.suspended || self.watching() || self.replaying() {
            return Vec::new();
        }
        let mut effects = self.begin_recorded(Kind::Browser, &Game::new(), 0, human);
        self.play.human = human;
        self.play.turned = human != facing(self.orientation);
        self.set_note(Note::NewGame, now);
        self.announce(Announcement::NewGame);
        effects.extend(self.continue_play(now));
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
        if game.end().is_some() || self.play.online() {
            return Vec::new();
        }
        let mut effects = self.begin_recorded(Kind::Local, game, game.ply_count(), human);
        self.orientation = orientation;
        self.actual = self.board_seen(orientation);
        self.play.human = human;
        self.play.turned = human != facing(orientation);
        self.settings.mode = mode;
        self.set_note(Note::NewGame, now);
        self.announce(Announcement::NewGame);
        effects.extend(self.continue_play(now));
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Whether the game is suspended.
    pub fn suspended(&self) -> bool {
        self.suspended
    }

    /// Suspends the game (to set up a position, or while a phone app uses the board): the search
    /// stops, the clocks stop, the board is read without being interpreted.
    pub fn suspend(&mut self, now: Duration) -> Vec<Effect> {
        let effects = self.stop_engine();
        self.play.clock.stop(now);
        self.play.mismatch = None;
        self.play.paused = None;
        self.play.sync = false;
        self.suspended = true;
        self.flush(effects)
    }

    /// During temporary exploration a physical trial move or takeback must never
    /// be scored when we leave setup, including after a browser disconnect.
    pub fn require_position_on_resume(&mut self) {
        if self.suspended && matches!(self.play.phase, Phase::HumanToMove | Phase::EngineThinking) {
            self.play.sync = true;
        }
    }

    /// Ends a suspension without a new game: the game goes on where it was.
    pub fn resume(&mut self, now: Duration) -> Vec<Effect> {
        if !self.suspended {
            return Vec::new();
        }
        self.suspended = false;
        self.actual = self.board_seen(self.orientation);
        let mut effects = match self.play.phase {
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
        self.orientation = orientation;
        self.actual = self.board_seen(orientation);
        let mut effects = self.start_from(start, facing(orientation), now);
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// The player leaves the game, for `mode` (an analysis started for once, given up): it ends
    /// without a result, reported unfinished if moves were played; the board is then read as at
    /// start, the starting position making a game ready. Not during an online game.
    pub fn leave(&mut self, mode: Mode, now: Duration) -> Vec<Effect> {
        if self.play.online() {
            return Vec::new();
        }
        let mut effects = self.stop_engine();
        self.settings.mode = mode;
        // The player's side is the one facing them again.
        let awaited = Play::awaited(self.facing(), self.settings.cadence);
        effects.extend(self.put_away(awaited));
        // A lost board is read when it is back.
        if self.link != Link::Lost
            && let Some(codes) = self.codes
        {
            effects.extend(self.board_changed(&codes, now));
        }
        self.flush(effects)
    }

    /// The game ends: the engine and the clock stop for good, and the game is saved.
    pub(super) fn game_over(&mut self, end: GameEnd, now: Duration) -> Vec<Effect> {
        let mut effects = self.stop_engine();
        self.play.clock.stop(now);
        self.play.paused = None;
        self.play.phase = Phase::Over(end);
        self.announce(Announcement::GameOver(end));
        effects.push(self.finished(Some(end)));
        effects
    }

    /// Whether the player may switch sides: on their turn, against the engine.
    pub fn can_switch_sides(&self) -> bool {
        self.play.phase == Phase::HumanToMove
            && !self.two_players()
            && !self.play.remote()
            && !self.browser_opponent()
            && !self.suspended
            && !self.watching()
            && !self.replaying()
    }

    /// The engine takes the player's side, and plays; the player has the other one. The pieces
    /// stay as they stand, and each colour keeps its clock.
    pub fn switch_sides(&mut self, now: Duration) -> Vec<Effect> {
        if !self.can_switch_sides() {
            return Vec::new();
        }
        let mut effects = self.stop_engine();
        self.play.switches.push(self.play.game.ply_count());
        self.play.switch_credit = None;
        self.play.aids.switched = true;
        self.take_other_side();
        effects.extend(self.continue_play(now));
        self.flush(effects)
    }

    pub(super) fn take_other_side(&mut self) {
        self.play.human = !self.play.human;
        self.play.turned = !self.play.turned;
    }

    /// The sides were switched just now: the engine's move that followed is not on the board
    /// yet.
    pub fn can_switch_back(&self) -> bool {
        matches!(
            self.play.phase,
            Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        ) && !self.play.remote()
            && self.play.switches.last() == Some(&self.play.game.ply_count())
    }

    /// The player takes their side back: it is their turn again.
    pub fn switch_back(&mut self, now: Duration) -> Vec<Effect> {
        if !self.can_switch_back() {
            return Vec::new();
        }
        let mut effects = self.stop_engine();
        self.play.switches.pop();
        if let Some(credit) = self.play.switch_credit.take() {
            self.play.clock.withdraw_credit(credit);
        }
        self.play.aids.switched = !self.play.switches.is_empty();
        self.take_other_side();
        effects.extend(self.continue_play(now));
        // The engine's move may be half made on the board.
        self.play.sync = true;
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Takes back to the human's previous turn; the board must then be set back. Not online.
    pub fn undo(&mut self, now: Duration) -> Vec<Effect> {
        self.undo_with(true, now)
    }

    /// The same for a player who moves without an e-board: there are no pieces to set back.
    pub fn undo_without_board(&mut self, now: Duration) -> Vec<Effect> {
        self.undo_with(false, now)
    }

    fn undo_with(&mut self, board: bool, now: Duration) -> Vec<Effect> {
        if self.play.remote() || self.browser_opponent() {
            return Vec::new();
        }
        let plies = match self.play.phase {
            Phase::WaitingForStart => return Vec::new(),
            Phase::EngineThinking | Phase::EngineMoveToPlay(_) | Phase::Replayed => 1,
            // Both sides are the player's.
            Phase::HumanToMove if self.watching() || self.two_players() => 1,
            Phase::HumanToMove => 2,
            Phase::Over(_)
                if !self.two_players() && self.play.game.current().turn() == self.play.human =>
            {
                2
            }
            Phase::Over(_) => 1,
        };
        // Before the game goes on: a replay says its next move once the board is right.
        self.play.sync = true;
        let mut effects = self.take_back(plies, now);
        if !board {
            self.show(self.expected_board());
        }
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Takes back the player's move that the opponent has not answered: they said another one, and
    /// were misheard. No help to them, unlike [`Session::undo`].
    pub fn unhear(&mut self, now: Duration) -> Vec<Effect> {
        if self.play.phase != Phase::EngineThinking || self.play.remote() {
            return Vec::new();
        }
        let aids = self.play.aids;
        let effects = self.undo_without_board(now);
        self.play.aids = aids;
        effects
    }

    /// The player gives up a local game.
    pub fn resign(&mut self, now: Duration) -> Vec<Effect> {
        let side = if self.two_players() {
            self.play.game.current().turn()
        } else {
            self.play.human
        };
        self.end_by_player(Some(!side), now)
    }

    /// The player has the local game drawn, as with the two kings in the centre of an e-board.
    pub fn agree_draw(&mut self, now: Duration) -> Vec<Effect> {
        self.end_by_player(None, now)
    }

    fn end_by_player(&mut self, winner: Option<Color>, now: Duration) -> Vec<Effect> {
        let local = !self.play.remote() && !self.replaying() && !self.watching();
        if !local || self.pending.is_some() || !self.play.playing() {
            return Vec::new();
        }
        let effects = self.declare(winner, now);
        self.flush(effects)
    }

    pub(super) fn start_from(&mut self, start: Chess, human: Color, now: Duration) -> Vec<Effect> {
        let game = Game::from_position(start);
        let mut effects = self.begin(Play::new(Kind::Local, game, human, self.settings.cadence));
        self.set_note(Note::NewGame, now);
        self.announce(Announcement::NewGame);
        effects.extend(self.continue_play(now));
        effects
    }

    /// Leaves the game in progress for `play`: every game starts here, and keeps nothing of the
    /// last one.
    pub(super) fn begin(&mut self, play: Play) -> Vec<Effect> {
        let mut effects = self.stop_engine();
        effects.extend(self.leave_interrupted());
        effects.extend(self.put_away(play));
        self.game_id += 1;
        effects
    }

    /// The game in progress reported unfinished, if it has moves to save, and `play` in its place.
    fn put_away(&mut self, play: Play) -> Option<Effect> {
        let left = self.unsaved().then(|| self.finished(None));
        self.play = play;
        self.suspended = false;
        left
    }

    /// Begins with the first `plies` moves of `game`, a recorded one, read from the side closest to
    /// the board, else `human`'s.
    pub(super) fn begin_recorded(
        &mut self,
        kind: Kind,
        game: &Game,
        plies: usize,
        human: Color,
    ) -> Vec<Effect> {
        let mut game = game.clone();
        game.undo(game.ply_count().saturating_sub(plies));
        self.orientation = self.closest_orientation(game.current().board(), human);
        self.actual = self.board_seen(self.orientation);
        self.note = None;
        let loaded = game.moves().to_vec();
        self.begin(Play {
            loaded,
            sync: true,
            ..Play::new(kind, game, facing(self.orientation), self.settings.cadence)
        })
    }

    pub(super) fn complete_clock(&mut self, ply: usize, now: Duration) {
        self.play.switch_credit = if self.play.switches.last() == Some(&ply) {
            self.play.clock.before_credit(now)
        } else {
            None
        };
        self.play.clock.complete_move(now);
    }

    pub(super) fn after_move(&mut self, now: Duration) -> Vec<Effect> {
        let mover = !self.play.game.current().turn();
        if self.play.clock.running() == Some(mover) {
            self.complete_clock(self.play.game.ply_count() - 1, now);
        } else if !self.play.remote()
            && self.play.game.ply_count() == 1
            && self.timed_play()
            && self.play.clock.moves_made(mover) == 0
        {
            // The game's first move, made before any clock ran: it counts on the mover's clock
            // (its increment, a tournament's moves), without time spent.
            self.play.clock.start(mover, now);
            self.complete_clock(0, now);
        }
        // The end of a game replayed is said, the game neither over nor saved.
        if self.replaying() {
            if let Some(end) = self.play.game.end() {
                self.announce(Announcement::GameOver(end));
            }
            return self.continue_play(now);
        }
        if let Some(end) = self.play.game.end() {
            return self.game_over(end, now);
        }
        self.continue_play(now)
    }

    /// Hands the move to the side to move and starts its clock.
    pub(super) fn continue_play(&mut self, now: Duration) -> Vec<Effect> {
        self.play.book = super::book::BookTurn::None;
        let turn = self.play.game.current().turn();
        // A hint asked for in the position before is no longer one.
        self.play.hint = None;
        if let Kind::Replay(moves) = &self.play.kind {
            self.play.clock.stop(now);
            self.play.phase = match moves.get(self.play.game.ply_count()) {
                Some(&m) => Phase::EngineMoveToPlay(m),
                None => Phase::Replayed,
            };
            self.announce_replayed();
            return Vec::new();
        }
        if self.suspended {
            // The engine and the clock wait for [`Session::resume`].
            self.play.clock.stop(now);
            self.play.phase = if self.two_players() || self.watching() || turn == self.play.human {
                Phase::HumanToMove
            } else {
                Phase::EngineThinking
            };
            return Vec::new();
        }
        // The engine is not on its clock while it takes up the game.
        let takes_up = !self.two_players()
            && !self.play.followed
            && !self.watching()
            && !self.play.remote()
            && !self.browser_opponent();
        if self.timed_play() && !(takes_up && turn != self.play.human) {
            self.start_clock(turn, now);
        } else {
            self.play.clock.stop(now);
        }
        if self.two_players() {
            self.play.phase = Phase::HumanToMove;
            self.play.work = Work::Idle;
            Vec::new()
        } else if self.watching() {
            // The player plays both sides; the engine analyses, and misses the moves of its own.
            self.play.phase = Phase::HumanToMove;
            self.play.followed = self.play.game.ply_count() == 0;
            let id = self.next_request();
            self.play.work = Work::Analysis(id);
            vec![Effect::Analyze {
                id,
                position: self.play.game.current().clone(),
                history: self.play.game.positions().to_vec(),
            }]
        } else if turn == self.play.human {
            self.play.phase = Phase::HumanToMove;
            self.play.work = Work::Idle;
            if self.settings.mode == Mode::Brain && !self.play.remote() && !self.browser_opponent()
            {
                // The engine thinks on the player's time: its next search starts from what
                // it found (Gaia keeps its table from one search to the next).
                let id = self.next_request();
                self.play.work = Work::Ponder;
                return vec![Effect::Ponder {
                    id,
                    position: self.play.game.current().clone(),
                    history: self.play.game.positions().to_vec(),
                }];
            }
            if takes_up {
                // Ready sooner for its move. Nobody waits for it now: as when it ponders.
                let id = self.next_request();
                self.play.work = Work::Ponder;
                return vec![self.take_up_effect(id, now)];
            }
            Vec::new()
        } else if self.play.remote() || self.browser_opponent() {
            // The opponent supplies their move over the network.
            self.play.phase = Phase::EngineThinking;
            Vec::new()
        } else {
            self.play.phase = Phase::EngineThinking;
            if takes_up {
                self.play.paused = None;
                let id = self.next_request();
                self.play.work = Work::TakeUp(id);
                return vec![self.take_up_effect(id, now)];
            }
            // Its search replaces the thinking on the player's time.
            let id = self.next_request();
            self.play.work = Work::Search(id);
            vec![Effect::Search {
                id,
                position: self.play.game.current().clone(),
                history: self.play.game.positions().to_vec(),
                limits: self.search_limits(now),
            }]
        }
    }

    fn take_up_effect(&self, id: u64, now: Duration) -> Effect {
        Effect::TakeUp {
            id,
            history: self.play.game.positions().to_vec(),
            engine: !self.play.human,
            limits: self.search_limits(now),
        }
    }

    pub(super) fn take_back(&mut self, plies: usize, now: Duration) -> Vec<Effect> {
        let mut effects = self.stop_engine();
        self.play.clock.stop(now);
        let taken = self.play.game.undo(plies);
        self.play.aids.taken_back |= taken > 0;
        let played = self.play.game.ply_count();
        self.play.switches.retain(|&at| at <= played);
        self.play.switch_credit = None;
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
        self.record(match self.play.phase {
            Phase::Over(end) => Some(end),
            _ => None,
        })
    }

    /// The game in progress has moves to save: not one being replayed, nor one from a recorded
    /// game without a move of its own.
    pub(super) fn unsaved(&self) -> bool {
        !matches!(self.play.phase, Phase::Over(_) | Phase::WaitingForStart)
            && !self.replaying()
            && self.play.game.ply_count() > 0
            && !self.play.loaded.starts_with(self.play.game.moves())
    }

    pub(super) fn finished(&self, end: Option<GameEnd>) -> Effect {
        Effect::GameFinished(self.record(end))
    }

    pub(super) fn record(&self, end: Option<GameEnd>) -> FinishedGame {
        FinishedGame {
            id: self.game_id,
            game: self.play.game.clone(),
            human: self.play.human,
            switches: self.play.switches.clone(),
            aids: self.play.aids,
            recorded: !self.play.loaded.is_empty(),
            end,
            online: self.play.remote() || self.browser_opponent(),
            two_players: self.two_players(),
        }
    }

    /// Starts `color`'s clock once a move is played: a game made ready (the pieces set up, a new
    /// game) waits for its first move, whoever plays it; online, the server's clocks run as it
    /// says. While the board is lost or shown wrong (not online), once it is right.
    pub(super) fn start_clock(&mut self, color: Color, now: Duration) {
        if !self.play.remote() && self.play.game.ply_count() == 0 {
            self.play.clock.stop(now);
            self.play.paused = None;
        } else if !self.play.remote() && (self.link == Link::Lost || self.corrections().is_some()) {
            self.play.clock.stop(now);
            self.play.paused = Some(color);
        } else {
            self.play.clock.start(color, now);
        }
    }
}
