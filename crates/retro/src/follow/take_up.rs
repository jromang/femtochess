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
    FollowError, Follower, Halt, Hands, Live, PROMPT, Phase, Probe, Speed, Time, Watch,
    move_between, with_search,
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

/// A successful attempt leaves the working machine ready for the next ply.
enum Outcome {
    Found,
    Different { thought: f64 },
    NoReply,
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

impl<M: Hands + Clone> Follower<M> {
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
        let positions = Positions::for_replay(history, ours)?;
        let same = self.already_known(positions);
        if positions.is_empty() || same == positions.len() && same == self.known.len() {
            // There already: a live machine runs on.
            return Ok(());
        }
        self.live = None;
        self.keep_known(same);
        let mut machine = self.rested(switched_on)?;
        self.enter(&mut machine, positions, ours, longest, stop)?;
        if self.speed == Speed::Live && self.known.last().is_some_and(|known| known.waits) {
            let offset = machine.seconds() - self.time.now();
            self.live = Some(Live { machine, offset });
        }
        Ok(())
    }

    pub(super) fn enter(
        &mut self,
        machine: &mut M,
        positions: Positions<'_>,
        ours: Color,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), FollowError> {
        let replay = Replay {
            time: self.time.as_ref(),
            speed: self.speed,
            longest,
            stop,
        };
        let start = self.known.len().checked_sub(1).ok_or(FollowError::Gap)?;
        let mut board = WorkingCopy {
            machine,
            known: &mut self.known,
        };
        replay.enter(&mut board, &mut self.lost, positions, start, ours)
    }
}

/// A search can supply its final position separately. Borrow both parts so
/// neither a search nor a takeback needs to allocate a list of references.
#[derive(Clone, Copy)]
pub(super) struct Positions<'a> {
    history: &'a [Chess],
    extra: Option<&'a Chess>,
}

impl<'a> Positions<'a> {
    pub(super) fn for_search(
        history: &'a [Chess],
        position: &'a Chess,
    ) -> Result<Self, FollowError> {
        if history.first().unwrap_or(position) != &Chess::default() {
            return Err(FollowError::OtherStart);
        }
        Ok(Self {
            history,
            extra: (history.last() != Some(position)).then_some(position),
        })
    }

    fn for_replay(history: &'a [Chess], ours: Color) -> Result<Self, FollowError> {
        if history.first() != Some(&Chess::default()) {
            return Err(FollowError::OtherStart);
        }
        let history = match history {
            [rest @ .., last] if last.turn() == ours => rest,
            _ => history,
        };
        Ok(Self {
            history,
            extra: None,
        })
    }

    pub(super) fn len(self) -> usize {
        self.history.len() + usize::from(self.extra.is_some())
    }

    fn is_empty(self) -> bool {
        self.history.is_empty() && self.extra.is_none()
    }

    pub(super) fn iter(self) -> impl Iterator<Item = &'a Chess> {
        self.history.iter().chain(self.extra)
    }
}

/// Snapshots have a concrete machine type. Only a ply boundary needs to
/// cross this interface, never the CPU loop or an individual key scan.
trait ReplayBoard {
    fn hands(&mut self) -> &mut dyn Hands;
    fn rewind(&mut self) -> Result<Start<'_>, FollowError>;
    fn save(&mut self, position: &Chess, waits: bool);
}

struct WorkingCopy<'a, M> {
    machine: &'a mut M,
    known: &'a mut Vec<super::Known<M>>,
}

struct Start<'a> {
    machine: &'a mut dyn Hands,
    input: Option<&'a Chess>,
}

impl<M: Hands + Clone> ReplayBoard for WorkingCopy<'_, M> {
    fn hands(&mut self) -> &mut dyn Hands {
        self.machine
    }

    fn rewind(&mut self) -> Result<Start<'_>, FollowError> {
        let (before, input) = match &self.known[..] {
            [.., last] if last.waits => (last, None),
            [.., before, _] => (before, Some(&before.position)),
            _ => return Err(FollowError::Gap),
        };
        *self.machine = before.machine.clone().ok_or(FollowError::Gap)?;
        Ok(Start {
            machine: self.machine,
            input,
        })
    }

    fn save(&mut self, position: &Chess, waits: bool) {
        Follower::remember(self.known, position.clone(), self.machine.clone(), waits);
    }
}

struct Replay<'a> {
    time: &'a dyn Time,
    speed: Speed,
    longest: f64,
    stop: &'a dyn Fn() -> bool,
}

impl Replay<'_> {
    fn enter(
        &self,
        board: &mut dyn ReplayBoard,
        lost: &mut Option<Chess>,
        positions: Positions<'_>,
        start: usize,
        ours: Color,
    ) -> Result<(), FollowError> {
        let mut remaining = positions.iter().skip(start);
        let mut before = remaining.next().ok_or(FollowError::Gap)?;
        for after in remaining {
            let m = move_between(before, after).ok_or(FollowError::Gap)?;
            let our_move = before.turn() == ours;
            if our_move {
                if lost.as_ref() == Some(after) {
                    return Err(FollowError::OtherMove);
                }
                if let Err(why) = self.found_again(board, before, m) {
                    if why == FollowError::OtherMove {
                        *lost = Some(after.clone());
                    }
                    return Err(why);
                }
            } else {
                let machine = board.hands();
                let mark = machine.seconds();
                let input = Watch::begin(Phase::Input, self.speed);
                machine.play(before, m, self.stop)?;
                input.end(machine.seconds() - mark);
            }
            board.save(after, our_move);
            before = after;
        }
        Ok(())
    }

    fn found_again(
        &self,
        board: &mut dyn ReplayBoard,
        position: &Chess,
        m: Move,
    ) -> Result<(), FollowError> {
        let begun = self.time.now();
        let first = attempt(
            board,
            Attempt::After(0.0),
            position,
            m,
            self.longest,
            self.stop,
        )?;
        let thought = match first {
            Outcome::Found => return Ok(()),
            Outcome::Different { thought } => thought,
            Outcome::NoReply => 0.0,
        };
        let now = self.time.now();
        let until = now + PATIENCE.max(2.0 * (now - begun));
        let late = || (self.stop)() || self.time.now() > until;
        let mut hurries = true;
        for method in attempts() {
            let bound = match method {
                Attempt::After(_) => self.longest,
                Attempt::Hurried(_) if !hurries => continue,
                Attempt::Hurried(share) => share * thought,
            };
            match attempt(board, method, position, m, bound, &late) {
                Err(FollowError::Halted(Halt::Stopped)) if !(self.stop)() => break,
                Err(why) => return Err(why),
                Ok(Outcome::Found) => return Ok(()),
                // Some machines interpret a key during search as a different command.
                Ok(Outcome::NoReply) if matches!(method, Attempt::Hurried(_)) => hurries = false,
                Ok(_) => {}
            }
        }
        Err(FollowError::OtherMove)
    }
}

/// A failed search can still succeed with different input timing.
fn attempt(
    board: &mut dyn ReplayBoard,
    attempt: Attempt,
    position: &Chess,
    m: Move,
    bound: f64,
    stop: &dyn Fn() -> bool,
) -> Result<Outcome, FollowError> {
    let wait = match attempt {
        Attempt::After(wait) => wait,
        Attempt::Hurried(_) => 0.0,
    };
    let Start { machine, input } = board.rewind()?;
    let ready = match input {
        Some(before) => {
            let theirs = move_between(before, position).ok_or(FollowError::Gap)?;
            machine
                .run(wait, stop)
                .and_then(|()| machine.play(before, theirs, stop))
        }
        None => machine.run(wait, stop).and_then(|()| machine.go(stop)),
    };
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
    Ok(match shown {
        Ok(shown) if shown.m == m => Outcome::Found,
        Ok(shown) => Outcome::Different {
            thought: shown.at - begun,
        },
        Err(_) => Outcome::NoReply,
    })
}
