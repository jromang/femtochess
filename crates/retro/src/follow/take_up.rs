//! A game taken up again: the machine is switched on at the starting position, and has to make its
//! own moves of the game once more, since nobody can make them for it.
//!
//! It thinks over each of them. The machines are deterministic, but a move also depends on when
//! the player's was entered: many draw their book's moves from a counter that runs while they wait,
//! and those with a permanent brain have thought meanwhile. When the machine finds another move, it
//! goes back to a copy from before the player's move and waits a little longer before it is entered
//! ([`WAITS`]), or is asked for its move before the end of its thinking ([`SHARES`]): the game's
//! move is often one that it held for a time. In a survey of all the programs, half of the live
//! games were found again without this, nineteen in twenty with it. The rest are of machines that had
//! thought long on the player's time.

#[cfg(test)]
mod tests;

use femtochess_engines::Limits;
use shakmaty::{Chess, Color, Move, Position};

use super::{
    FollowError, Follower, Halt, Hands, Known, Live, PROMPT, Speed, move_between, with_search,
};

/// The longest a machine may think on a move of a game taken up, when its level sets no time a move
/// (seconds of its time): it showed that move in the game, on a clock.
const LONGEST: f64 = 1800.0;
/// How long the attempts at one move may go on after the first (seconds of the wall clock), since
/// the player waits; twice as long as the first if that is more.
const PATIENCE: f64 = 120.0;

/// How long the machine is left waiting before the player's move is entered (seconds): a counter
/// read by the program has another value each time.
const STEP: f64 = 0.0731;
const STEPS: u32 = 72;
/// The steps tried before the rest.
const FIRST_STEPS: u32 = 8;
/// The longer waits: a permanent brain has thought meanwhile, for as long as the player did.
const WAITS: [f64; 5] = [3.0, 7.0, 15.0, 30.0, 60.0];
/// When it is asked for its move, in shares of its whole thinking.
const SHARES: [f64; 9] = [0.9, 0.75, 0.6, 0.45, 0.3, 0.2, 0.1, 0.05, 0.02];

/// One way of having the machine think over a move again.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Attempt {
    /// The player's move entered after so long (seconds).
    After(f64),
    /// Its move asked for after this share of its thinking.
    Hurried(f64),
}

/// What came of an [`Attempt`].
struct Outcome<M> {
    /// The machine, if it found the move.
    found: Option<M>,
    /// How long it thought until it showed its move; `None` if it showed none.
    thought: Option<f64>,
}

/// The attempts, the likeliest first.
fn attempts() -> impl Iterator<Item = Attempt> {
    let steps = |from: u32, to: u32| (from..=to).map(|n| Attempt::After(f64::from(n) * STEP));
    steps(1, FIRST_STEPS)
        .chain(WAITS.map(Attempt::After))
        .chain(SHARES.map(Attempt::Hurried))
        .chain(steps(FIRST_STEPS + 1, STEPS))
}

/// How long the machine may think on each move of a game taken up (seconds of its time): the game's
/// clocks tell nothing of its first moves.
pub(crate) fn longest(limits: &Limits, position: &Chess) -> f64 {
    let limits = Limits {
        clock: None,
        ..limits.clone()
    };
    super::longest(&limits, position).min(LONGEST)
}

impl<M: Hands> Follower<M> {
    /// Goes through the game `history` with the machine on `ours` side, up to its own last move: the
    /// player's after it is entered by the search. What it has gone through is kept when `stop` ends
    /// this, and for that search.
    pub(crate) fn take_up(
        &mut self,
        switched_on: impl FnOnce() -> Result<M, Halt>,
        history: &[Chess],
        ours: Color,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), FollowError> {
        let mut positions: Vec<&Chess> = history.iter().collect();
        if positions
            .first()
            .is_none_or(|first| **first != Chess::default())
        {
            return Err(FollowError::OtherStart);
        }
        positions.pop_if(|last| last.turn() == ours);
        let same = self.already_known(&positions);
        if positions.is_empty() || same == positions.len() && same == self.known.len() {
            // There already: a live machine runs on.
            return Ok(());
        }
        self.live = None;
        self.keep_known(same);
        let mut machine = self.rested(switched_on)?;
        self.enter(&mut machine, &positions, ours, longest, stop)?;
        if self.speed == Speed::Live && self.known.last().is_some_and(|known| known.waits) {
            let offset = machine.seconds() - self.time.now();
            self.live = Some(Live { machine, offset });
        }
        Ok(())
    }

    /// The machine once it has played `m`, its move of the game in `position`, the last known.
    pub(super) fn found_again(
        &self,
        position: &Chess,
        m: Move,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<M, FollowError> {
        let begun = self.time.now();
        let first = self.attempt(Attempt::After(0.0), position, m, longest, stop)?;
        if let Some(machine) = first.found {
            return Ok(machine);
        }
        let thought = first.thought.unwrap_or_default();
        let now = self.time.now();
        let until = now + PATIENCE.max(2.0 * (now - begun));
        let late = || stop() || self.time.now() > until;
        let mut hurries = true;
        for attempt in attempts() {
            let bound = match attempt {
                Attempt::After(_) => longest,
                Attempt::Hurried(_) if !hurries => continue,
                Attempt::Hurried(share) => share * thought,
            };
            let outcome = match self.attempt(attempt, position, m, bound, &late) {
                Err(FollowError::Halted(Halt::Stopped)) if !stop() => break,
                outcome => outcome?,
            };
            if let Some(machine) = outcome.found {
                return Ok(machine);
            }
            // Its key does something else: not every machine takes it while it thinks.
            hurries &= matches!(attempt, Attempt::After(_)) || outcome.thought.is_some();
        }
        Err(FollowError::OtherMove)
    }

    /// One `attempt` at `m`. A machine that fails did not find it.
    fn attempt(
        &self,
        attempt: Attempt,
        position: &Chess,
        m: Move,
        bound: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Outcome<M>, FollowError> {
        let wait = match attempt {
            Attempt::After(wait) => wait,
            Attempt::Hurried(_) => 0.0,
        };
        let (before, theirs) = self.before_thinking(position)?;
        let mut machine = before.machine.clone().ok_or(FollowError::Gap)?;
        let ready = machine.run(wait, stop).and_then(|()| match theirs {
            Some(theirs) => machine.play(&before.position, theirs, stop),
            None => machine.go(stop),
        });
        let begun = machine.seconds();
        let shown = ready.map_err(FollowError::from).and_then(|()| {
            let shown = with_search(|| machine.answer_within(position, bound, stop));
            if shown.is_ok() || matches!(attempt, Attempt::After(_)) {
                return shown;
            }
            machine.hurry(stop)?;
            with_search(|| machine.answer_within(position, PROMPT, stop))
        });
        if stop() {
            return Err(Halt::Stopped.into());
        }
        Ok(Outcome {
            found: shown.is_ok_and(|shown| shown.m == m).then_some(machine),
            thought: shown.ok().map(|shown| shown.at - begun),
        })
    }

    /// The machine while it waited for the last time before it thinks in `position`, the last known,
    /// and the player's move to enter then; `None` for its key, on White's first move.
    fn before_thinking(&self, position: &Chess) -> Result<(&Known<M>, Option<Move>), FollowError> {
        match &self.known[..] {
            [.., last] if last.waits => Ok((last, None)),
            [.., before, _] => {
                let theirs = move_between(&before.position, position).ok_or(FollowError::Gap)?;
                Ok((before, Some(theirs)))
            }
            _ => Err(FollowError::Gap),
        }
    }
}
