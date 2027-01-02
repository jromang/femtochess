//! The engine interface and the engines behind it.
//!
//! An engine searches on the caller's thread and returns when done; [`worker::EngineWorker`]
//! runs one on its own thread, and can build it there. Stopping goes through the [`StopFlag`] in [`Limits`], which the
//! engine polls (a `stop(&mut self)` method could not be called during a search).

use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use femtochess_polyglot::{BookReplies, BookShare};
use shakmaty::{Chess, Color, Move};

pub mod panel;
pub mod polyglot;
pub mod provisional;
pub mod uci;
pub mod worker;

/// Asks a running search to stop; cheap to clone and share across threads.
#[derive(Clone, Debug, Default)]
pub struct StopFlag {
    raised: Arc<AtomicBool>,
    /// Another flag that raises this one too.
    with: Option<Arc<AtomicBool>>,
}

impl StopFlag {
    pub fn new() -> StopFlag {
        StopFlag::default()
    }

    /// Asks the search to stop as soon as it can.
    pub fn stop(&self) {
        self.raised.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        let raised = |flag: &Arc<AtomicBool>| flag.load(Ordering::Relaxed);
        raised(&self.raised) || self.with.as_ref().is_some_and(raised)
    }

    /// This flag, raised by `other` too.
    #[must_use]
    pub fn or(&self, other: &StopFlag) -> StopFlag {
        StopFlag {
            raised: self.raised.clone(),
            with: Some(other.raised.clone()),
        }
    }
}

/// Search limits.
#[derive(Clone, Debug, Default)]
pub struct Limits {
    /// Time to spend on the move, if limited.
    pub movetime: Option<Duration>,
    /// Search to this depth.
    pub depth: Option<u32>,
    /// Search this many nodes.
    pub nodes: Option<u64>,
    /// Both clocks, for an engine that manages its time.
    pub clock: Option<Clock>,
    /// Search until stopped (an analysis).
    pub infinite: bool,
    /// Set from outside to stop the search early.
    pub stop: StopFlag,
}

/// Both clocks as the engine starts its move (UCI's wtime, btime, winc, binc, movestogo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub white: Duration,
    pub black: Duration,
    pub increment: Duration,
    /// Moves left before the next time period.
    pub moves_to_go: Option<u32>,
}

/// An evaluation from the side to move's point of view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Score {
    Centipawns(i32),
    /// Mate in this many moves (negative: being mated).
    Mate(i32),
    /// The endgame tables' verdict: `wdl` 2 a win, 1 a win the fifty-move rule spoils, 0 a
    /// draw, −1 a loss it saves, −2 a loss; `dtz` the plies to the next capture or pawn move.
    Tablebase {
        wdl: i8,
        dtz: Option<u32>,
    },
}

/// One line of an analysis: its score and its moves from the analysed position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub score: Option<Score>,
    pub moves: Vec<Move>,
}

/// What an analysis sees so far: its depth and its best lines, the best first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Analysis {
    pub depth: u32,
    pub lines: Vec<Line>,
}

/// The result of a search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub best: Move,
    pub ponder: Option<Move>,
    pub score: Option<Score>,
}

/// The source travels with the answer, even if the book changes before the player sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Calculated(SearchResult),
    Book(BookReplies),
}

impl Choice {
    pub fn best(&self) -> Move {
        match self {
            Self::Calculated(result) => result.best,
            Self::Book(line) => line.selected().best,
        }
    }

    pub fn book(&self) -> Option<BookShare> {
        match self {
            Self::Calculated(_) => None,
            Self::Book(line) => Some(line.selected().share),
        }
    }

    pub fn result(self) -> SearchResult {
        match self {
            Self::Calculated(result) => result,
            Self::Book(line) => SearchResult {
                best: line.selected().best,
                ponder: None,
                score: None,
            },
        }
    }
}

pub type Reporter<'a> = &'a mut (dyn FnMut(Analysis) + Send + 'a);

/// What made an engine fail, in the engine's own terms.
pub type Cause = Arc<dyn Error + Send + Sync>;

/// An engine that failed, as opposed to one that has no move to give.
#[derive(Clone, Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EngineError {
    /// The computer it runs on does not answer.
    #[error("no answer: {0}")]
    Unreachable(#[source] Cause),
    /// It could not search, on this device.
    #[error("no search: {0}")]
    NoSearch(#[source] Cause),
    /// It cannot go on with this game, which it did not play from the start.
    #[error("another game: {0}")]
    OtherGame(#[source] Cause),
}

impl EngineError {
    pub fn unreachable(cause: impl Into<Box<dyn Error + Send + Sync>>) -> EngineError {
        EngineError::Unreachable(cause.into().into())
    }

    pub fn no_search(cause: impl Into<Box<dyn Error + Send + Sync>>) -> EngineError {
        EngineError::NoSearch(cause.into().into())
    }

    pub fn other_game(cause: impl Into<Box<dyn Error + Send + Sync>>) -> EngineError {
        EngineError::OtherGame(cause.into().into())
    }
}

/// A chess engine.
pub trait Engine: Send {
    fn open_panel(&mut self, _position: &Chess) -> Result<Box<dyn panel::Panel>, panel::Failure> {
        Err(panel::Failure::Unsupported)
    }

    /// The name shown to the player.
    fn name(&self) -> &str;

    /// Sets an engine-specific option.
    fn set_option(&mut self, _name: &str, _value: &str) {}

    /// Forgets anything kept from the previous game.
    fn new_game(&mut self) {}

    /// Takes up the game `history`, with `side` its own, that it did not play so far: a vintage
    /// machine has to go through it, which may take minutes. The limits are the game's. What it
    /// did is kept when their stop ends it. By default there is nothing to do: an engine that
    /// searches a position needs no more.
    fn take_up(
        &mut self,
        _history: &[Chess],
        _side: Color,
        _limits: &Limits,
    ) -> Result<(), EngineError> {
        Ok(())
    }

    /// Works for a moment while no search runs (a vintage machine switched on during the
    /// player's turn, as the original is); how long until it wants to again, or `None` when it
    /// has nothing to do (the default). [`worker::EngineWorker`] calls it between two requests.
    fn idle(&mut self) -> Option<Duration> {
        None
    }

    /// The next search's "move now": raised while it runs, the player wants its move at once.
    /// Whether the engine looks at it itself (a vintage machine has its own key pressed); by
    /// default no: its search is stopped, and gives what it found so far.
    fn hurried_by(&mut self, _hurry: &StopFlag) -> bool {
        false
    }

    /// Searches `position`; `history` holds the game's positions, oldest first, the current one
    /// last (human-like engines need it). Returns `None` when there is no legal move, when the
    /// engine gives up (a historical program resigns), when the search was stopped before any
    /// result, and when the engine failed, which [`Engine::failure`] then tells.
    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult>;

    /// Only a layer that actually selects a book entry can vouch for a book move.
    fn choose(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: Option<Reporter<'_>>,
    ) -> Option<Choice> {
        match report {
            Some(report) => self.go_reporting(position, history, limits, report),
            None => self.go(position, history, limits),
        }
        .map(Choice::Calculated)
    }

    /// Why the last search gave no move, when it is the engine that failed: the game then waits
    /// for it, where an engine that gives up loses. By default, an engine does not fail.
    fn failure(&self) -> Option<EngineError> {
        None
    }

    /// Searches `position` as [`Engine::go`] does, its book and its tables included, telling
    /// `report` what it sees as it goes deeper (its best line): the tutor reads the score of the
    /// position after the player's move from the opponent's own search. By default, a search that
    /// tells nothing.
    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        _report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.go(position, history, limits)
    }

    /// The moves a player rated `rating` plays in `position` against an opponent rated
    /// `opponent`, each with its probability, the most likely first: a human-like engine's
    /// policy (Maia's), which the tutor shows as the share of players who play a move. None for
    /// the other engines (the default), or when `stop` is raised before it is done.
    fn policy(
        &mut self,
        _position: &Chess,
        _history: &[Chess],
        _rating: u32,
        _opponent: u32,
        _stop: &StopFlag,
    ) -> Option<Vec<(Move, f32)>> {
        None
    }

    /// Analyses `position` within `limits` (until stopped if they are infinite), telling
    /// `report` what it sees as it goes deeper, its `lines` best lines. `report` may be called
    /// from a thread of the engine's own while it searches on the caller's (Gaia reads its lines
    /// on a small thread, its search keeping the caller's stack). By default, one search,
    /// reported once.
    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        _lines: usize,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        let result = self.go(position, history, limits)?;
        report(single_line(&result));
        Some(result)
    }
}

// Keep the fallback report out of each engine's vtable implementation.
#[inline(never)]
fn single_line(result: &SearchResult) -> Analysis {
    Analysis {
        depth: 0,
        lines: vec![Line {
            score: result.score,
            moves: std::iter::once(result.best).chain(result.ponder).collect(),
        }],
    }
}

impl<E: Engine + ?Sized> Engine for Box<E> {
    fn name(&self) -> &str {
        (**self).name()
    }

    fn set_option(&mut self, name: &str, value: &str) {
        (**self).set_option(name, value);
    }

    fn new_game(&mut self) {
        (**self).new_game();
    }

    fn take_up(
        &mut self,
        history: &[Chess],
        side: Color,
        limits: &Limits,
    ) -> Result<(), EngineError> {
        (**self).take_up(history, side, limits)
    }

    fn idle(&mut self) -> Option<Duration> {
        (**self).idle()
    }

    fn open_panel(&mut self, position: &Chess) -> Result<Box<dyn panel::Panel>, panel::Failure> {
        (**self).open_panel(position)
    }

    fn hurried_by(&mut self, hurry: &StopFlag) -> bool {
        (**self).hurried_by(hurry)
    }

    fn failure(&self) -> Option<EngineError> {
        (**self).failure()
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        (**self).go(position, history, limits)
    }

    fn choose(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: Option<Reporter<'_>>,
    ) -> Option<Choice> {
        (**self).choose(position, history, limits, report)
    }

    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        (**self).go_reporting(position, history, limits, report)
    }

    fn policy(
        &mut self,
        position: &Chess,
        history: &[Chess],
        rating: u32,
        opponent: u32,
        stop: &StopFlag,
    ) -> Option<Vec<(Move, f32)>> {
        (**self).policy(position, history, rating, opponent, stop)
    }

    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        (**self).analyze(position, history, limits, lines, report)
    }
}
