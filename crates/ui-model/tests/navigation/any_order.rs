//! What always holds of the screens, whatever the player touches and whatever happens, in any
//! order: there is a screen to show, and the way back ends at Home or at the game. The sequences
//! are drawn at random; one that breaks a rule is shortened to the few steps that matter.
//! `PROPTEST_CASES=100000` looks further than an ordinary run.

use std::time::Duration;

use femtochess_core::shakmaty::{Board, Chess, Move, Position, Square};
use femtochess_ui_model::Command;
use femtochess_ui_model::samples::{Table, names};
use proptest::prelude::*;

use crate::offered::offered;
use crate::{HAPPENINGS, back_to_the_root, commands, sample, screen};

/// A step of a sequence. The numbers choose among what is possible then, by their rank modulo
/// how many there are.
#[derive(Clone, Debug)]
enum Step {
    /// A command that the screen offers.
    Touch(usize),
    /// Any command: one sent late, or by a browser.
    Send(usize),
    /// Something of `HAPPENINGS`.
    Happens(usize),
    /// A legal move on the board, from the game's position.
    Plays(usize),
    /// The board shows what the session expects.
    BoardAsExpected,
    /// A piece is lifted.
    Lifts(usize),
    /// The engine answers what it was asked last.
    Answers(usize),
    Waits,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        20 => any::<usize>().prop_map(Step::Touch),
        5 => any::<usize>().prop_map(Step::Send),
        3 => any::<usize>().prop_map(Step::Happens),
        4 => any::<usize>().prop_map(Step::Plays),
        3 => Just(Step::BoardAsExpected),
        1 => any::<usize>().prop_map(Step::Lifts),
        3 => any::<usize>().prop_map(Step::Answers),
        1 => Just(Step::Waits),
    ]
}

fn nth(position: &Chess, n: usize) -> Option<Move> {
    let moves = position.legal_moves();
    moves.get(n % moves.len().max(1)).copied()
}

/// The board after a legal move of the game.
fn played(table: &Table, n: usize) -> Board {
    let mut after = table.session.game().current().clone();
    if let Some(m) = nth(&after, n) {
        after.play_unchecked(m);
    }
    after.board().clone()
}

fn touch(table: &mut Table, commands: &[Command], n: usize) {
    if let Some(&command) = commands.get(n % commands.len().max(1)) {
        table.run(command);
        // The host wakes the screen at any touch.
        let now = table.now;
        table.ui.activity(now);
    }
}

fn take(table: &mut Table, step: &Step) {
    match *step {
        Step::Touch(n) => touch(table, &offered(&table.view()), n),
        Step::Send(n) => touch(table, &commands(), n),
        Step::Happens(n) => HAPPENINGS[n % HAPPENINGS.len()].1(table),
        Step::Plays(n) => {
            let board = played(table, n);
            table.show(&board);
        }
        Step::BoardAsExpected => {
            let board = table.session.expected_board();
            table.show(&board);
        }
        Step::Lifts(n) => {
            let mut board = table.session.expected_board();
            let squares: Vec<Square> = board.occupied().into_iter().collect();
            if let Some(&square) = squares.get(n % squares.len().max(1)) {
                board.discard_piece_at(square);
            }
            table.show(&board);
        }
        Step::Answers(n) => table.answer_anything(n),
        Step::Waits => {
            table.now += Duration::from_secs(30);
            let now = table.now;
            table.session.on_tick(now);
            table.ui.rest(&table.session, now);
        }
    }
}

/// A screen that a sequence may end at: nothing covers Home or the game.
fn at_the_root(shown: &str) -> bool {
    let root = [
        "Home",
        "Game",
        "EngineMove",
        "FixBoard",
        "PhoneApp",
        "Analysis",
    ];
    root.contains(&shown) || shown.starts_with("Game · ")
}

proptest! {
    #![proptest_config(ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn a_screen_shows_and_the_way_back_ends(
        start in 0..names().len(),
        steps in prop::collection::vec(step(), 0..40),
    ) {
        let mut table = sample(names()[start]);
        for step in &steps {
            take(&mut table, step);
            // Drawn at every step, as the application does.
            let _ = table.view();
        }
        back_to_the_root(&mut table);
        let shown = screen(&table.view());
        prop_assert!(at_the_root(&shown), "back at {shown}");
    }
}
