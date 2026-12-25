//! `--opening-demo DIR`: the openings (#101), from the `--sd` card's `repertoires/`: the file
//! that comes first by name must be an Italian one (3. Bc4, with 4. Ng5 against the Two
//! Knights); the progress is not kept. The script is the board's reader, and reads the moves in
//! the application:
//!
//! - Home with the openings' tile, what to train, the files and the books;
//! - a line from the starting position: the replies, another move, a hint, the move shown, the
//!   line finished;
//! - the next line, from where it leaves the first one, and its end;
//! - the moves shown, then the game that goes on.
//!
//! Saves each screen as a PPM image and quits; a step that never sees what it waits for stops
//! the run.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use femtochess_app::App;
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::exercise::Stage;
use femtochess_core::reader::{BoardEvent, BoardRequest};
use femtochess_core::shakmaty::{Board, Position};
use femtochess_ui::{
    DeviceWindow, GamesTouches, HomeTouches, ReplayTouches, ScreenId, TrainingTouches,
};
use slint::ComponentHandle;

use crate::demo::snapshot;

/// How long a step waits before the run gives up.
const STALL: Duration = Duration::from_secs(60);

/// The screens waited for.
const HOME: ScreenId = ScreenId::Home;
const LIST: ScreenId = ScreenId::Games;
const LINE: ScreenId = ScreenId::Replay;
const START: ScreenId = ScreenId::Training;

/// The openings' tile on Home.
const TILE: usize = 4;

#[derive(Debug)]
pub(crate) struct OpeningDemo {
    dir: PathBuf,
    board: Sender<BoardEvent>,
    _requests: Receiver<BoardRequest>,
    shown: Board,
    step: u32,
    since: Duration,
    /// Screens saved once, as their moment comes.
    saved: Vec<&'static str>,
}

impl OpeningDemo {
    pub(crate) fn new(
        dir: PathBuf,
        board: Sender<BoardEvent>,
        requests: Receiver<BoardRequest>,
    ) -> OpeningDemo {
        OpeningDemo {
            dir,
            board,
            _requests: requests,
            shown: Board::new(),
            step: 0,
            since: Duration::ZERO,
            saved: Vec::new(),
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
                "opening demo: step {} waited {} s on screen {screen:?}: stopped",
                self.step,
                waited.as_secs()
            );
            return false;
        }
        let settled = waited > Duration::from_millis(300);
        let line = app.ui().opening_line();
        let stage = line.map(femtochess_core::exercise::Exercise::stage);
        let plies = line.map_or(0, |l| l.game().ply_count());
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
                invoke(device, |d| {
                    d.global::<HomeTouches>().invoke_pick_tile(TILE as i32);
                });
                true
            }
            2 if screen == START && settled => {
                self.save(device, "02-what-to-train");
                invoke(device, |d| d.global::<TrainingTouches>().invoke_choose());
                true
            }
            3 if screen == LIST && settled => {
                self.save(device, "03-files");
                invoke(device, |d| d.global::<GamesTouches>().invoke_pick_tab(1));
                true
            }
            4 if screen == LIST && settled => {
                self.save(device, "04-books");
                invoke(device, |d| d.global::<GamesTouches>().invoke_back());
                true
            }
            5 if screen == START && settled => {
                // The pieces are not in place yet.
                self.show(Board::empty());
                true
            }
            6 if settled => {
                invoke(device, |d| d.global::<TrainingTouches>().invoke_start());
                true
            }
            7 if screen == LINE && settled => {
                self.save(device, "05-set-up");
                self.show(Board::new());
                true
            }
            // Up to Black's third move.
            8 if plies < 6 => {
                if settled {
                    self.go_on(app);
                    self.since = now;
                }
                false
            }
            8 if stage == Some(Stage::Find) && settled => {
                self.save(device, "06-find");
                self.play_another(app);
                true
            }
            9 if stage == Some(Stage::Wrong) && settled => {
                self.save(device, "07-another-move");
                self.expected(app);
                true
            }
            10 if stage == Some(Stage::Find) && settled => {
                invoke(device, |d| {
                    d.global::<ReplayTouches>().invoke_pick_action(0);
                });
                true
            }
            11 if settled => {
                self.save(device, "08-hint");
                invoke(device, |d| {
                    d.global::<ReplayTouches>().invoke_pick_action(1);
                });
                true
            }
            12 if settled => {
                self.save(device, "09-move-shown");
                self.go_on(app);
                true
            }
            13 if matches!(stage, Some(Stage::Reply(_))) && settled => {
                self.save(device, "10-reply");
                true
            }
            14 | 16 | 20 if stage != Some(Stage::Solved) => {
                if settled {
                    self.go_on(app);
                    self.since = now;
                }
                false
            }
            14 if settled => {
                self.save(device, "11-finished");
                invoke(device, |d| {
                    d.global::<ReplayTouches>().invoke_pick_action(1);
                });
                true
            }
            15 if stage == Some(Stage::SetUp) && settled => {
                self.save(device, "12-next-line");
                self.expected(app);
                true
            }
            16 if settled => {
                self.save(device, "13-finished-without-a-mistake");
                invoke(device, |d| d.global::<GamesTouches>().invoke_back());
                true
            }
            17 if screen == START && settled => {
                self.save(device, "14-one-line-known");
                invoke(device, |d| {
                    d.global::<TrainingTouches>().invoke_pick_second(1);
                });
                true
            }
            18 if settled => {
                self.show(Board::new());
                invoke(device, |d| d.global::<TrainingTouches>().invoke_start());
                true
            }
            19 if stage == Some(Stage::Find) && settled => {
                self.save(device, "15-moves-shown");
                true
            }
            20 if settled => {
                self.save(device, "16-shown-to-the-end");
                invoke(device, |d| {
                    d.global::<ReplayTouches>().invoke_pick_action(0);
                });
                true
            }
            21 if line.is_none() && settled => {
                self.save(device, "17-play-on");
                println!(
                    "opening demo: the game goes on after {} moves, done",
                    app.session().game().ply_count()
                );
                return false;
            }
            _ => false,
        };
        if next {
            self.step += 1;
            self.since = now;
        }
        true
    }

    /// The line's next step on the board: the move to find, or what is to be put there.
    fn go_on(&mut self, app: &App) {
        let Some(line) = app.ui().opening_line() else {
            return;
        };
        let mut position = line.game().current().clone();
        if let Some(m) = line.answer() {
            position.play_unchecked(m);
            self.show(position.board().clone());
        } else {
            self.expected(app);
        }
    }

    fn expected(&mut self, app: &App) {
        if let Some(line) = app.ui().opening_line() {
            self.show(line.expected());
        }
    }

    /// A pawn's move the repertoire has not: d3.
    fn play_another(&mut self, app: &App) {
        let Some(line) = app.ui().opening_line() else {
            return;
        };
        let position = line.game().current();
        let other = position
            .legal_moves()
            .into_iter()
            .find(|m| m.to().to_string() == "d3" && Some(*m) != line.answer());
        if let Some(m) = other {
            let mut after = position.clone();
            after.play_unchecked(m);
            self.show(after.board().clone());
        }
    }

    /// The pieces as `board` stands, White at the bottom.
    fn show(&mut self, board: Board) {
        if self.shown != board || self.step == 0 {
            let codes = codes_from_board(&board, Orientation::WhiteBottom);
            let _ = self.board.send(BoardEvent::Pieces(codes));
            self.shown = board;
        }
    }

    fn save(&mut self, device: &DeviceWindow, name: &'static str) {
        if !self.saved.contains(&name) {
            self.saved.push(name);
            snapshot(device, &self.dir, name);
        }
    }
}

/// Callbacks run after this tick, once the app is no longer borrowed.
fn invoke(device: &DeviceWindow, f: impl FnOnce(DeviceWindow) + Send + 'static) {
    let _ = device.as_weak().upgrade_in_event_loop(f);
}
