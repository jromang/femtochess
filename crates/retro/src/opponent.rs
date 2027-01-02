//! The engine every machine plays through. A machine says how it is played ([`Hands`]), what its
//! levels are and how a game begins on it ([`Program`]); [`Opponent`] keeps it in step with the
//! game and gives it the options they all share.

use std::fmt;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Duration;

use femtochess_engines::panel::{Failure, Panel};
use femtochess_engines::{Engine, EngineError, Limits, SearchResult, StopFlag};
use log::{info, warn};
use shakmaty::{Chess, Color, Move, Position, Square};

use crate::follow::{FollowError, Follower, Halt, Hands, Time, longest, take_up};
use crate::models::Catalogued;
use crate::rom::VerifiedSet;

/// A machine as an engine plays it: just switched on, its pieces in the starting position.
pub trait Program: Hands + Clone + Send + 'static {
    fn into_panel(self) -> Result<Box<dyn Panel>, Failure> {
        Err(Failure::Unsupported)
    }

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
    /// Why the last search gave no move, when the machine failed.
    failed: Option<FollowError>,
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
            failed: None,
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

    /// The machine's move in `position` after the game `history`, given `longest` seconds of its
    /// time.
    pub fn find_within(
        &mut self,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Move, FollowError> {
        let switched_on = switched_on(&mut self.fresh, &mut self.awake, &self.level, stop);
        let found = self
            .follower
            .find(switched_on, position, history, longest, stop)?;
        if position.is_legal(found) {
            Ok(found)
        } else {
            Err(FollowError::Misread)
        }
    }
}

/// What gives `fresh`, a machine woken once, at the start of a game at `level`.
fn switched_on<'a, M: Program>(
    fresh: &'a mut M,
    awake: &'a mut bool,
    level: &'a M::Level,
    stop: &'a dyn Fn() -> bool,
) -> impl FnOnce() -> Result<M, Halt> + 'a {
    move || {
        if !*awake {
            fresh.wake(stop)?;
            *awake = true;
        }
        let mut machine = fresh.clone();
        machine.begin(level.clone(), stop)?;
        Ok(machine)
    }
}

/// The failure as the game is told it.
#[inline(never)]
fn failure(why: FollowError) -> EngineError {
    if why.is_for_good() {
        EngineError::other_game(why)
    } else {
        EngineError::no_search(why)
    }
}

// Sharing this conversion also keeps logging and failure classification
// independent of the machine's representation of a level or a move.
#[inline(never)]
fn search_result(
    name: &str,
    failed: &mut Option<FollowError>,
    found: Result<Move, FollowError>,
) -> Option<SearchResult> {
    *failed = found.err().filter(|e| e.is_failure());
    if found == Err(FollowError::Illegal) {
        info!("{name}: {}: it gives up", FollowError::Illegal);
    }
    found.ok().map(|best| SearchResult {
        best,
        ponder: None,
        score: None,
    })
}

impl<M: Program> Engine for Opponent<M> {
    fn open_panel(&mut self, position: &Chess) -> Result<Box<dyn Panel>, Failure> {
        let machine = if let Some(machine) = self.follower.snapshot(position) {
            machine
        } else if position == &Chess::default() {
            switched_on(&mut self.fresh, &mut self.awake, &self.level, &|| false)()
                .map_err(|_| Failure::Halted)?
        } else {
            return Err(Failure::Position);
        };
        machine.into_panel()
    }

    fn name(&self) -> &str {
        self.name
    }

    /// `RealTime` ([`crate::follow::REAL_TIME`]) and `Level`, as the machine names its levels; a
    /// text that names none changes nothing.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        match self.fresh.level(value) {
            Some(level) if level != self.level => {
                self.level = level;
                self.follower.clear();
            }
            Some(_) => {}
            None => warn!("{}: no level is named {value:?}", self.name),
        }
    }

    fn new_game(&mut self) {
        self.follower.clear();
    }

    fn take_up(
        &mut self,
        history: &[Chess],
        side: Color,
        limits: &Limits,
    ) -> Result<(), EngineError> {
        let stop = || limits.stop.is_stopped();
        let Some(position) = history.last() else {
            return Ok(());
        };
        let longest = take_up::longest(limits, position);
        let switched_on = switched_on(&mut self.fresh, &mut self.awake, &self.level, &stop);
        self.follower
            .take_up(switched_on, history, side, longest, &stop)
            .map_err(failure)
    }

    fn idle(&mut self) -> Option<Duration> {
        self.follower.idle()
    }

    fn hurried_by(&mut self, hurry: &StopFlag) -> bool {
        self.follower.hurried_by(hurry)
    }

    fn failure(&self) -> Option<EngineError> {
        self.failed.map(failure)
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let stop = || limits.stop.is_stopped();
        let found = self.find_within(position, history, longest(limits, position), &stop);
        search_result(self.name, &mut self.failed, found)
    }
}

#[cfg(test)]
mod tests {
    use femtochess_test_support::warnings;

    use super::*;
    use crate::follow::{Clocked, Shown};

    #[derive(Clone, Copy, Debug)]
    struct Only;

    impl Catalogued for Only {
        const SETS: &'static [&'static str] = &["only"];

        fn of_set(set: &str) -> Option<Only> {
            (set == "only").then_some(Only)
        }
    }

    /// A machine whose searches all end so; without a reason, it plays its first legal move.
    #[derive(Clone, Debug)]
    struct Ends(Option<FollowError>);

    impl Clocked for Ends {
        fn run(&mut self, _: f64, _: &dyn Fn() -> bool) -> Result<(), Halt> {
            Ok(())
        }

        fn seconds(&self) -> f64 {
            0.0
        }
    }

    impl Hands for Ends {
        fn play(&mut self, _: &Chess, _: Move, _: &dyn Fn() -> bool) -> Result<(), Halt> {
            Ok(())
        }

        fn go(&mut self, _: &dyn Fn() -> bool) -> Result<(), Halt> {
            Ok(())
        }

        fn answer_within(
            &mut self,
            position: &Chess,
            _: f64,
            _: &dyn Fn() -> bool,
        ) -> Result<Shown, FollowError> {
            let m = position.legal_moves()[0];
            self.0.map_or(Ok(Shown { m, at: 0.0 }), Err)
        }
    }

    impl Program for Ends {
        type Model = Only;
        type Level = u8;

        fn level(&self, text: &str) -> Option<u8> {
            number_in(text, 1..=2)
        }

        fn first_level(&self) -> u8 {
            1
        }

        fn begin(&mut self, _: u8, _: &dyn Fn() -> bool) -> Result<(), Halt> {
            Ok(())
        }
    }

    /// The machine's answer to the starting position, and its failure.
    fn asked(machine: Ends, history: &[Chess]) -> (Option<SearchResult>, Option<EngineError>) {
        let mut opponent = Opponent::new("only", machine);
        let position = history.last().expect("a position");
        let found = opponent.go(position, history, &Limits::default());
        (found, opponent.failure())
    }

    /// A machine that fails says why: only one whose own program ends the game gives it up.
    #[test]
    fn a_machine_that_fails_does_not_give_the_game_up() {
        let start = [Chess::default()];
        let (found, failure) = asked(Ends(None), &start);
        assert!(found.is_some() && failure.is_none());
        for why in [
            FollowError::Halted(Halt::Crashed),
            FollowError::Halted(Halt::Refused),
            FollowError::Silent,
            FollowError::Misread,
        ] {
            let (found, failure) = asked(Ends(Some(why)), &start);
            assert_eq!(found, None);
            let Some(EngineError::NoSearch(cause)) = failure else {
                panic!("{why}: no failure");
            };
            assert_eq!(cause.downcast_ref(), Some(&why));
        }
        for why in [
            FollowError::Illegal,
            FollowError::Resigned,
            FollowError::Halted(Halt::Stopped),
        ] {
            let (found, failure) = asked(Ends(Some(why)), &start);
            assert!(found.is_none() && failure.is_none(), "{why}");
        }
    }

    /// A game that the machine cannot be given: from elsewhere, or with a move of its side that it
    /// does not find.
    #[test]
    fn a_game_that_cannot_be_followed_is_a_failure() {
        let mut game = vec![Chess::default()];
        for _ in 0..2 {
            let mut next = game[game.len() - 1].clone();
            let moves = next.legal_moves();
            next.play_unchecked(moves[moves.len() - 1]);
            game.push(next);
        }
        for (history, why) in [
            (&game[1..], FollowError::OtherStart),
            (&game[..], FollowError::OtherMove),
        ] {
            let (found, failure) = asked(Ends(None), history);
            assert_eq!(found, None);
            let Some(EngineError::OtherGame(cause)) = failure else {
                panic!("{why}: no failure");
            };
            assert_eq!(cause.downcast_ref(), Some(&why));
        }
    }

    /// A level that the machine does not have changes nothing, and is logged.
    #[test]
    fn a_level_the_machine_does_not_have_is_logged() {
        let mut opponent = Opponent::new("only", Ends(None));
        let ((), logged) = warnings(|| opponent.set_option("Level", "2"));
        assert_eq!((opponent.level, logged.len()), (2, 0));
        let ((), logged) = warnings(|| opponent.set_option("Level", "three"));
        assert_eq!((opponent.level, logged.len()), (2, 1));
    }
}
