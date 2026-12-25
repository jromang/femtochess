//! `--puzzle-demo DIR`: the puzzles (#100), from the `--sd` card's file; the progress is not kept.
//! The script is the board's reader, and reads the solutions in the application:
//!
//! - Home with the puzzles' tile, what to train, the themes, the forks chosen;
//! - a puzzle set up, a hint, another move, the right ones and their replies, the result;
//! - the next puzzle, the closest to the pieces left on the board: how many it takes is written
//!   for the first ones ("pieces to handle"), each solved at once.
//!
//! Saves each screen as a PPM image and quits; a step that never sees what it waits for stops
//! the run.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use femtochess_app::App;
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::puzzle::Stage;
use femtochess_core::reader::{BoardEvent, BoardRequest};
use femtochess_core::shakmaty::{Board, Position};
use femtochess_puzzles::handled;
use femtochess_ui::{
    DeviceWindow, GamesTouches, HomeTouches, ReplayTouches, ScreenId, TrainingTouches,
};
use slint::{ComponentHandle, Model};

use crate::demo::snapshot;

/// How long a step waits before the run gives up.
const STALL: Duration = Duration::from_secs(60);
/// The seed of this run: the same puzzles each time.
pub(crate) const SEED: u64 = 100;
/// The puzzles solved after the first one.
const MORE: u32 = 12;

/// The screens waited for.
const HOME: ScreenId = ScreenId::Home;
const THEMES: ScreenId = ScreenId::Games;
const PUZZLE: ScreenId = ScreenId::Replay;
const START: ScreenId = ScreenId::Training;

/// The forks' row in the list of themes: after all, seven mates and two headings.
const FORK_ROW: i32 = 10;

#[derive(Debug)]
pub(crate) struct PuzzleDemo {
    dir: PathBuf,
    board: Sender<BoardEvent>,
    _requests: Receiver<BoardRequest>,
    shown: Board,
    /// The puzzles solved after the first, and the pieces they took.
    more: u32,
    pieces: u32,
    step: u32,
    since: Duration,
}

impl PuzzleDemo {
    pub(crate) fn new(
        dir: PathBuf,
        board: Sender<BoardEvent>,
        requests: Receiver<BoardRequest>,
    ) -> PuzzleDemo {
        PuzzleDemo {
            dir,
            board,
            _requests: requests,
            shown: Board::new(),
            more: 0,
            pieces: 0,
            step: 0,
            since: Duration::ZERO,
        }
    }

    /// Advances the script; returns `false` once it is over.
    #[expect(clippy::too_many_lines, reason = "to be split by #292")]
    pub(crate) fn advance(&mut self, app: &App, device: &DeviceWindow) -> bool {
        let now = app.now();
        let waited = now.saturating_sub(self.since);
        let screen = device.get_screen();
        if waited > STALL {
            eprintln!(
                "puzzle demo: step {} waited {} s on screen {screen:?}: stopped",
                self.step,
                waited.as_secs()
            );
            return false;
        }
        let settled = waited > Duration::from_millis(300);
        let solver = app.ui().puzzle();
        let stage = solver.map(femtochess_core::exercise::Exercise::stage);
        let next = match self.step {
            0 if screen == HOME => {
                let _ = self.board.send(BoardEvent::Connected {
                    trademark: "Chessnut Air".into(),
                });
                self.show(Board::new());
                true
            }
            1 if screen == HOME && settled => {
                self.save(device, "01-home");
                if !device
                    .get_home()
                    .tiles
                    .row_data(3)
                    .is_some_and(|t| t.enabled)
                {
                    eprintln!("puzzle demo: no puzzles on the card: stopped");
                    return false;
                }
                invoke(device, |d| d.global::<HomeTouches>().invoke_pick_tile(3));
                true
            }
            2 if screen == START && settled => {
                self.save(device, "02-what-to-train");
                invoke(device, |d| d.global::<TrainingTouches>().invoke_choose());
                true
            }
            3 if screen == THEMES && settled => {
                self.save(device, "03-themes");
                invoke(device, |d| {
                    d.global::<GamesTouches>().invoke_pick_row(FORK_ROW);
                });
                true
            }
            4 if screen == START && settled => {
                self.save(device, "04-forks");
                invoke(device, |d| d.global::<TrainingTouches>().invoke_start());
                true
            }
            5 if screen == PUZZLE && settled => {
                self.save(device, "05-set-up");
                if let Some(s) = solver {
                    self.show(s.expected());
                }
                true
            }
            6 if stage == Some(Stage::Find) && settled => {
                self.save(device, "06-find");
                invoke(device, |d| {
                    d.global::<ReplayTouches>().invoke_pick_action(0);
                });
                true
            }
            7 if settled => {
                self.save(device, "07-hint");
                // Any other move than the answer.
                if let Some(s) = solver {
                    let position = s.game().current();
                    let answer = s.answer();
                    let other = position.legal_moves().into_iter().find(|m| {
                        let mut after = position.clone();
                        after.play_unchecked(*m);
                        Some(*m) != answer && !after.is_checkmate()
                    });
                    if let Some(m) = other {
                        let mut after = position.clone();
                        after.play_unchecked(m);
                        self.show(after.board().clone());
                    }
                }
                true
            }
            8 if stage == Some(Stage::Wrong) && settled => {
                self.save(device, "08-another-move");
                if let Some(s) = solver {
                    self.show(s.expected());
                }
                true
            }
            9 if stage == Some(Stage::Find) && settled => {
                invoke(device, |d| {
                    d.global::<ReplayTouches>().invoke_pick_action(1);
                });
                true
            }
            10 if settled => {
                self.save(device, "09-solution");
                self.answer(app);
                true
            }
            11 if matches!(stage, Some(Stage::Reply(_))) && settled => {
                self.save(device, "10-reply");
                if let Some(s) = solver {
                    self.show(s.expected());
                }
                self.step = 12;
                self.since = now;
                return true;
            }
            11 | 12 if stage == Some(Stage::Solved) && settled => {
                self.save(device, "11-finished");
                self.next(device);
                self.step = 13;
                self.since = now;
                return true;
            }
            12 => {
                self.go_on(app);
                false
            }
            // The next ones, each solved at once.
            13 if stage == Some(Stage::SetUp) => {
                if let Some(s) = solver {
                    let expected = s.expected();
                    let count = handled(&self.shown, &expected);
                    println!("puzzle demo: {count} pieces to handle");
                    self.pieces += count;
                    if self.more == 0 {
                        self.save(device, "12-next");
                    }
                    self.show(expected);
                }
                true
            }
            14 if stage == Some(Stage::Solved) => {
                self.more += 1;
                if settled && self.more >= MORE {
                    self.save(device, "13-solved");
                    println!(
                        "puzzle demo: {:.1} pieces to handle on average",
                        f64::from(self.pieces) / f64::from(self.more)
                    );
                    return false;
                }
                if self.more < MORE {
                    self.next(device);
                    self.step = 13;
                } else {
                    self.more -= 1;
                    return true;
                }
                self.since = now;
                return true;
            }
            14 => {
                self.go_on(app);
                self.since = now;
                false
            }
            _ => false,
        };
        if next {
            self.step += 1;
            self.since = now;
        }
        true
    }

    /// The puzzle's next step on the board: the answer, or the reply.
    fn go_on(&mut self, app: &App) {
        match app.ui().puzzle().map(|s| (s.stage(), s.expected())) {
            Some((Stage::Find, _)) => self.answer(app),
            Some((Stage::Reply(_), expected)) => self.show(expected),
            _ => {}
        }
    }

    fn answer(&mut self, app: &App) {
        if let Some(solver) = app.ui().puzzle()
            && let Some(m) = solver.answer()
        {
            let mut after = solver.game().current().clone();
            after.play_unchecked(m);
            self.show(after.board().clone());
        }
    }

    fn next(&self, device: &DeviceWindow) {
        invoke(device, |d| {
            let last = d.get_replay().actions.row_count() as i32 - 1;
            d.global::<ReplayTouches>().invoke_pick_action(last);
        });
    }

    /// The pieces as `board` stands, White at the bottom.
    fn show(&mut self, board: Board) {
        if self.shown != board || self.step == 0 {
            let codes = codes_from_board(&board, Orientation::WhiteBottom);
            let _ = self.board.send(BoardEvent::Pieces(codes));
            self.shown = board;
        }
    }

    fn save(&self, device: &DeviceWindow, name: &str) {
        snapshot(device, &self.dir, name);
    }
}

/// Callbacks run after this tick, once the app is no longer borrowed.
fn invoke(device: &DeviceWindow, f: impl FnOnce(DeviceWindow) + Send + 'static) {
    let _ = device.as_weak().upgrade_in_event_loop(f);
}
