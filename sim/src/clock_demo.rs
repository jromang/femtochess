//! `--clock-demo DIR`: the player's own time controls (#219), then a short game at three seconds
//! a move on average against the opponent of the `--sd` card's preferences: how long each of its
//! moves took is written.
//!
//! Saves each screen as a PPM image and quits; a step that never sees what it waits for stops
//! the run.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use femtochess_app::App;
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::reader::{BoardEvent, BoardRequest};
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::{Board, Position};
use femtochess_ui::{
    ClockTouches, DeviceWindow, HomeTouches, NewGameTouches, ScreenId, SetValueTouches,
};
use slint::ComponentHandle;

use crate::demo::snapshot;

/// How long a step waits before the run gives up.
const STALL: Duration = Duration::from_secs(60);
/// The moves the opponent plays.
const MOVES: usize = 15;

/// The screens waited for.
const HOME: ScreenId = ScreenId::Home;
const NEW_GAME: ScreenId = ScreenId::NewGame;
const CLOCK: ScreenId = ScreenId::Clock;
const CUSTOM: ScreenId = ScreenId::SetValue;

#[derive(Debug)]
pub(crate) struct ClockDemo {
    dir: PathBuf,
    board: Sender<BoardEvent>,
    _requests: Receiver<BoardRequest>,
    step: u32,
    since: Duration,
    /// Since when the opponent thinks.
    thinks: Option<Duration>,
    took: Vec<Duration>,
}

impl ClockDemo {
    pub(crate) fn new(
        dir: PathBuf,
        board: Sender<BoardEvent>,
        requests: Receiver<BoardRequest>,
    ) -> ClockDemo {
        ClockDemo {
            dir,
            board,
            _requests: requests,
            step: 0,
            since: Duration::ZERO,
            thinks: None,
            took: Vec::new(),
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
                "clock demo: step {} waited {} s on screen {screen:?}: stopped",
                self.step,
                waited.as_secs()
            );
            return false;
        }
        let settled = waited > Duration::from_millis(300);
        if self.step == 14 {
            return self.play(app, now, settled);
        }
        let next = match self.step {
            0 if screen == HOME => {
                let _ = self.board.send(BoardEvent::Connected {
                    trademark: "Chessnut Air".into(),
                });
                self.show(&Board::new());
                true
            }
            1 if screen == HOME && settled => {
                invoke(device, |d| d.global::<HomeTouches>().invoke_play());
                true
            }
            2 | 12 if screen == NEW_GAME && settled => {
                invoke(device, |d| d.global::<NewGameTouches>().invoke_open_clock());
                true
            }
            3 if screen == CLOCK && settled => {
                invoke(device, |d| d.global::<ClockTouches>().invoke_pick_mode(0));
                true
            }
            4 if settled => {
                self.save(device, "01-clock");
                invoke(device, |d| d.global::<ClockTouches>().invoke_open_custom());
                true
            }
            5 if screen == CUSTOM && settled => {
                invoke(device, |d| {
                    for _ in 0..10 {
                        d.global::<SetValueTouches>().invoke_up();
                    }
                });
                true
            }
            6 if settled => {
                self.save(device, "02-a-game");
                invoke(device, |d| {
                    d.global::<SetValueTouches>().invoke_save();
                    d.global::<NewGameTouches>().invoke_open_clock();
                });
                true
            }
            7 if screen == CLOCK && settled => {
                self.save(device, "03-kept");
                invoke(device, |d| {
                    d.global::<ClockTouches>().invoke_pick_mode(1);
                    d.global::<ClockTouches>().invoke_open_custom();
                });
                true
            }
            8 if screen == CUSTOM && settled => {
                invoke(device, |d| {
                    d.global::<SetValueTouches>().invoke_pick_field(1);
                });
                true
            }
            9 if screen == CUSTOM && settled => {
                self.save(device, "04-a-tournament");
                invoke(device, |d| {
                    d.global::<SetValueTouches>().invoke_back();
                    d.global::<ClockTouches>().invoke_pick_mode(4);
                    d.global::<ClockTouches>().invoke_open_custom();
                });
                true
            }
            10 if screen == CUSTOM && settled => {
                self.save(device, "05-nodes");
                invoke(device, |d| {
                    d.global::<SetValueTouches>().invoke_back();
                    d.global::<ClockTouches>().invoke_pick_mode(2);
                    d.global::<ClockTouches>().invoke_open_custom();
                });
                true
            }
            11 if screen == CUSTOM && settled => {
                self.save(device, "06-a-move");
                invoke(device, |d| {
                    for _ in 0..17 {
                        d.global::<SetValueTouches>().invoke_down();
                    }
                    d.global::<SetValueTouches>().invoke_save();
                });
                true
            }
            13 if screen == CLOCK && settled => {
                self.save(device, "07-a-move-kept");
                invoke(device, |d| {
                    d.global::<ClockTouches>().invoke_back();
                    d.global::<NewGameTouches>().invoke_start();
                });
                true
            }
            _ => false,
        };
        if next {
            self.step += 1;
            self.since = now;
        }
        true
    }

    fn play(&mut self, app: &App, now: Duration, settled: bool) -> bool {
        let session = app.session();
        match session.phase() {
            Phase::EngineThinking => {
                self.thinks.get_or_insert(now);
            }
            Phase::EngineMoveToPlay(m) => {
                if let Some(since) = self.thinks.take() {
                    self.took.push(now.saturating_sub(since));
                    self.since = now;
                }
                if settled {
                    let mut after = session.game().current().clone();
                    after.play_unchecked(m);
                    self.show(after.board());
                }
            }
            Phase::HumanToMove if settled && self.took.len() < MOVES => {
                let mut after = session.game().current().clone();
                let moves = after.legal_moves();
                if moves.is_empty() {
                    return false;
                }
                after.play_unchecked(moves[moves.len() / 2]);
                self.show(after.board());
                self.since = now;
            }
            Phase::HumanToMove if self.took.len() < MOVES => {}
            _ => {
                let seconds: Vec<String> = self
                    .took
                    .iter()
                    .map(|t| format!("{:.1}", t.as_secs_f64()))
                    .collect();
                let total: Duration = self.took.iter().sum();
                println!(
                    "clock demo: {}: {} s; {:.2} s on average",
                    session.settings().cadence.text(),
                    seconds.join(", "),
                    total.as_secs_f64() / self.took.len().max(1) as f64
                );
                return false;
            }
        }
        true
    }

    /// The pieces as `board` stands, White at the bottom.
    fn show(&self, board: &Board) {
        let codes = codes_from_board(board, Orientation::WhiteBottom);
        let _ = self.board.send(BoardEvent::Pieces(codes));
    }

    fn save(&self, device: &DeviceWindow, name: &str) {
        snapshot(device, &self.dir, name);
    }
}

/// Callbacks run after this tick, once the app is no longer borrowed.
fn invoke(device: &DeviceWindow, f: impl FnOnce(DeviceWindow) + Send + 'static) {
    let _ = device.as_weak().upgrade_in_event_loop(f);
}
