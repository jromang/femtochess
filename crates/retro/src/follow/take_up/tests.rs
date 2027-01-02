use std::cell::Cell;
use std::rc::Rc;

use shakmaty::uci::UciMove;

use super::super::{Clocked, Shown};
use super::*;

const NEVER: fn() -> bool = || false;

/// How long the machine thinks over each move, and its hands take.
const THINKING: f64 = 10.0;
const HANDS: f64 = 1.0;

/// How a machine chooses the first, the second… of its legal moves.
#[derive(Clone, Copy, Debug)]
enum Chooses {
    First,
    /// By a counter read when it begins to think, which changes twenty times a second.
    ByCounter,
    /// The first; asked for it while it thinks, one that depends on how far it is.
    AsItThinks,
}

/// A machine that shares the count of its searches with its copies.
#[derive(Clone, Debug)]
struct Fake {
    chooses: Chooses,
    seconds: f64,
    begun: f64,
    hurried: bool,
    searches: Rc<Cell<usize>>,
}

impl Fake {
    fn new(chooses: Chooses) -> Fake {
        Fake {
            chooses,
            seconds: 0.0,
            begun: 0.0,
            hurried: false,
            searches: Rc::default(),
        }
    }

    fn thinks(&mut self) {
        self.seconds += HANDS;
        self.begun = self.seconds;
        self.hurried = false;
    }
}

impl Clocked for Fake {
    fn run(&mut self, seconds: f64, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.seconds += seconds;
        Ok(())
    }

    fn seconds(&self) -> f64 {
        self.seconds
    }
}

impl Hands for Fake {
    fn play(&mut self, _: &Chess, _: Move, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.thinks();
        Ok(())
    }

    fn go(&mut self, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.thinks();
        Ok(())
    }

    fn hurry(&mut self, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.hurried = true;
        Ok(())
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        if stop() {
            return Err(Halt::Stopped.into());
        }
        self.searches.set(self.searches.get() + 1);
        let left = self.begun + THINKING - self.seconds;
        if !self.hurried && longest < left {
            self.seconds += longest;
            return Err(FollowError::Silent);
        }
        let n = match self.chooses {
            Chooses::AsItThinks if self.hurried => self.seconds - self.begun,
            Chooses::First | Chooses::AsItThinks => 0.0,
            Chooses::ByCounter => self.begun * 20.0,
        };
        if !self.hurried {
            self.seconds += left;
        }
        let moves = position.legal_moves();
        let shown = Shown {
            m: moves[n as usize % moves.len()],
            at: self.seconds,
        };
        self.seconds += HANDS;
        Ok(shown)
    }
}

/// The positions of the game `moves`, from the first.
fn game(moves: &str) -> Vec<Chess> {
    let mut game = vec![Chess::default()];
    for uci in moves.split_whitespace() {
        let mut next = game[game.len() - 1].clone();
        let uci: UciMove = uci.parse().expect("UCI");
        next.play_unchecked(uci.to_move(&next).expect("legal"));
        game.push(next);
    }
    game
}

/// 1. e4, answered by the machine's `n`th legal move, 2. d4.
fn answered(n: usize) -> Vec<Chess> {
    let mut game = game("e2e4");
    let after = |position: &Chess, m: Move| {
        let mut after = position.clone();
        after.play_unchecked(m);
        after
    };
    let position = &game[1];
    game.push(after(position, position.legal_moves()[n]));
    let d4 = "d2d4".parse::<UciMove>().expect("UCI");
    let d4 = d4.to_move(&game[2]).expect("legal");
    game.push(after(&game[2], d4));
    game
}

struct Taker {
    follower: Follower<Fake>,
    machine: Fake,
}

impl Taker {
    fn new(chooses: Chooses) -> Taker {
        Taker {
            follower: Follower::default(),
            machine: Fake::new(chooses),
        }
    }

    fn take_up(&mut self, game: &[Chess], stop: &dyn Fn() -> bool) -> Result<(), FollowError> {
        let machine = self.machine.clone();
        self.follower
            .take_up(|| Ok(machine), game, Color::Black, 100.0, stop)
    }

    fn find(&mut self, game: &[Chess]) -> Result<Move, FollowError> {
        let machine = self.machine.clone();
        let position = game.last().expect("a position");
        self.follower
            .find(|| Ok(machine), position, game, 100.0, &NEVER)
    }

    fn searches(&self) -> usize {
        self.machine.searches.get()
    }
}

/// The moves that the machine chooses again are its own, thought over once; the search that follows
/// has only its new one to find.
#[test]
fn a_machine_finds_its_own_moves_again() {
    let game = answered(0);
    let mut taker = Taker::new(Chooses::First);
    assert_eq!(taker.take_up(&game, &NEVER), Ok(()));
    assert_eq!(taker.searches(), 1);
    assert_eq!(taker.take_up(&game, &NEVER), Ok(()));
    assert_eq!(taker.searches(), 1, "there already");
    assert!(taker.find(&game).is_ok());
    assert_eq!(taker.searches(), 2);
}

/// A move drawn from a counter comes back once the player's was entered at the right time, and one
/// that it held for a time once it is asked for it then.
#[test]
fn the_moves_that_depend_on_the_time_are_found() {
    for (chooses, n) in [(Chooses::ByCounter, 7), (Chooses::AsItThinks, 4)] {
        let game = answered(n);
        let mut taker = Taker::new(chooses);
        assert_eq!(taker.take_up(&game, &NEVER), Ok(()), "{chooses:?}");
        assert!(taker.searches() > 1);
        assert!(taker.find(&game).is_ok());
    }
}

/// Without having taken up the game first, the search does it.
#[test]
fn a_search_takes_up_the_game_by_itself() {
    let mut taker = Taker::new(Chooses::First);
    assert!(taker.find(&answered(0)).is_ok());
    assert_eq!(taker.searches(), 2);
}

/// Clients can supply the current position separately, including on White's
/// first turn. Both forms must rewind to the same snapshot on a repeated go.
#[test]
fn a_separate_final_position_is_entered_exactly_once() {
    for history in [game(""), game("e2e4"), answered(0)] {
        let (position, earlier) = history
            .split_last()
            .expect("a game has an initial position");
        let expected = Taker::new(Chooses::First)
            .find(&history)
            .expect("a legal reply");
        let mut taker = Taker::new(Chooses::First);
        let machine = taker.machine.clone();
        let found = taker
            .follower
            .find(|| Ok(machine), position, earlier, 100.0, &NEVER);
        assert_eq!(found, Ok(expected));
        let searches = taker.searches();
        assert_eq!(taker.find(&history), Ok(expected));
        assert_eq!(taker.searches(), searches + 1);
    }
}

/// Replaying White's first move requires the play key on the starting
/// position. There is no preceding player input to restore.
#[test]
fn white_can_resume_after_a_retried_first_move() {
    let start = Chess::default();
    let mut after = start.clone();
    after.play_unchecked(start.legal_moves()[4]);
    let mut taker = Taker::new(Chooses::AsItThinks);
    let machine = taker.machine.clone();
    let history = [start, after];
    assert_eq!(
        taker
            .follower
            .take_up(|| Ok(machine), &history, Color::White, 100.0, &NEVER),
        Ok(())
    );
    assert!(taker.searches() > 1);
    let searches = taker.searches();
    assert!(taker.find(&history).is_ok());
    assert_eq!(taker.searches(), searches + 1);
}

/// A move that it does not find is told, at once the next time; an earlier position can be gone on
/// from.
#[test]
fn a_move_never_found_is_told_once_and_for_all() {
    let game = answered(5);
    let mut taker = Taker::new(Chooses::First);
    assert_eq!(taker.take_up(&game, &NEVER), Err(FollowError::OtherMove));
    let searches = taker.searches();
    assert_eq!(taker.take_up(&game, &NEVER), Err(FollowError::OtherMove));
    assert_eq!(taker.find(&game), Err(FollowError::OtherMove));
    assert_eq!(taker.searches(), searches, "not sought again");
    assert_eq!(taker.take_up(&game[..2], &NEVER), Ok(()));
    assert!(taker.find(&game[..2]).is_ok());
    assert_eq!(taker.take_up(&answered(0), &NEVER), Ok(()));
}

/// Stopped, it goes on from where it was.
#[test]
fn what_was_gone_through_is_kept_when_it_is_stopped() {
    let game = answered(0);
    let mut taker = Taker::new(Chooses::First);
    let stopped = Err(FollowError::Halted(Halt::Stopped));
    assert_eq!(taker.take_up(&game, &|| true), stopped);
    assert_eq!(taker.follower.known.len(), 2, "1. e4 is on its board");
    assert_eq!(taker.take_up(&game, &NEVER), Ok(()));
    assert_eq!(taker.searches(), 1);
}

/// A game from another position cannot be shown to the machine.
#[test]
fn a_game_from_elsewhere_is_refused() {
    let game = answered(0);
    let mut taker = Taker::new(Chooses::First);
    let refused = Err(FollowError::OtherStart);
    assert_eq!(taker.take_up(&game[1..], &NEVER), refused);
    assert_eq!(taker.take_up(&[], &NEVER), refused);
}

/// A live machine that has taken up its game runs on during the player's turn.
#[test]
fn a_live_machine_runs_on_once_it_has_taken_up_the_game() {
    let game = answered(0);
    let mut taker = Taker::new(Chooses::First);
    taker.follower.set_speed(Speed::Live);
    assert_eq!(taker.take_up(&game, &NEVER), Ok(()));
    assert!(taker.follower.is_live());
}
