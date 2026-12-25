//! The engine every machine plays through. A machine says how it is played ([`Hands`]), what its
//! levels are and how a game begins on it ([`Program`]); [`Opponent`] keeps it in step with the
//! game and gives it the options they all share.

use std::fmt;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Duration;

use femtochess_engines::{Engine, Limits, SearchResult, StopFlag};
use shakmaty::{Chess, Move, Position, Square};

use crate::follow::{Follower, Halt, Hands, Time, longest};
use crate::models::Catalogued;
use crate::rom::VerifiedSet;

/// A machine as an engine plays it: just switched on, its pieces in the starting position.
pub trait Program: Hands + Send + 'static {
    /// The models of the machine's family.
    type Model: Catalogued;
    /// A level, as the hands set it on the machine.
    type Level: Clone + PartialEq + Send;

    /// The level that the engine's `Level` option names with `text`; `None` if the machine has no
    /// such level.
    fn level(&self, text: &str) -> Option<Self::Level>;

    /// The level before any is asked for.
    fn first_level(&self) -> Self::Level;

    /// Runs what the machine does once when it is switched on, if that takes too long to go
    /// through again for each game: every game then begins from a copy of the machine after it.
    fn wake(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }

    /// Begins a game at `level`: the machine then waits for White's move, or for its key to play.
    fn begin(&mut self, level: Self::Level, stop: &dyn Fn() -> bool) -> Result<(), Halt>;

    /// Puts `cartridge` in the machine's socket, before it is switched on; whether it has one.
    fn insert(&mut self, _cartridge: &VerifiedSet) -> bool {
        false
    }
}

/// The number `text` names, if it is one of `levels`: many machines number their levels.
pub(crate) fn number_in(text: &str, levels: RangeInclusive<u8>) -> Option<u8> {
    text.trim().parse().ok().filter(|n| levels.contains(n))
}

/// The square `text` names: others have a level on each square of the board.
pub(crate) fn square_named(text: &str) -> Option<Square> {
    text.trim().to_ascii_lowercase().parse().ok()
}

/// A machine playing the side to move, kept in step with the game.
#[derive(Clone)]
pub struct Opponent<M: Program> {
    name: &'static str,
    /// The machine that each game begins from a copy of.
    fresh: M,
    /// [`Program::wake`] has run on it.
    awake: bool,
    level: M::Level,
    follower: Follower<M>,
}

impl<M: Program> fmt::Debug for Opponent<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Opponent")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl<M: Program> Opponent<M> {
    /// The engine shown as `name`, on `machine` just switched on, at its first level.
    pub fn new(name: &'static str, machine: M) -> Opponent<M> {
        Opponent {
            name,
            level: machine.first_level(),
            fresh: machine,
            awake: false,
            follower: Follower::default(),
        }
    }

    /// The wall clock the machine keeps in step with in real time (the host's by default; a
    /// test's).
    pub fn set_time(&mut self, time: Arc<dyn Time>) {
        self.follower.set_time(time);
    }

    /// The machine switched on during the player's turn: its time (seconds), if it is live.
    pub fn live_seconds(&self) -> Option<f64> {
        self.follower.live_seconds()
    }

    /// The machine's move in `position` after the game `history`; `None` if it cannot follow the
    /// game, shows no move within `longest` seconds of its time, or was stopped.
    pub fn find_within(
        &mut self,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        let (fresh, awake, level) = (&mut self.fresh, &mut self.awake, &self.level);
        let switched_on = || {
            if !*awake {
                fresh.wake(stop)?;
                *awake = true;
            }
            let mut machine = fresh.clone();
            machine.begin(level.clone(), stop)?;
            Ok(machine)
        };
        self.follower
            .find(switched_on, position, history, longest, stop)
            // A display misread is no move.
            .filter(|&found| position.is_legal(found))
    }
}

impl<M: Program> Engine for Opponent<M> {
    fn name(&self) -> &str {
        self.name
    }

    /// `RealTime` ([`crate::follow::REAL_TIME`]) and `Level`, as the machine names its levels; a
    /// text that names none changes nothing.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if name.eq_ignore_ascii_case("level")
            && let Some(level) = self.fresh.level(value)
            && level != self.level
        {
            self.level = level;
            self.follower.clear();
        }
    }

    fn new_game(&mut self) {
        self.follower.clear();
    }

    fn idle(&mut self) -> Option<Duration> {
        self.follower.idle()
    }

    fn hurried_by(&mut self, hurry: &StopFlag) -> bool {
        self.follower.hurried_by(hurry)
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let stop = || limits.stop.is_stopped();
        let best = self.find_within(position, history, longest(limits, position), &stop)?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}
