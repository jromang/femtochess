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

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use femtochess_engines::{Limits, StopFlag};
use log::warn;
use shakmaty::{CastlingSide, Chess, Color, Move, Position, Role, Square};

pub use crate::cpu::Halt;

/// The longest a machine may think on a move when no clock bounds it (seconds of its time):
/// longer is a machine gone astray.
pub const LONGEST: f64 = 4.0 * 3600.0;
/// How many times a level's time a move the machine may think: the levels' times are averages,
/// and machines overrun theirs (in twenty plies at a minute a move, some thought six times it).
pub const OVERRUN: f64 = 10.0;
/// What a machine may think beyond its time (seconds of its time).
pub const MARGIN: f64 = 120.0;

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
    #[error("the game did not start from the starting position")]
    OtherStart,
    /// A move of its side in the game, which it did not choose, cannot be given to it.
    #[error("the game has a move of its side that it did not choose")]
    OtherMove,
    #[error("no legal move leads from a position of the game to the next")]
    Gap,
}

impl FollowError {
    /// Whether the machine failed: not when it was stopped, nor when its own program ends the
    /// game.
    pub fn is_failure(self) -> bool {
        !matches!(
            self,
            FollowError::Halted(Halt::Stopped) | FollowError::Illegal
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

/// A machine played by hand.
pub trait Hands: Clocked + Clone {
    /// Reduce the footprint of a resting copy kept for takeback.
    /// The next run must be able to resume directly from this state.
    fn compact(&mut self) {}

    /// Keep a benchmark replay from inheriting the last search's table.
    #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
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
pub enum Speed {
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
    pub fn parse(value: &str) -> Option<Speed> {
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
pub struct Wall {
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
pub const BACKGROUND: f64 = 1.0 / 16.0;
/// The longest [`Follower::idle`] asks to be left alone (seconds): the hands' time it waits out
/// is a few seconds.
const LONGEST_IDLE: f64 = 1.0;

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
    machine: M,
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
pub struct Follower<M> {
    known: Vec<Known<M>>,
    speed: Speed,
    time: Arc<dyn Time>,
    live: Option<Live<M>>,
    /// "Move now", for the next move.
    hurry: StopFlag,
}

impl<M> Default for Follower<M> {
    fn default() -> Self {
        Follower {
            known: Vec::new(),
            speed: Speed::Fast,
            time: Arc::new(Wall::default()),
            live: None,
            hurry: StopFlag::default(),
        }
    }
}

impl<M> Follower<M> {
    /// Forgets the game: the next move starts from a machine switched on (a live one switched
    /// off).
    pub fn clear(&mut self) {
        self.known.clear();
        self.live = None;
    }

    /// The next move's "move now" ([`femtochess_engines::Engine::hurried_by`]), looked at here.
    pub fn hurried_by(&mut self, hurry: &StopFlag) -> bool {
        self.hurry = hurry.clone();
        true
    }

    pub fn speed(&self) -> Speed {
        self.speed
    }

    /// Sets the machine's speed; a live machine is switched off unless it stays live.
    pub fn set_speed(&mut self, speed: Speed) {
        self.speed = speed;
        if speed != Speed::Live {
            self.live = None;
        }
    }

    /// Takes the follower's own option, [`REAL_TIME`] (a value it does not know changes
    /// nothing); whether `name` was it.
    pub fn set_option(&mut self, name: &str, value: &str) -> bool {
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
    pub fn set_time(&mut self, time: Arc<dyn Time>) {
        self.time = time;
        self.live = None;
    }

    /// A machine is live, running on between two moves.
    pub fn is_live(&self) -> bool {
        self.live.is_some()
    }
}

impl<M: Hands> Follower<M> {
    fn remember(&mut self, position: Chess, mut machine: M, waits: bool) {
        // A normal takeback may keep recent transposition entries. Timed
        // replays need the exact original guest RAM, including that cache.
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        if option_env!("FEMTOCHESS_BENCH_REPLAY") == Some("1") {
            self.known.push(Known {
                position,
                machine,
                waits,
            });
            return;
        }
        machine.compact();
        self.known.push(Known {
            position,
            machine,
            waits,
        });
    }

    /// The live machine's time (seconds); `None` if none is live.
    pub fn live_seconds(&self) -> Option<f64> {
        self.live.as_ref().map(|live| live.machine.seconds())
    }

    /// Runs the live machine on, in step with the wall clock, while no move is asked of it (the
    /// engine worker calls it between two requests): [`BACKGROUND`] of its time at most. How
    /// long until it should run again; `None` if no machine is live (any more: one gone astray
    /// is switched off, the next move found from the copies kept at each ply).
    pub fn idle(&mut self) -> Option<Duration> {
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
    #[expect(clippy::too_many_lines, reason = "to be split by #300")]
    pub fn find(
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
        // The longest stretch of the game the machine already knows.
        let same = self
            .known
            .iter()
            .zip(&positions)
            .take_while(|(known, p)| known.position == ***p)
            .count();
        // The live machine follows the whole game known, and takes the next move if that is all
        // that is new; otherwise it is switched off, and a copy kept at a ply takes over.
        let live = live.filter(|_| same == self.known.len() && positions.len() == same + 1);
        self.known.truncate(same);
        let offset = live.as_ref().map(|live| live.offset);
        let mut machine = match (live, self.known.last()) {
            (Some(live), _) => live.machine,
            (None, Some(known)) => known.machine.clone(),
            (None, None) => {
                #[cfg(feature = "rv32-bench")]
                println!("start boot");
                #[cfg(feature = "board-bench")]
                let started = start_time();
                let m = switched_on()?;
                #[cfg(feature = "board-bench")]
                report_time("boot", started, m.seconds());
                #[cfg(feature = "rv32-bench")]
                println!("end {}", m.seconds());
                self.remember(Chess::default(), m.clone(), true);
                m
            }
        };
        // The rest of the game on the board: the other side's moves by hand; a move of the
        // machine's side it did not choose cannot be given to it.
        for pair in positions[self.known.len() - 1..].windows(2) {
            let m = move_between(pair[0], pair[1]).ok_or(FollowError::Gap)?;
            if pair[0].turn() == ours {
                return Err(FollowError::OtherMove);
            }
            #[cfg(any(feature = "rv32-bench", feature = "board-bench"))]
            let mark = machine.seconds();
            #[cfg(feature = "rv32-bench")]
            println!("start input");
            #[cfg(feature = "board-bench")]
            let started = start_time();
            machine.play(pair[0], m, stop)?;
            #[cfg(feature = "board-bench")]
            report_time("input", started, machine.seconds() - mark);
            #[cfg(feature = "rv32-bench")]
            println!("end {}", machine.seconds() - mark);
            self.remember(pair[1].clone(), machine.clone(), false);
        }
        // White's first move, or the machine takes the side it was waiting for.
        if self.known.last().is_some_and(|known| known.waits) {
            machine.go(stop)?;
        }
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        if option_env!("FEMTOCHESS_BENCH_REPLAY") == Some("1") {
            machine.isolate_search();
        }
        let entered = machine.seconds();
        #[cfg(all(
            feature = "m68k-jit",
            target_os = "espidf",
            not(feature = "board-bench")
        ))]
        let search_start = self.time.now();
        #[cfg(feature = "rv32-bench")]
        println!("start reply");
        #[cfg(feature = "board-bench")]
        let started = start_time();
        #[cfg(any(
            feature = "m68k-jit",
            feature = "h8-jit",
            feature = "avr-jit",
            feature = "arm-jit",
            feature = "sparc-jit"
        ))]
        let shown =
            crate::rv32::with_search(|| self.answer(&mut machine, position, longest, stop))?;
        #[cfg(not(any(
            feature = "m68k-jit",
            feature = "h8-jit",
            feature = "avr-jit",
            feature = "arm-jit",
            feature = "sparc-jit"
        )))]
        let shown = self.answer(&mut machine, position, longest, stop)?;
        #[cfg(feature = "board-bench")]
        report_time("search", started, machine.seconds() - entered);
        #[cfg(feature = "rv32-bench")]
        println!("end {}", machine.seconds() - entered);
        #[cfg(all(
            feature = "m68k-jit",
            target_os = "espidf",
            not(feature = "board-bench")
        ))]
        if self.speed == Speed::Fast {
            let elapsed = self.time.now() - search_start;
            let guest = machine.seconds() - entered;
            if elapsed > 0.0 {
                println!(
                    "vintage search: {guest:.3} guest s in {elapsed:.3} s, {:.2}x",
                    guest / elapsed
                );
            }
        }
        #[cfg(feature = "key-survey")]
        survey::thought(shown.at - entered);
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
            #[cfg(feature = "key-survey")]
            survey::note(survey::Press::Taken, machine.seconds() - begun);
            return Ok(shown);
        }
        if stop() {
            return Err(Halt::Stopped.into());
        }
        #[cfg(feature = "key-survey")]
        survey::note(survey::Press::Lost, machine.seconds() - begun);
        let Some(known) = self.known.last() else {
            return shown;
        };
        *machine = known.machine.clone();
        if known.waits {
            machine.go(stop)?;
        }
        machine.answer_within(position, longest, stop)
    }
}

/// What the last key pressed for "move now" did, for `examples/keys.rs`.
#[cfg(feature = "key-survey")]
pub mod survey {
    use std::cell::Cell;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Press {
        /// The machine showed a move.
        Taken,
        /// It showed none in good time.
        Lost,
    }

    thread_local! {
        static LAST: Cell<Option<(Press, f64)>> = const { Cell::new(None) };
        static THOUGHT: Cell<f64> = const { Cell::new(0.0) };
    }

    pub(super) fn note(press: Press, seconds: f64) {
        LAST.set(Some((press, seconds)));
    }

    pub(super) fn thought(seconds: f64) {
        THOUGHT.set(seconds);
    }

    /// What the key did, and how long after the search's start (seconds of the machine's time);
    /// once.
    pub fn last() -> Option<(Press, f64)> {
        LAST.take()
    }

    /// How long the last move took to be shown (seconds of the machine's time).
    pub fn seconds() -> f64 {
        THOUGHT.get()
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

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use femtochess_engines::Clock;
    use shakmaty::{Bitboard, Square};

    use super::*;
    use crate::player::keypad::{self, Keypad};
    use crate::player::pressure::{self, PressureBoard};
    use crate::player::sensors::{self, SensorBoard};
    use crate::player::sensory::{self, Sensory};

    const NEVER: fn() -> bool = || false;

    /// A machine that thinks for ever: its display and its LEDs stay dark. Its copies (the
    /// follower keeps some) share its clock.
    #[derive(Clone, Debug, Default)]
    struct Dark {
        seconds: Rc<Cell<f64>>,
    }

    impl Dark {
        #[expect(clippy::unnecessary_wraps, reason = "what every `run` below ends with")]
        fn wait(&self, seconds: f64) -> Result<(), Halt> {
            self.seconds.set(self.seconds.get() + seconds);
            Ok(())
        }

        fn now(&self) -> f64 {
            self.seconds.get()
        }
    }

    impl Keypad for Dark {
        fn shown_move(&mut self, _position: &Chess) -> Option<Move> {
            None
        }
    }

    impl SensorBoard for Dark {
        fn set_square(
            &mut self,
            _square: Square,
            _occupied: bool,
            seconds: f64,
            _stop: &dyn Fn() -> bool,
        ) -> Result<(), Halt> {
            self.wait(seconds)
        }

        fn press_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            Ok(())
        }

        fn shown_move(&mut self, _position: &Chess) -> Option<Move> {
            None
        }
    }

    impl PressureBoard for Dark {
        fn press_square(
            &mut self,
            _square: Square,
            seconds: f64,
            _stop: &dyn Fn() -> bool,
        ) -> Result<(), Halt> {
            self.wait(seconds)
        }

        fn press_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            Ok(())
        }

        fn look(&mut self) -> (Option<Square>, Option<Role>) {
            (None, None)
        }
    }

    impl Sensory for Dark {
        fn magnets(&self) -> bool {
            false
        }

        fn press_square(
            &mut self,
            _square: Square,
            seconds: f64,
            _stop: &dyn Fn() -> bool,
        ) -> Result<(), Halt> {
            self.wait(seconds)
        }

        fn set_square(
            &mut self,
            _square: Square,
            _occupied: bool,
            seconds: f64,
            _stop: &dyn Fn() -> bool,
        ) -> Result<(), Halt> {
            self.wait(seconds)
        }

        fn press_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            Ok(())
        }

        fn look(&mut self) -> Bitboard {
            Bitboard::EMPTY
        }

        fn promotion(&mut self, _to: Square) -> Result<Option<Role>, Halt> {
            Ok(None)
        }
    }

    impl Clocked for Dark {
        fn run(&mut self, seconds: f64, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            self.wait(seconds)
        }

        fn seconds(&self) -> f64 {
            self.now()
        }
    }

    /// Played by its keys.
    impl Hands for Dark {
        fn play(
            &mut self,
            _position: &Chess,
            _m: Move,
            _stop: &dyn Fn() -> bool,
        ) -> Result<(), Halt> {
            Ok(())
        }

        fn go(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            Ok(())
        }

        fn answer_within(
            &mut self,
            position: &Chess,
            longest: f64,
            stop: &dyn Fn() -> bool,
        ) -> Result<Shown, FollowError> {
            keypad::answer(self, position, longest, stop)
        }
    }

    /// The position after 1. e4, and the game to it.
    fn after_e4() -> (Chess, Vec<Chess>) {
        let start = Chess::default();
        let e4 = start
            .legal_moves()
            .into_iter()
            .find(|m| m.to() == Square::E4)
            .expect("e2e4");
        let mut position = start.clone();
        position.play_unchecked(e4);
        (position.clone(), vec![start, position])
    }

    fn movetime(seconds: u64) -> Limits {
        Limits {
            movetime: Some(Duration::from_secs(seconds)),
            ..Limits::default()
        }
    }

    /// The machine thought until `longest`, give or take a look.
    fn gave_up_at(thought: f64, longest: f64) {
        assert!(
            (longest..=longest + 1.0).contains(&thought),
            "thought {thought} s for {longest} s"
        );
    }

    #[test]
    fn the_machines_think_as_long_as_the_clocks_allow() {
        let (black, _) = after_e4();
        let white = Chess::default();
        // No clocks: the 4 hours.
        assert_eq!(longest(&Limits::default(), &white), LONGEST);
        // A time a move: ten times it and two minutes.
        assert_eq!(longest(&movetime(5), &white), 170.0);
        assert_eq!(longest(&movetime(150), &black), 1620.0);
        // CompuChess's 2 hours a move: the 4 hours, no more.
        assert_eq!(longest(&movetime(7200), &white), LONGEST);
        // Clocks: the side to move's time left, its increment and two minutes.
        let clocks = Limits {
            clock: Some(Clock {
                white: Duration::from_secs(600),
                black: Duration::from_secs(300),
                increment: Duration::from_secs(2),
                moves_to_go: Some(20),
            }),
            ..Limits::default()
        };
        assert_eq!(longest(&clocks, &white), 722.0);
        assert_eq!(longest(&clocks, &black), 422.0);
    }

    #[test]
    fn a_machine_that_shows_no_move_gives_up_at_the_deadline() {
        let position = Chess::default();
        let mut dark = Dark::default();
        let answer = keypad::answer(&mut dark, &position, 75.0, &NEVER);
        assert_eq!(answer, Err(FollowError::Silent));
        gave_up_at(dark.now(), 75.0);
        let mut dark = Dark::default();
        let answer = sensors::answer(&mut dark, &position, 75.0, &NEVER);
        assert_eq!(answer, Err(FollowError::Silent));
        gave_up_at(dark.now(), 75.0);
        let mut dark = Dark::default();
        let answer = pressure::answer(&mut dark, &position, 75.0, &NEVER);
        assert_eq!(answer, Err(FollowError::Silent));
        gave_up_at(dark.now(), 75.0);
        let mut dark = Dark::default();
        let answer = sensory::answer(&mut dark, &position, 75.0, &NEVER);
        assert_eq!(answer, Err(FollowError::Silent));
        gave_up_at(dark.now(), 75.0);
    }

    #[test]
    fn a_followed_machine_gives_up_when_the_clocks_say() {
        let (position, history) = after_e4();
        for (limits, deadline) in [(movetime(5), 170.0), (Limits::default(), LONGEST)] {
            let dark = Dark::default();
            let clock = dark.seconds.clone();
            let mut follower = Follower::default();
            let found = follower.find(
                || Ok(dark),
                &position,
                &history,
                longest(&limits, &position),
                &NEVER,
            );
            assert_eq!(found, Err(FollowError::Silent));
            gave_up_at(clock.get(), deadline);
        }
    }

    // ---- Real time and live machines ----

    /// A wall clock that moves only when told: a wait takes no time, the clock jumps to its end.
    #[derive(Debug, Default)]
    pub(crate) struct Fake {
        now: Mutex<f64>,
    }

    impl Fake {
        fn advance(&self, seconds: f64) {
            *self.lock() += seconds;
        }

        fn lock(&self) -> MutexGuard<'_, f64> {
            self.now.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    impl Time for Fake {
        fn now(&self) -> f64 {
            *self.lock()
        }

        fn wait_until(&self, until: f64, stop: &dyn Fn() -> bool) -> bool {
            if stop() {
                return false;
            }
            let mut now = self.lock();
            *now = now.max(until);
            true
        }
    }

    /// How long a [`Thinker`]'s player takes to enter a move on its board, and to make its own
    /// move there (seconds of its time).
    const ENTRY: f64 = 2.0;
    const PLACING: f64 = 1.5;
    /// How often a [`Thinker`] is looked at.
    const GLANCE: f64 = 0.25;

    /// A machine with a permanent brain: it shows its move (the first legal one) `think` seconds
    /// of its time after the player's, sooner by what it thought on the player's turn when the
    /// player played the move it expected (their first legal one). Its host takes `slowness`
    /// seconds of the fake clock for each second of the machine's.
    #[derive(Clone, Debug)]
    struct Thinker {
        seconds: f64,
        host: Arc<Fake>,
        slowness: f64,
        think: f64,
        /// The thinking still to do on its move, while it thinks.
        thinking: Option<f64>,
        /// What it thought on the player's turn, on the move it expects.
        pondered: f64,
        expected: Option<Move>,
    }

    impl Thinker {
        fn new(host: &Arc<Fake>, think: f64, slowness: f64) -> Thinker {
            Thinker {
                seconds: 0.0,
                host: host.clone(),
                slowness,
                think,
                thinking: None,
                pondered: 0.0,
                expected: None,
            }
        }
    }

    impl Clocked for Thinker {
        fn run(&mut self, seconds: f64, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            self.seconds += seconds;
            self.host.advance(seconds * self.slowness);
            match self.thinking.as_mut() {
                Some(left) => *left -= seconds,
                None => self.pondered += seconds,
            }
            Ok(())
        }

        fn seconds(&self) -> f64 {
            self.seconds
        }
    }

    impl Hands for Thinker {
        fn play(
            &mut self,
            _position: &Chess,
            m: Move,
            stop: &dyn Fn() -> bool,
        ) -> Result<(), Halt> {
            self.run(ENTRY, stop)?;
            let head_start = if self.expected == Some(m) {
                self.pondered
            } else {
                0.0
            };
            self.thinking = Some((self.think - head_start).max(0.0));
            self.pondered = 0.0;
            Ok(())
        }

        fn go(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            self.thinking = Some(self.think);
            Ok(())
        }

        fn answer_within(
            &mut self,
            position: &Chess,
            longest: f64,
            stop: &dyn Fn() -> bool,
        ) -> Result<Shown, FollowError> {
            let start = self.seconds;
            while self.thinking.is_some_and(|left| left > 0.0) {
                if stop() {
                    return Err(Halt::Stopped.into());
                }
                if self.seconds - start >= longest {
                    return Err(FollowError::Silent);
                }
                self.run(GLANCE, stop)?;
            }
            let at = self.seconds;
            self.thinking = None;
            let moves = position.legal_moves();
            let m = *moves.first().ok_or(FollowError::Silent)?;
            let mut after = position.clone();
            after.play_unchecked(m);
            self.expected = after.legal_moves().first().copied();
            self.run(PLACING, stop)?;
            Ok(Shown { m, at })
        }
    }

    /// A follower at `speed` on the fake clock `wall`.
    fn follower(speed: Speed, wall: &Arc<Fake>) -> Follower<Thinker> {
        let mut follower = Follower::default();
        follower.set_speed(speed);
        follower.set_time(wall.clone());
        follower
    }

    /// The machine's move found at once, `think` seconds a move on a host `slowness` times as
    /// slow; the fake clock's time when it was given.
    fn answered(speed: Speed, think: f64, slowness: f64) -> (Result<Move, FollowError>, f64) {
        let wall = Arc::new(Fake::default());
        let (position, history) = after_e4();
        let thinker = Thinker::new(&wall, think, slowness);
        let mut follower = follower(speed, &wall);
        let found = follower.find(|| Ok(thinker), &position, &history, LONGEST, &NEVER);
        (found, wall.now())
    }

    /// The live machine run on until it has caught the wall clock up.
    fn idle_until_in_step(follower: &mut Follower<Thinker>) {
        for _ in 0..100_000 {
            match follower.idle() {
                Some(wait) if wait > Duration::ZERO => return,
                Some(_) => {}
                None => panic!("no machine is live"),
            }
        }
        panic!("the live machine never caught up");
    }

    /// The game after 1. e4 and the machine's answer to it, the player's move then played: the
    /// one the machine expects, or another.
    fn next_move(position: &Chess, history: &[Chess], ours: Move, expected: bool) -> Vec<Chess> {
        let mut game = history.to_vec();
        let mut after = position.clone();
        after.play_unchecked(ours);
        game.push(after.clone());
        let moves = after.legal_moves();
        let theirs = if expected { moves[0] } else { moves[1] };
        after.play_unchecked(theirs);
        game.push(after);
        game
    }

    #[test]
    fn the_options_set_the_speed() {
        let mut follower = Follower::<Thinker>::default();
        assert_eq!(follower.speed(), Speed::Fast);
        assert!(follower.set_option("realtime", "live"));
        assert_eq!(follower.speed(), Speed::Live);
        assert!(follower.set_option(REAL_TIME, "real"));
        assert_eq!(follower.speed(), Speed::Real);
        assert!(follower.set_option(REAL_TIME, "sometimes"));
        assert_eq!(follower.speed(), Speed::Real);
        assert!(follower.set_option(REAL_TIME, "off"));
        assert_eq!(follower.speed(), Speed::Fast);
        assert!(!follower.set_option("Level", "a1"));
        assert_eq!(follower.idle(), None);
    }

    /// Real time: the move given when the machine showed it, thirty seconds after the player's
    /// move came; neither the player's move entered on its board nor its own made there delays
    /// it. As fast as the host allows: at once.
    #[test]
    fn a_machine_in_real_time_answers_when_it_shows_its_move() {
        let (found, given) = answered(Speed::Real, 30.0, 0.0);
        assert!(found.is_ok());
        assert_eq!(given, 30.0);
        let (found, given) = answered(Speed::Fast, 30.0, 0.0);
        assert!(found.is_ok());
        assert_eq!(given, 0.0);
    }

    /// A host twice as slow as the machine: the move given when the emulation found it (its
    /// hands' time included), no later.
    #[test]
    fn a_machine_slower_than_real_time_is_not_held_back() {
        let (found, given) = answered(Speed::Real, 30.0, 2.0);
        assert!(found.is_ok());
        assert_eq!(given, 2.0 * (ENTRY + 30.0 + PLACING));
    }

    /// The stop flag ends the wait at once, on the host's clock: no move.
    #[test]
    fn the_stop_flag_ends_the_wait_at_once() {
        let (position, history) = after_e4();
        let thinker = Thinker::new(&Arc::new(Fake::default()), 3600.0, 0.0);
        let mut follower = Follower::default();
        follower.set_speed(Speed::Live);
        let stopped = Arc::new(AtomicBool::new(false));
        let flag = stopped.clone();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            flag.store(true, Ordering::Relaxed);
        });
        let begun = Instant::now();
        let stop = || stopped.load(Ordering::Relaxed);
        let found = follower.find(|| Ok(thinker), &position, &history, LONGEST, &stop);
        let waited = begun.elapsed();
        assert!(stopper.join().is_ok());
        assert_eq!(found, Err(Halt::Stopped.into()));
        assert!(waited < Duration::from_millis(500), "{waited:?}");
        assert!(!follower.is_live());
    }

    /// Live: the machine runs on while the player thinks, in step with the wall clock (its
    /// hands' time on its board waited out first); the player's move is entered on it.
    #[test]
    fn a_live_machine_runs_on_the_players_time() {
        let wall = Arc::new(Fake::default());
        let (position, history) = after_e4();
        let mut follower = follower(Speed::Live, &wall);
        let thinker = Thinker::new(&wall, 30.0, 0.0);
        let ours = follower
            .find(|| Ok(thinker), &position, &history, LONGEST, &NEVER)
            .expect("its move");
        assert_eq!(wall.now(), 30.0);
        // Its move showed at 32 s of its time (2 s to enter 1. e4, 30 s to think), was made on
        // its board by 33.5 s: until the wall clock is there, it waits.
        assert_eq!(follower.live_seconds(), Some(ENTRY + 30.0 + PLACING));
        let wait = follower.idle().expect("live");
        assert!(wait >= Duration::from_secs(1), "{wait:?}");
        assert_eq!(follower.live_seconds(), Some(ENTRY + 30.0 + PLACING));
        // The player thinks twenty seconds: so does the machine.
        wall.advance(20.0);
        idle_until_in_step(&mut follower);
        let seconds = follower.live_seconds().expect("live");
        assert!(
            (ENTRY + 30.0 + 20.0 - BACKGROUND..=ENTRY + 30.0 + 20.0).contains(&seconds),
            "{seconds}"
        );
        // The player's move, as the machine expected it: it pondered on it, and answers sooner.
        let game = next_move(&position, &history, ours, true);
        let now = wall.now();
        let found = follower.find(
            || panic!("the live machine"),
            &game[3],
            &game,
            LONGEST,
            &NEVER,
        );
        assert_eq!(found, Ok(game[3].legal_moves()[0]));
        let thought = wall.now() - now;
        assert!(thought < 10.0, "{thought}");
        assert!(follower.is_live());
    }

    /// Another move than the one it expected: the whole thirty seconds.
    #[test]
    fn a_live_machine_that_guessed_wrong_thinks_its_whole_time() {
        let wall = Arc::new(Fake::default());
        let (position, history) = after_e4();
        let mut follower = follower(Speed::Live, &wall);
        let thinker = Thinker::new(&wall, 30.0, 0.0);
        let ours = follower
            .find(|| Ok(thinker), &position, &history, LONGEST, &NEVER)
            .expect("its move");
        wall.advance(20.0);
        idle_until_in_step(&mut follower);
        let game = next_move(&position, &history, ours, false);
        let now = wall.now();
        let found = follower.find(
            || panic!("the live machine"),
            &game[3],
            &game,
            LONGEST,
            &NEVER,
        );
        assert!(found.is_ok());
        assert_eq!(wall.now() - now, 30.0);
    }

    /// A takeback: the live machine is switched off, the copy kept at the ply takes over (it
    /// thinks its thirty seconds again, from where it was); a game that does not start from the
    /// starting position, a stop, a new game or another speed switch it off too.
    #[test]
    fn a_takeback_falls_back_to_the_copies() {
        let wall = Arc::new(Fake::default());
        let (position, history) = after_e4();
        let mut follower = follower(Speed::Live, &wall);
        let thinker = Thinker::new(&wall, 30.0, 0.0);
        let ours = follower
            .find(|| Ok(thinker), &position, &history, LONGEST, &NEVER)
            .expect("its move");
        wall.advance(20.0);
        idle_until_in_step(&mut follower);
        // Its move taken back: asked again after 1. e4.
        let now = wall.now();
        let again = follower.find(
            || panic!("the copy after 1. e4"),
            &position,
            &history,
            LONGEST,
            &NEVER,
        );
        assert_eq!(again, Ok(ours));
        assert_eq!(wall.now() - now, 30.0);
        // The copy went on from 2 s of its time, not from the live machine's 52 s.
        assert_eq!(follower.live_seconds(), Some(ENTRY + 30.0 + PLACING));

        let stopped = follower.find(
            || panic!("the live machine"),
            &next_move(&position, &history, ours, true)[3],
            &next_move(&position, &history, ours, true),
            LONGEST,
            &|| true,
        );
        assert_eq!(stopped, Err(Halt::Stopped.into()));
        assert!(!follower.is_live());

        let found = follower.find(|| panic!("the copy"), &position, &history, LONGEST, &NEVER);
        assert_eq!(found, Ok(ours));
        assert!(follower.is_live());
        let elsewhere = history[1].clone();
        assert_eq!(
            follower.find(
                || panic!("no machine"),
                &elsewhere,
                std::slice::from_ref(&elsewhere),
                LONGEST,
                &NEVER,
            ),
            Err(FollowError::OtherStart)
        );
        assert!(!follower.is_live());

        let found = follower.find(|| panic!("the copy"), &position, &history, LONGEST, &NEVER);
        assert_eq!(found, Ok(ours));
        assert!(follower.is_live());
        follower.set_option(REAL_TIME, "real");
        assert!(!follower.is_live());
        follower.set_speed(Speed::Live);
        let found = follower.find(|| panic!("the copy"), &position, &history, LONGEST, &NEVER);
        assert_eq!(found, Ok(ours));
        assert!(follower.is_live());
        follower.clear();
        assert!(!follower.is_live());
        assert_eq!(follower.idle(), None);
    }

    /// A machine that thinks ten seconds and plays its first legal move. Its key makes it play
    /// the side to move; pressed while it thinks, it plays at once, or (`lost`) stops for good.
    #[derive(Clone, Debug)]
    struct Toy {
        seconds: f64,
        thinks: Option<f64>,
        lost: bool,
        hurried: bool,
    }

    impl Clocked for Toy {
        fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            if stop() {
                return Err(Halt::Stopped);
            }
            self.seconds += seconds;
            Ok(())
        }

        fn seconds(&self) -> f64 {
            self.seconds
        }
    }

    impl Hands for Toy {
        fn play(&mut self, _: &Chess, _: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            self.run(1.0, stop)?;
            self.thinks = Some(self.seconds + 10.0);
            Ok(())
        }

        fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            self.run(0.5, stop)?;
            self.hurried = self.thinks.is_some();
            self.thinks = match self.thinks {
                Some(_) if self.lost => Some(f64::MAX),
                Some(_) => Some(self.seconds),
                None => Some(self.seconds + 10.0),
            };
            Ok(())
        }

        fn answer_within(
            &mut self,
            position: &Chess,
            longest: f64,
            stop: &dyn Fn() -> bool,
        ) -> Result<Shown, FollowError> {
            let end = self.seconds + longest;
            while self.thinks.is_none_or(|at| self.seconds < at) {
                if self.seconds > end {
                    return Err(FollowError::Silent);
                }
                self.run(0.25, stop)?;
            }
            self.thinks = None;
            Ok(Shown {
                m: position.legal_moves()[0],
                at: self.seconds,
            })
        }
    }

    /// The game's next move by the player, then the machine's; or the machine's alone.
    fn next(
        follower: &mut Follower<Toy>,
        lost: bool,
        game: &mut Vec<Chess>,
        player: bool,
    ) -> Option<Move> {
        let step = |game: &mut Vec<Chess>, m: Move| {
            let mut after = game.last().cloned().unwrap_or_default();
            after.play_unchecked(m);
            game.push(after);
        };
        if player {
            let moves = game.last()?.legal_moves();
            step(game, moves[moves.len() - 1]);
        }
        let toy = Toy {
            seconds: 0.0,
            thinks: None,
            lost,
            hurried: false,
        };
        let position = game.last()?.clone();
        let m = follower
            .find(|| Ok(toy), &position, game, 60.0, &NEVER)
            .ok()?;
        step(game, m);
        Some(m)
    }

    fn thought(follower: &Follower<Toy>) -> f64 {
        let known = &follower.known;
        let [.., before, after] = known.as_slice() else {
            panic!("two positions")
        };
        after.machine.seconds - before.machine.seconds
    }

    /// "Move now": its key pressed after a second, the move comes; a machine lost by the key
    /// thinks again from the start, and plays.
    #[test]
    fn hurried() {
        for lost in [false, true] {
            let mut follower = Follower::default();
            let mut game = vec![Chess::default()];
            next(&mut follower, lost, &mut game, true).expect("a move");
            assert!((9.9..10.5).contains(&thought(&follower)));
            let hurry = StopFlag::new();
            hurry.stop();
            follower.hurried_by(&hurry);
            next(&mut follower, lost, &mut game, true).expect("a move");
            let last = follower.known.last().expect("known");
            assert_eq!(last.machine.hurried, !lost);
            let seconds = thought(&follower);
            assert!(
                if lost { seconds > 9.9 } else { seconds < 2.5 },
                "{seconds}"
            );
        }
    }

    /// The machine takes the other side on the player's turn, and gives it back; the copies kept
    /// at each ply follow a change taken back before its move is made.
    #[test]
    fn sides_changed() {
        let mut follower = Follower::default();
        let mut game = vec![Chess::default()];
        // White from the start, then Black on the player's turn, and White again.
        for player in [false, true, false, true, false, true] {
            assert!(next(&mut follower, false, &mut game, player).is_some());
        }
        assert_eq!(follower.known.len(), game.len());
        // Its move not made after all: the player's is, and it answers.
        assert!(next(&mut follower, false, &mut game, false).is_some());
        game.pop();
        assert!(next(&mut follower, false, &mut game, true).is_some());
        assert_eq!(follower.known.len(), game.len());
    }
}

#[cfg(feature = "board-bench")]
static COUNTERS: std::sync::OnceLock<fn(bool) -> [u64; 15]> = std::sync::OnceLock::new();

#[cfg(feature = "bench-waits")]
static CLOCK: std::sync::OnceLock<fn() -> u32> = std::sync::OnceLock::new();

#[cfg(feature = "bench-waits")]
pub fn install_clock(read: fn() -> u32) {
    let _ = CLOCK.set(read);
}

#[cfg(feature = "bench-waits")]
pub(crate) fn stamp() -> u32 {
    CLOCK.get().map_or(0, |read| read())
}

#[cfg(feature = "bench-waits")]
thread_local! {
    static LOCAL: std::cell::Cell<[u64; 4]> = const { std::cell::Cell::new([0; 4]) };
}

#[cfg(feature = "bench-waits")]
pub(crate) use crate::cpu::linked::{entry as linked_entry, step as linked_step};

#[cfg(feature = "bench-waits")]
static WAITS: std::sync::Mutex<[[u64; 4]; 2]> = std::sync::Mutex::new([[0; 4]; 2]);

/// The counts, whole even after a panic: they are only added to.
#[cfg(feature = "bench-waits")]
fn waits() -> std::sync::MutexGuard<'static, [[u64; 4]; 2]> {
    WAITS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(feature = "bench-waits")]
pub(crate) fn reset_cycles() {
    LOCAL.set([0; 4]);
}

#[cfg(feature = "bench-waits")]
pub(crate) fn record_cycles(index: usize, start: u32, wait: u32) {
    let elapsed = stamp().wrapping_sub(start);
    let mut totals = LOCAL.get();
    totals[index] += u64::from(elapsed.saturating_sub(wait));
    totals[1] += u64::from(wait);
    LOCAL.set(totals);
}

#[cfg(feature = "bench-waits")]
pub(crate) fn collect_cycles(role: usize) {
    let sample = LOCAL.replace([0; 4]);
    for (total, value) in waits()[role].iter_mut().zip(sample) {
        *total += value;
    }
}

/// Engine cycles, both cores' L1 misses and core 1 cache traffic.
/// The array order matches femto_bench_cache_sample on CoreP4X.
#[cfg(feature = "board-bench")]
pub fn install_counters(sample: fn(bool) -> [u64; 15]) {
    let _ = COUNTERS.set(sample);
}

#[cfg(feature = "board-bench")]
pub(crate) fn start_time() -> (Instant, Option<[u64; 15]>) {
    #[cfg(feature = "bench-waits")]
    {
        crate::cpu::linked::reset();
        *waits() = [[0; 4]; 2];
    }
    (Instant::now(), COUNTERS.get().map(|sample| sample(true)))
}

/// Both clocks in microseconds, sampled before any serial output.
#[cfg(feature = "board-bench")]
pub(crate) fn report_time(
    phase: &str,
    (started, before): (Instant, Option<[u64; 15]>),
    guest: f64,
) {
    let wall = started.elapsed().as_micros();
    if let (Some(before), Some(sample)) = (before, COUNTERS.get()) {
        let now = sample(false);
        let counts: [u64; 15] = std::array::from_fn(|i| now[i].wrapping_sub(before[i]));
        let [
            cycles,
            i0,
            i1,
            d0,
            d1,
            ih,
            ic,
            ir,
            lh,
            lm,
            lr,
            dr,
            dw,
            er,
            ew,
        ] = counts;
        println!("P4COUNTERS {phase} {cycles} {i0} {i1} {d0} {d1}");
        println!("P4CACHE {phase} {ih} {ic} {ir} {lh} {lm} {lr} {dr} {dw} {er} {ew}");
    }
    #[cfg(feature = "bench-waits")]
    {
        let [entries, early, steps] = crate::cpu::linked::counts();
        if entries != 0 || steps != 0 {
            println!("P4LINKED {phase} {entries} {early} {steps}");
        }
        let samples = *waits();
        if samples != [[0; 4]; 2] {
            for (role, [work, native, rust, fallback]) in
                ["primary", "secondary"].into_iter().zip(samples)
            {
                println!("P4WAIT {phase} {role} {work} {native} {rust} {fallback}");
            }
        }
    }
    println!("BOARDTEST PHASE {phase} {:.0} {wall}", guest * 1e6);
}
