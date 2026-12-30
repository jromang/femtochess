//! A machine on its ROM kept in step with a game, as Sandro Ronco's `mame-chessengine` plays
//! them (BSD-3-Clause): the other side's moves made by hand on its board, its own move read on
//! its LEDs, and a copy of the machine after each position of the game to go back to on a
//! takeback. The Mephisto and Novag machines share it.
//!
//! The machine's thinking is bounded by the game's clocks ([`longest`]): a machine that shows no
//! move by then (it claims a draw, shows its mate, played an illegal move, its program crashed)
//! has failed ([`FollowError`]), as one gone astray.
//!
//! How the machine's time goes with the wall clock's is the engines' [`REAL_TIME`] option
//! ([`Speed`]): as fast as the host allows (the tests' way, and the default); in real time, its
//! move given when it shows it and not before, its thinking taking its own time; or live: in
//! real time, and switched on during the player's turn too, as the original is. A live machine
//! runs in the background in its engine's idle time ([`Follower::idle`], which the engine worker
//! calls between two requests), so that it thinks on the player's time (the machines with a
//! "permanent brain") and its clocks count it; the player's move is entered on it when it comes.
//! Any other position (a takeback, a position set up, a new game) falls back to the copies kept
//! at each ply, as when the machine is not live.
//!
//! A game that the machine did not play since it was switched on (a power cut, another level) is
//! gone through again on it, its own moves thought over until it finds them ([`take_up`]).
//!
//! "Move now" and a change of sides are the machine's own key for "play the side to move"
//! ([`Hands::go`]), pressed while it thinks, or on the player's turn. Not every machine takes it
//! then, or has another one for it ([`Hands::hurry`]): which do was found by trying them all (`examples/keys.rs`), and is kept with the
//! programs (`femtochess_core::vintage::keys`).
//!
//! A host slower than the machine (the 68020 and 68030 machines on the board) runs it as fast as
//! it can: nothing waits then. The hands' time on the machine's board (the player's move entered
//! with its presses or keys, the machine's own move made) is taken from the player's turn, where
//! the real hands make the moves on the real board: it never delays the machine's move, and a
//! live machine's clock keeps up with the wall clock over the game.

#[cfg(feature = "board-bench")]
mod bench;
mod probe;
#[cfg(feature = "key-survey")]
pub mod survey;
pub(crate) mod take_up;
#[cfg(test)]
pub(crate) mod tests;

#[cfg(feature = "bench-waits")]
pub use crate::cpu::waits::install_clock;
#[cfg(feature = "board-bench")]
pub use bench::install_counters;
#[cfg(feature = "board-bench")]
pub(crate) use bench::{report_time, start_time};

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use femtochess_engines::{Limits, StopFlag};
use log::warn;
use shakmaty::{CastlingSide, Chess, Color, Move, Position, Role, Square};

pub use crate::cpu::Halt;
use probe::{Phase, Probe, Watch};

#[cfg(any(
    feature = "m68k-jit",
    feature = "h8-jit",
    feature = "avr-jit",
    feature = "arm-jit",
    feature = "sparc-jit"
))]
use crate::cpu::rv32::with_search;

/// Without a translator there is nothing to keep for the search.
#[cfg(not(any(
    feature = "m68k-jit",
    feature = "h8-jit",
    feature = "avr-jit",
    feature = "arm-jit",
    feature = "sparc-jit"
)))]
fn with_search<T>(run: impl FnOnce() -> T) -> T {
    run()
}

/// The longest a machine may think on a move when no clock bounds it (seconds of its time):
/// longer is a machine gone astray.
pub const LONGEST: f64 = 4.0 * 3600.0;
/// How many times a level's time a move the machine may think: the levels' times are averages,
/// and machines overrun theirs (in twenty plies at a minute a move, some thought six times it).
pub(crate) const OVERRUN: f64 = 10.0;
/// What a machine may think beyond its time (seconds of its time).
pub(crate) const MARGIN: f64 = 120.0;

/// How long the machine may think on its move in `position` within `limits` (seconds of its
/// time) before it is taken for gone astray: [`OVERRUN`] times the time a move, or the side to
/// move's time left on its clock and its increment, and a [`MARGIN`]; [`LONGEST`] without
/// either, and never more. A vintage game's clocks follow the machine's level
/// (`Preferences::game_cadence`).
pub fn longest(limits: &Limits, position: &Chess) -> f64 {
    let by_move = limits
        .movetime
        .map(|time| OVERRUN * time.as_secs_f64() + MARGIN);
    let by_clock = limits.clock.map(|clock| {
        let left = match position.turn() {
            Color::White => clock.white,
            Color::Black => clock.black,
        };
        (left + clock.increment).as_secs_f64() + MARGIN
    });
    by_move
        .into_iter()
        .chain(by_clock)
        .reduce(f64::max)
        .map_or(LONGEST, |seconds| seconds.min(LONGEST))
}

/// Why a machine gave no move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FollowError {
    #[error(transparent)]
    Halted(#[from] Halt),
    #[error("it showed no move in time")]
    Silent,
    #[error("what it showed is no move of the position")]
    Misread,
    /// Its program played a move that the rules forbid.
    #[error("it played a move that the rules forbid")]
    Illegal,
    #[error("the machine signalled that it resigns")]
    Resigned,
    #[error("the game did not start from the starting position")]
    OtherStart,
    /// It does not find again a move of its side in the game, and cannot be given it.
    #[error("the game has a move of its side that it does not find")]
    OtherMove,
    #[error("no legal move leads from a position of the game to the next")]
    Gap,
}

impl FollowError {
    /// Whether the machine failed: not when it was stopped, nor when its own program ends the
    /// game.
    pub(crate) fn is_failure(self) -> bool {
        !matches!(
            self,
            FollowError::Halted(Halt::Stopped) | FollowError::Illegal | FollowError::Resigned
        )
    }

    /// Whether the game itself cannot be followed, however often the machine is asked.
    pub(crate) fn is_for_good(self) -> bool {
        matches!(
            self,
            FollowError::OtherStart | FollowError::OtherMove | FollowError::Gap
        )
    }
}

/// What every machine shares, whatever its board: it runs for some of its time, and tells its
/// time. Its thinking is paced, and a live machine run in the background, by these two alone.
pub trait Clocked {
    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// The machine's time since it was switched on (seconds).
    fn seconds(&self) -> f64;
}

/// A machine's move, and when it showed it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub m: Move,
    /// The machine's time when it began to show the move as its own (seconds): before the hands
    /// made it on its board, when the original's player would have seen it.
    pub at: f64,
}

impl Shown {
    /// This move, promoting to `role` (a queen if the machine did not tell).
    pub(crate) fn promoting(
        self,
        position: &Chess,
        role: Option<Role>,
    ) -> Result<Shown, FollowError> {
        let from = self.m.from().ok_or(FollowError::Misread)?;
        let m = move_from_to(position, from, self.m.to(), role).ok_or(FollowError::Misread)?;
        Ok(Shown { m, ..self })
    }
}

/// A second input sequence for machines that can miss a key or a sensor transition.
#[derive(Clone, Copy, Debug)]
pub enum Retry {
    /// Retry after a pause, then re-enter recent exchanges with the double move key.
    DoubleMove(f64),
    /// Let the machine settle for this many seconds before entering the player's move.
    After(f64),
    /// Repeat the preceding exchange too, checking the machine's move against the game.
    PreviousExchange,
}

// A short pause changes the phase of the keyboard or sensor scan.
pub(crate) const PAUSE: f64 = 0.2;
pub(crate) const SETTLE: Retry = Retry::After(PAUSE);

/// A machine played by hand.
pub trait Hands: Clocked + Clone {
    /// Large guests can keep just the latest plies and replay older positions.
    fn snapshot_limit(&self) -> Option<usize> {
        None
    }

    /// Enter one recorded ply without asking for a reply.
    fn record_move(
        &mut self,
        _position: &Chess,
        _m: Move,
        _stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Err(Halt::Refused)
    }

    /// Only machines with a known input timing problem need a second attempt.
    fn retry_after_silence(&self) -> Option<Retry> {
        None
    }

    /// Reduce the footprint of a resting copy kept for takeback.
    /// The next run must be able to resume directly from this state.
    fn compact(&mut self) {}

    /// Keep a benchmark replay from inheriting the last search's table.
    fn isolate_search(&mut self) {}

    /// Plays `m`, the other side's move in `position`, on the machine's board.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// Asks the machine to play the side to move: White from the starting position, for all of
    /// them; for most, whoever's turn it is, and at once while they think.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// While it thinks, asks the machine for its move at once: the same key on most.
    fn hurry(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.go(stop)
    }
    /// Lets the machine think until it shows its move in `position`, and completes the move on
    /// its board. [`FollowError::Silent`] if it shows none within `longest` seconds of its time.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError>;
    /// [`Hands::answer_within`]'s move, the machine given [`LONGEST`].
    fn answer(&mut self, position: &Chess, stop: &dyn Fn() -> bool) -> Result<Move, FollowError> {
        self.answer_within(position, LONGEST, stop)
            .map(|shown| shown.m)
    }
}

/// The engines' option that sets their machine's [`Speed`]: `off` (or `fast`), `real`, `live`.
pub const REAL_TIME: &str = "RealTime";

/// How a machine's time goes with the wall clock's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Speed {
    /// As fast as the host allows, switched on only while it is asked for a move.
    #[default]
    Fast,
    /// Its thinking in real time: its move given when it shows it, not before.
    Real,
    /// In real time, and switched on during the player's turn too: it runs on in the
    /// background between two moves.
    Live,
}

impl Speed {
    /// The speed [`REAL_TIME`]'s value names: `off` (or `fast`), `real`, `live`.
    pub(crate) fn parse(value: &str) -> Option<Speed> {
        match value.trim().to_ascii_lowercase().as_str() {
            "off" | "fast" => Some(Speed::Fast),
            "real" => Some(Speed::Real),
            "live" => Some(Speed::Live),
            _ => None,
        }
    }
}

/// The wall clock a machine keeps in step with: the host's ([`Wall`]), or a test's.
pub trait Time: Send + Sync + fmt::Debug {
    /// Seconds since the clock started.
    fn now(&self) -> f64;
    /// Waits until [`Time::now`] reaches `until`, unless `stop` says so first; whether the time
    /// came.
    fn wait_until(&self, until: f64, stop: &dyn Fn() -> bool) -> bool;
}

/// How often a wait looks at its stop flag (seconds).
const POLL: f64 = 0.01;

/// The host's clock: a wait sleeps, looking at its stop flag every hundredth of a second.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wall {
    started: Instant,
}

impl Default for Wall {
    fn default() -> Wall {
        Wall {
            started: Instant::now(),
        }
    }
}

impl Time for Wall {
    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn wait_until(&self, until: f64, stop: &dyn Fn() -> bool) -> bool {
        loop {
            if stop() {
                return false;
            }
            let left = until - self.now();
            if left <= 0.0 {
                return true;
            }
            std::thread::sleep(Duration::from_secs_f64(left.min(POLL)));
        }
    }
}

/// How much of its time a live machine runs at once in the background (seconds): it lags the
/// wall clock by less, and a request waits for no longer (on a host slower than the machine,
/// that much longer).
pub(crate) const BACKGROUND: f64 = 1.0 / 16.0;
/// The longest [`Follower::idle`] asks to be left alone (seconds): the hands' time it waits out
/// is a few seconds.
const LONGEST_IDLE: f64 = 1.0;

/// What the key pressed for "move now" did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// The machine showed a move.
    Taken,
    /// It showed none in good time.
    Lost,
}

/// The machine switched on after the game's last position, running on.
#[derive(Clone, Debug)]
struct Live<M> {
    machine: M,
    /// The machine's time is the wall clock's and this (seconds), as far as the host allows.
    offset: f64,
}

/// The machine after a position of the game.
#[derive(Clone, Debug)]
struct Known<M> {
    position: Chess,
    machine: Option<M>,
    /// It waits for the other side's move: switched on, or its own move played; else it thinks
    /// about its own.
    waits: bool,
}

/// How long a machine hurried has thought at least (seconds of its time): it has a move then.
const LEAST: f64 = 1.0;
/// How long it has to show its move once its key is pressed (seconds of its time).
const PROMPT: f64 = 20.0;

/// The machine after each position of the game so far, and the one live if its [`Speed`] is
/// [`Speed::Live`].
#[derive(Clone, Debug)]
pub(crate) struct Follower<M> {
    known: Vec<Known<M>>,
    speed: Speed,
    time: Arc<dyn Time>,
    live: Option<Live<M>>,
    /// "Move now", for the next move.
    hurry: StopFlag,
    /// The position of the game, after those known, that a move of the machine's side leads to
    /// and that it did not find.
    lost: Option<Chess>,
}

impl<M> Default for Follower<M> {
    fn default() -> Self {
        Follower {
            known: Vec::new(),
            speed: Speed::Fast,
            time: Arc::new(Wall::default()),
            live: None,
            hurry: StopFlag::default(),
            lost: None,
        }
    }
}

impl<M> Follower<M> {
    /// Forgets the game: the next move starts from a machine switched on (a live one switched
    /// off).
    pub(crate) fn clear(&mut self) {
        self.known.clear();
        self.live = None;
        self.lost = None;
    }

    /// The next move's "move now" ([`femtochess_engines::Engine::hurried_by`]), looked at here.
    pub(crate) fn hurried_by(&mut self, hurry: &StopFlag) -> bool {
        self.hurry = hurry.clone();
        true
    }

    #[cfg(test)]
    fn speed(&self) -> Speed {
        self.speed
    }

    /// Sets the machine's speed; a live machine is switched off unless it stays live.
    pub(crate) fn set_speed(&mut self, speed: Speed) {
        self.speed = speed;
        if speed != Speed::Live {
            self.live = None;
        }
    }

    /// Takes the follower's own option, [`REAL_TIME`] (a value it does not know changes
    /// nothing); whether `name` was it.
    pub(crate) fn set_option(&mut self, name: &str, value: &str) -> bool {
        if !name.eq_ignore_ascii_case(REAL_TIME) {
            return false;
        }
        match Speed::parse(value) {
            Some(speed) => self.set_speed(speed),
            None => warn!("{REAL_TIME}: no speed is named {value:?}"),
        }
        true
    }

    /// The wall clock the machine keeps in step with (the host's by default; a test's).
    pub(crate) fn set_time(&mut self, time: Arc<dyn Time>) {
        self.time = time;
        self.live = None;
    }

    /// A machine is live, running on between two moves.
    #[cfg(test)]
    fn is_live(&self) -> bool {
        self.live.is_some()
    }
}

impl<M: Hands> Follower<M> {
    pub(crate) fn snapshot(&self, position: &Chess) -> Option<M> {
        let last = self
            .known
            .last()
            .filter(|known| known.waits && known.position == *position)?;
        self.live
            .as_ref()
            .map(|live| &live.machine)
            .or(last.machine.as_ref())
            .cloned()
    }

    fn remember(&mut self, position: Chess, mut machine: M, waits: bool) {
        // A normal takeback may keep recent transposition entries. Timed
        // replays need the exact original guest RAM, including that cache.
        if !Watch::REPLAYS {
            machine.compact();
        }
        if let Some(limit) = machine.snapshot_limit()
            && let Some(old) = self.known.len().checked_sub(limit.max(2))
        {
            self.known[old].machine = None;
        }
        self.known.push(Known {
            position,
            machine: Some(machine),
            waits,
        });
    }

    /// The live machine's time (seconds); `None` if none is live.
    pub(crate) fn live_seconds(&self) -> Option<f64> {
        self.live.as_ref().map(|live| live.machine.seconds())
    }

    /// Runs the live machine on, in step with the wall clock, while no move is asked of it (the
    /// engine worker calls it between two requests): [`BACKGROUND`] of its time at most. How
    /// long until it should run again; `None` if no machine is live (any more: one gone astray
    /// is switched off, the next move found from the copies kept at each ply).
    pub(crate) fn idle(&mut self) -> Option<Duration> {
        let live = self.live.as_mut()?;
        let behind = self.time.now() + live.offset - live.machine.seconds();
        if behind < BACKGROUND {
            let wait = (BACKGROUND - behind).min(LONGEST_IDLE);
            return Some(Duration::try_from_secs_f64(wait).unwrap_or(Duration::ZERO));
        }
        if let Err(e) = live.machine.run(BACKGROUND, &|| false) {
            warn!("the live machine is switched off: {e}");
            self.live = None;
            return None;
        }
        Some(Duration::ZERO)
    }

    /// The machine's move in `position` after the game `history`, given `longest` seconds of its
    /// time ([`longest`]). `switched_on` gives the machine at the starting position, at its level.
    ///
    /// At [`Speed::Real`] or [`Speed::Live`], the move is given when the machine showed it, as
    /// long after this call as it thought (machine time) once the player's move was entered,
    /// and not before; the wait ends at once if `stop` says so. A live machine takes the
    /// player's move if that is all the game has new for it, and runs on once it has answered.
    pub(crate) fn find(
        &mut self,
        switched_on: impl FnOnce() -> Result<M, Halt>,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Move, FollowError> {
        let begun = self.time.now();
        let live = self.live.take();
        let positions: Vec<&Chess> = if history.last().is_some_and(|last| last == position) {
            history.iter().collect()
        } else {
            history.iter().chain([position]).collect()
        };
        if *positions[0] != Chess::default() {
            return Err(FollowError::OtherStart);
        }
        let ours = position.turn();
        let same = self.already_known(&positions);
        // The live machine follows the whole game known, and takes the next move if that is all
        // that is new; otherwise it is switched off, and a copy kept at a ply takes over.
        let live = live.filter(|_| same == self.known.len() && positions.len() == same + 1);
        self.keep_known(same);
        let mut offset = live.as_ref().map(|live| live.offset);
        let mut machine = match live {
            Some(live) => live.machine,
            None => self.rested(switched_on)?,
        };
        self.enter(&mut machine, &positions, ours, longest, stop)?;
        // White's first move, or the machine takes the side it was waiting for.
        if self.known.last().is_some_and(|known| known.waits) {
            machine.go(stop)?;
        }
        if Watch::REPLAYS {
            machine.isolate_search();
        }
        let mut entered = machine.seconds();
        let search = Watch::begin(Phase::Search, self.speed);
        let retry = machine.retry_after_silence().filter(|method| {
            longest >= MARGIN
                && matches!(&self.known[..], [.., before, last] if before.waits && !last.waits)
                && (!matches!(method, Retry::PreviousExchange) || self.known.len() >= 4)
        });
        // Spend part of the overrun margin on input recovery, keeping the caller's
        // thinking limit across attempts. Replaying a previous exchange and
        // trying two different key sequences each need two extra searches.
        let reserve = match retry {
            Some(Retry::After(_)) => PROMPT,
            Some(Retry::PreviousExchange | Retry::DoubleMove(_)) => 2.0 * PROMPT,
            None => 0.0,
        };
        let result = with_search(|| self.answer(&mut machine, position, longest - reserve, stop));
        let shown = match (result, retry) {
            (Err(FollowError::Silent), Some(method)) if !stop() && !self.hurry.is_stopped() => {
                self.repeat_input(&mut machine, method, stop)?;
                offset = None;
                entered = machine.seconds();
                match with_search(|| self.answer(&mut machine, position, PROMPT, stop)) {
                    Err(FollowError::Silent)
                        if matches!(method, Retry::DoubleMove(_))
                            && !stop()
                            && !self.hurry.is_stopped() =>
                    {
                        self.retype(&mut machine, stop)?;
                        entered = machine.seconds();
                        with_search(|| self.answer(&mut machine, position, PROMPT, stop))?
                    }
                    result => result?,
                }
            }
            (answer, _) => answer?,
        };
        search.end(machine.seconds() - entered);
        Watch::thought(shown.at - entered);
        let ready = begun + shown.at - entered;
        let hurry = || stop() || self.hurry.is_stopped();
        if self.speed != Speed::Fast && !self.time.wait_until(ready, &hurry) && stop() {
            return Err(Halt::Stopped.into());
        }
        let mut after = position.clone();
        after.play_unchecked(shown.m);
        if self.speed == Speed::Live {
            // In step with the wall clock since it was first live: the hands' time on its board
            // waited out in the background, on the player's turn.
            let offset = offset.unwrap_or_else(|| shown.at - self.time.now());
            self.live = Some(Live {
                machine: machine.clone(),
                offset,
            });
        }
        self.remember(after, machine, true);
        Ok(shown.m)
    }

    /// The copy at the current ply includes the missed input. Rewind to a waiting copy
    /// and keep the original history intact if the program chooses a different move.
    fn repeat_input(
        &self,
        machine: &mut M,
        method: Retry,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), FollowError> {
        let [.., before, last] = &self.known[..] else {
            return Err(FollowError::Silent);
        };
        let play = |machine: &mut M, a: &Known<M>, b: &Known<M>| {
            let m = move_between(&a.position, &b.position).ok_or(FollowError::Gap)?;
            machine
                .play(&a.position, m, stop)
                .map_err(FollowError::from)
        };
        match method {
            Retry::After(wait) | Retry::DoubleMove(wait) if before.waits => {
                *machine = before.machine.clone().ok_or(FollowError::Gap)?;
                machine.run(wait, stop)?;
            }
            Retry::PreviousExchange => {
                let [.., start, turn, _, _] = &self.known[..] else {
                    return Err(FollowError::Silent);
                };
                if !start.waits || turn.waits || !before.waits {
                    return Err(FollowError::Silent);
                }
                *machine = start.machine.clone().ok_or(FollowError::Gap)?;
                play(machine, start, turn)?;
                let shown = with_search(|| machine.answer_within(&turn.position, PROMPT, stop))?;
                if Some(shown.m) != move_between(&turn.position, &before.position) {
                    return Err(FollowError::Silent);
                }
            }
            Retry::After(_) | Retry::DoubleMove(_) => return Err(FollowError::Silent),
        }
        play(machine, before, last)
    }

    /// An earlier missed capture may leave plausible replies on the display.
    /// Bound the typing to ten plies. Double move only moves one piece, so
    /// never replay castling, en passant or promotion with it.
    fn retype(&self, machine: &mut M, stop: &dyn Fn() -> bool) -> Result<(), FollowError> {
        let [earlier @ .., before, last] = &self.known[..] else {
            return Err(FollowError::Silent);
        };
        let ordinary = |a: &Known<M>, b: &Known<M>| {
            matches!(
                move_between(&a.position, &b.position),
                Some(Move::Normal {
                    promotion: None,
                    ..
                })
            )
        };
        let mut start = earlier.len();
        for pair in earlier.rchunks_exact(2).take(5) {
            if !pair[0].waits || pair[1].waits {
                break;
            }
            let end = &self.known[start];
            if !ordinary(&pair[0], &pair[1]) || !ordinary(&pair[1], end) {
                break;
            }
            start -= 2;
        }
        if start == earlier.len() {
            return Err(FollowError::Silent);
        }
        *machine = self.known[start].machine.clone().ok_or(FollowError::Gap)?;
        for pair in self.known[start..=earlier.len()].windows(2) {
            let m = move_between(&pair[0].position, &pair[1].position).ok_or(FollowError::Gap)?;
            machine.record_move(&pair[0].position, m, stop)?;
        }
        let m = move_between(&before.position, &last.position).ok_or(FollowError::Gap)?;
        machine.play(&before.position, m, stop)?;
        Ok(())
    }

    /// How many of the game's `positions` the machine knows already, from the first.
    fn already_known(&self, positions: &[&Chess]) -> usize {
        let same = self
            .known
            .iter()
            .zip(positions)
            .take_while(|(known, p)| known.position == ***p)
            .count();
        // A machine waiting for the player can resume directly. Replaying a
        // search also needs the snapshot before the player's input.
        match &self.known[..same] {
            [.., last] if last.machine.is_none() => 0,
            [.., before, last] if !last.waits && before.machine.is_none() => 0,
            _ => same,
        }
    }

    /// Forgets the positions known but the first `same`: another game, or moves taken back.
    fn keep_known(&mut self, same: usize) {
        if same < self.known.len() {
            self.known.truncate(same);
            self.lost = None;
        }
    }

    /// The machine after the last position known, or at the starting position.
    fn rested(&mut self, switched_on: impl FnOnce() -> Result<M, Halt>) -> Result<M, Halt> {
        if let Some(known) = self.known.last() {
            return known.machine.clone().ok_or(Halt::Refused);
        }
        let boot = Watch::begin(Phase::Boot, self.speed);
        let machine = switched_on()?;
        boot.end(machine.seconds());
        self.remember(Chess::default(), machine.clone(), true);
        Ok(machine)
    }

    /// Makes the rest of the game on the machine's board: the other side's moves by hand, those of
    /// its own side, `ours`, by having it find them again.
    fn enter(
        &mut self,
        machine: &mut M,
        positions: &[&Chess],
        ours: Color,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), FollowError> {
        for pair in positions[self.known.len() - 1..].windows(2) {
            let m = move_between(pair[0], pair[1]).ok_or(FollowError::Gap)?;
            if pair[0].turn() == ours {
                if self.lost.as_ref() == Some(pair[1]) {
                    return Err(FollowError::OtherMove);
                }
                *machine = match self.found_again(pair[0], m, longest, stop) {
                    Err(FollowError::OtherMove) => {
                        self.lost = Some(pair[1].clone());
                        return Err(FollowError::OtherMove);
                    }
                    found => found?,
                };
                self.remember(pair[1].clone(), machine.clone(), true);
                continue;
            }
            let mark = machine.seconds();
            let input = Watch::begin(Phase::Input, self.speed);
            machine.play(pair[0], m, stop)?;
            input.end(machine.seconds() - mark);
            self.remember(pair[1].clone(), machine.clone(), false);
        }
        Ok(())
    }

    /// The machine's move, its key pressed again if the player wants it at once. A machine that
    /// then shows none in good time thinks again from the start, left alone: its key means
    /// something else.
    fn answer(
        &self,
        machine: &mut M,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let begun = machine.seconds();
        let hurry = || stop() || self.hurry.is_stopped();
        let shown = machine.answer_within(position, longest, &hurry);
        if shown.is_ok() || stop() || !self.hurry.is_stopped() {
            return shown;
        }
        let left = LEAST - (machine.seconds() - begun);
        if left > 0.0
            && let Ok(shown) = machine.answer_within(position, left, stop)
        {
            return Ok(shown);
        }
        if machine.hurry(stop).is_ok()
            && let Ok(shown) = machine.answer_within(position, PROMPT, stop)
        {
            Watch::hurried(Press::Taken, machine.seconds() - begun);
            return Ok(shown);
        }
        if stop() {
            return Err(Halt::Stopped.into());
        }
        Watch::hurried(Press::Lost, machine.seconds() - begun);
        let Some(known) = self.known.last() else {
            return shown;
        };
        *machine = known.machine.clone().ok_or(FollowError::Gap)?;
        if known.waits {
            machine.go(stop)?;
        }
        machine.answer_within(position, longest, stop)
    }
}

/// The move from one position to the next.
pub(crate) fn move_between(before: &Chess, after: &Chess) -> Option<Move> {
    before.legal_moves().into_iter().find(|&m| {
        let mut played = before.clone();
        played.play_unchecked(m);
        played.board() == after.board() && played.turn() == after.turn()
    })
}

/// Where a move takes its piece, as a machine shows it: a castling is the king's move.
pub(crate) fn target(position: &Chess, m: Move) -> Square {
    match m {
        Move::Castle { king, rook } => Square::from_coords(
            CastlingSide::from_queen_side(rook < king).king_to_file(),
            position.turn().backrank(),
        ),
        _ => m.to(),
    }
}

/// The legal move from `from` to `to` (a castling shown as the king's move), promoting to
/// `promotion` (a queen if none is shown).
pub(crate) fn move_from_to(
    position: &Chess,
    from: Square,
    to: Square,
    promotion: Option<Role>,
) -> Option<Move> {
    let wanted = promotion.unwrap_or(Role::Queen);
    position
        .legal_moves()
        .into_iter()
        .filter(|&m| m.from() == Some(from) && target(position, m) == to)
        .find(|m| m.promotion().is_none_or(|role| role == wanted))
}
