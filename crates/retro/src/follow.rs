//! A machine on its ROM kept in step with a game, as Sandro Ronco's `mame-chessengine` plays
//! them (BSD-3-Clause): the other side's moves made by hand on its board, its own move read on
//! its LEDs, and a copy of the machine after each position of the game to go back to on a
//! takeback. The Mephisto and Novag machines share it.
//!
//! The machine's thinking is bounded by the game's clocks ([`longest`]): a machine that shows no
//! move by then (it claims a draw, shows its mate, played an illegal move, its program crashed)
//! gives up, as one gone astray.

use femtochess_engines::Limits;
use shakmaty::{CastlingSide, Chess, Color, Move, Position, Role, Square};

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

/// Why a run stopped early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Halt {
    Stopped,
    /// The CPU met an instruction it cannot run.
    Crashed,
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

/// A machine played by hand.
pub trait Hands: Clocked + Clone {
    /// Plays `m`, the other side's move in `position`, on the machine's board.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// Asks the machine to play White from the starting position.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// Lets the machine think until it shows its move in `position`, and completes the move on
    /// its board; `None` if it shows none within `longest` seconds of its time, or was stopped.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown>;
    /// [`Hands::answer_within`]'s move, the machine given [`LONGEST`].
    fn answer(&mut self, position: &Chess, stop: &dyn Fn() -> bool) -> Option<Move> {
        self.answer_within(position, LONGEST, stop)
            .map(|shown| shown.m)
    }
}

/// The machine after each position of the game so far (waiting for that side's move, or
/// thinking about it).
#[derive(Clone, Debug)]
pub struct Follower<M> {
    known: Vec<(Chess, M)>,
}

impl<M> Default for Follower<M> {
    fn default() -> Self {
        Follower { known: Vec::new() }
    }
}

impl<M: Hands> Follower<M> {
    /// Forgets the game: the next move starts from a machine switched on.
    pub fn clear(&mut self) {
        self.known.clear();
    }

    /// The machine's move in `position` after the game `history`, or `None` if it cannot follow
    /// the game (it did not start from the starting position, or its own move was replaced),
    /// shows no move within `longest` seconds of its time ([`longest`]), or was stopped.
    /// `switched_on` gives the machine at the starting position, at its level.
    pub fn find(
        &mut self,
        switched_on: impl FnOnce() -> Result<M, Halt>,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        let positions: Vec<&Chess> = if history.last().is_some_and(|last| last == position) {
            history.iter().collect()
        } else {
            history.iter().chain([position]).collect()
        };
        if *positions[0] != Chess::default() {
            return None;
        }
        let ours = position.turn();
        // The longest stretch of the game the machine already knows.
        let same = self
            .known
            .iter()
            .zip(&positions)
            .take_while(|((known, _), p)| known == **p)
            .count();
        self.known.truncate(same);
        let mut machine = match self.known.last() {
            Some((_, m)) => m.clone(),
            None => {
                let m = switched_on().ok()?;
                self.known.push((Chess::default(), m.clone()));
                m
            }
        };
        // The rest of the game on the board: the other side's moves by hand; a move of the
        // machine's side it did not choose cannot be given to it.
        for pair in positions[self.known.len() - 1..].windows(2) {
            let m = move_between(pair[0], pair[1])?;
            if pair[0].turn() == ours {
                return None;
            }
            machine.play(pair[0], m, stop).ok()?;
            self.known.push((pair[1].clone(), machine.clone()));
        }
        if position.turn() == Color::White && *position == Chess::default() {
            machine.go(stop).ok()?;
        }
        let m = machine.answer_within(position, longest, stop)?.m;
        let mut after = position.clone();
        after.play_unchecked(m);
        self.known.push((after, machine));
        Some(m)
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
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use femtochess_engines::Clock;
    use shakmaty::{Bitboard, Square};

    use super::*;
    use crate::keypad::{self, Keypad};
    use crate::mephisto::Key;
    use crate::pressure::{self, PressureBoard};
    use crate::r65c02::{self, Sensory};
    use crate::sensors::{self, SensorBoard};

    const NEVER: fn() -> bool = || false;

    /// A machine that thinks for ever: its display and its LEDs stay dark. Its copies (the
    /// follower keeps some) share its clock.
    #[derive(Clone, Debug, Default)]
    struct Dark {
        seconds: Rc<Cell<f64>>,
    }

    impl Dark {
        fn wait(&self, seconds: f64) -> Result<(), Halt> {
            self.seconds.set(self.seconds.get() + seconds);
            Ok(())
        }

        fn now(&self) -> f64 {
            self.seconds.get()
        }
    }

    impl Keypad for Dark {
        fn run(&mut self, seconds: f64, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            self.wait(seconds)
        }

        fn seconds(&self) -> f64 {
            self.now()
        }

        fn shown_move(&mut self, _position: &Chess) -> Option<Move> {
            None
        }
    }

    impl SensorBoard for Dark {
        fn run(&mut self, seconds: f64, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            self.wait(seconds)
        }

        fn seconds(&self) -> f64 {
            self.now()
        }

        fn press(&mut self, _key: Key, seconds: f64, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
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

        fn display_text(&self) -> String {
            String::new()
        }

        fn display(&self) -> [u8; 4] {
            [0; 4]
        }

        fn promotion_key(&self, _role: Role) -> Key {
            Key::Ent
        }

        fn promotion_pages(&self) -> Option<(&'static [Key], Key, Key)> {
            None
        }

        fn shown_move(&mut self, _position: &Chess) -> Option<Move> {
            None
        }
    }

    impl PressureBoard for Dark {
        fn run(&mut self, seconds: f64, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            self.wait(seconds)
        }

        fn seconds(&self) -> f64 {
            self.now()
        }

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
        fn run(&mut self, seconds: f64, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            self.wait(seconds)
        }

        fn seconds(&self) -> f64 {
            self.now()
        }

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

        fn promotion(&mut self, _to: Square) -> Option<Role> {
            None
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
        ) -> Option<Shown> {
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
        assert_eq!(keypad::answer(&mut dark, &position, 75.0, &NEVER), None);
        gave_up_at(dark.now(), 75.0);
        let mut dark = Dark::default();
        assert_eq!(sensors::answer(&mut dark, &position, 75.0, &NEVER), None);
        gave_up_at(dark.now(), 75.0);
        let mut dark = Dark::default();
        assert_eq!(pressure::answer(&mut dark, &position, 75.0, &NEVER), None);
        gave_up_at(dark.now(), 75.0);
        let mut dark = Dark::default();
        assert_eq!(r65c02::answer(&mut dark, &position, 75.0, &NEVER), None);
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
            assert_eq!(found, None);
            gave_up_at(clock.get(), deadline);
        }
    }
}
