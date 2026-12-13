//! The engine interface and the engines behind it.
//!
//! An engine searches on the caller's thread and returns when done; [`worker::EngineWorker`]
//! runs one on its own thread. Stopping goes through the [`StopFlag`] in [`Limits`], which the
//! engine polls (a `stop(&mut self)` method could not be called during a search).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use shakmaty::{Chess, Move};

pub mod polyglot;
pub mod provisional;
pub mod worker;

/// Asks a running search to stop; cheap to clone and share across threads.
#[derive(Clone, Debug, Default)]
pub struct StopFlag(Arc<AtomicBool>);

impl StopFlag {
    pub fn new() -> StopFlag {
        StopFlag::default()
    }

    /// Asks the search to stop as soon as it can.
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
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
}

/// The result of a search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub best: Move,
    pub ponder: Option<Move>,
    pub score: Option<Score>,
}

/// A chess engine.
pub trait Engine: Send {
    /// The name shown to the player.
    fn name(&self) -> &str;

    /// Sets an engine-specific option.
    fn set_option(&mut self, _name: &str, _value: &str) {}

    /// Forgets anything kept from the previous game.
    fn new_game(&mut self) {}

    /// Searches `position`; `history` holds the game's positions, oldest first, the current one
    /// last (human-like engines need it). Returns `None` when there is no legal move.
    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult>;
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

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        (**self).go(position, history, limits)
    }
}
