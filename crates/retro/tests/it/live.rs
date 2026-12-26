//! Machines with a permanent brain switched on during the player's turn (the `RealTime` option at
//! `live`), on a fake wall clock.  The machine plays Black at five seconds a move; White is the
//! same program, as fast as the host allows, so that it often plays the move the machine expects.
//! While the player thinks, the live machine thinks too; the other one is switched off.

use crate::support::roms;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use femtochess_engines::{Engine, Limits};
use femtochess_retro::follow::{REAL_TIME, Time};
use femtochess_retro::machines::mephisto::mm2 as mephisto;
use femtochess_retro::machines::saitek::stratos;
use femtochess_retro::opponent::Opponent;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Position};

/// A wall clock that moves only when told: a wait takes no time, the clock jumps to its end.
#[derive(Debug, Default)]
struct Fake {
    now: Mutex<f64>,
}

impl Fake {
    fn lock(&self) -> MutexGuard<'_, f64> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn advance(&self, seconds: f64) {
        *self.lock() += seconds;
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

/// The machines' level: five seconds a move.
const MOVETIME: Duration = Duration::from_secs(5);

/// A game: its moves, and how long the machine took over each of its own (seconds of the wall
/// clock, from the player's move to its own).
#[derive(Debug, PartialEq)]
struct Game {
    moves: Vec<String>,
    took: Vec<f64>,
}

impl Game {
    fn total(&self) -> f64 {
        self.took.iter().sum()
    }
}

/// Makes a machine for a game, and the wall clock it keeps in step with.
type Make<'a> = &'a dyn Fn() -> (Box<dyn Engine>, Arc<Fake>);

/// A game of `plies` White moves: `make`'s machine plays Black at `speed` (`live`, `real`), a
/// second one White, as fast as the host allows, after thinking `think` seconds each time.
fn game(make: Make, speed: &str, think: f64, plies: usize) -> Game {
    let (mut machine, wall) = make();
    machine.set_option(REAL_TIME, speed);
    let (mut player, _) = make();
    let limits = Limits {
        movetime: Some(MOVETIME),
        ..Limits::default()
    };
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut game = Game {
        moves: Vec::new(),
        took: Vec::new(),
    };
    for _ in 0..plies {
        if position.is_game_over() {
            break;
        }
        // The player thinks; a live machine with them.
        wall.advance(think);
        while machine.idle().is_some_and(|wait| wait.is_zero()) {}
        let white = player
            .go(&position, &history, &limits)
            .expect("White's move");
        position.play_unchecked(white.best);
        history.push(position.clone());
        game.moves
            .push(UciMove::from_standard(white.best).to_string());
        if position.is_game_over() {
            break;
        }
        let now = wall.now();
        let black = machine
            .go(&position, &history, &limits)
            .unwrap_or_else(|| panic!("the machine's move after {}", game.moves.join(" ")));
        game.took.push(wall.now() - now);
        position.play_unchecked(black.best);
        history.push(position.clone());
        game.moves
            .push(UciMove::from_standard(black.best).to_string());
    }
    game
}

fn report(name: &str, speed: &str, game: &Game) {
    let took: Vec<String> = game.took.iter().map(|t| format!("{t:.1}")).collect();
    eprintln!(
        "{name} {speed}: {} | {:.1} s: {}",
        game.moves.join(" "),
        game.total(),
        took.join(" ")
    );
}

/// The player thinks half a minute over each move: the live machine guesses their move and
/// thinks on it, and answers at once (within a second) where the machine switched off, in the
/// same game, thinks four seconds or more; it thinks less over the game.
fn answers_predicted_moves_at_once(name: &str, make: Make) {
    let live = game(make, "live", 30.0, 24);
    let real = game(make, "real", 30.0, 24);
    report(name, "live", &live);
    report(name, "real", &real);
    // The machine's moves while the games are the same.
    let same = live
        .moves
        .iter()
        .zip(&real.moves)
        .take_while(|(a, b)| a == b)
        .count()
        / 2;
    let at_once = (0..same)
        .filter(|&i| live.took[i] < 1.0 && real.took[i] >= 4.0)
        .count();
    eprintln!("{name}: {at_once} moves at once in the {same} of the same game");
    assert!(at_once >= 2, "{name}: {at_once} moves at once");
    assert!(live.total() < 0.8 * real.total(), "{name}");
}

fn mm5() -> impl Fn() -> (Box<dyn Engine>, Arc<Fake>) {
    let set = roms::load("mm5");
    move || {
        let wall = Arc::new(Fake::default());
        let machine = mephisto::Machine::new(mephisto::Model::Mm5, &set);
        let mut machine = Opponent::new("MM V", machine);
        machine.set_time(wall.clone());
        (Box::new(machine) as Box<dyn Engine>, wall)
    }
}

fn stratos() -> impl Fn() -> (Box<dyn Engine>, Arc<Fake>) {
    let set = roms::load("stratos");
    move || {
        let wall = Arc::new(Fake::default());
        let machine = stratos::Machine::new(stratos::Model::Stratos, &set);
        let mut machine = Opponent::new("Stratos", machine);
        machine.set_option("Level", "a3");
        machine.set_time(wall.clone());
        (Box::new(machine) as Box<dyn Engine>, wall)
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn mm5_answers_predicted_moves_at_once() {
    answers_predicted_moves_at_once("MM V", &mm5());
}

#[test]
#[ignore = "needs the ROMs"]
fn stratos_answers_predicted_moves_at_once() {
    answers_predicted_moves_at_once("Stratos", &stratos());
}

/// A player who moves at once leaves the live machine no time: the player's move entered on it,
/// it plays the game the machine switched off plays, taking the same time over each move.
#[test]
#[ignore = "needs the ROMs"]
fn a_live_machine_given_no_time_plays_as_one_switched_off() {
    let make = stratos();
    let live = game(&make, "live", 0.0, 16);
    let real = game(&make, "real", 0.0, 16);
    report("Stratos", "live", &live);
    assert_eq!(live, real);
}
