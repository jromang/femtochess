//! `--switch-demo DIR`: the game's menu, the change of sides and "move now" (#214), against the
//! opponent of the `--sd` card's preferences. The script is the board's reader:
//!
//! - the starting position: the menu, the sides switched, White's first move asked for at once,
//!   the sides switched back;
//! - switched again, the opponent's moves made on the board and a few of the player's with
//!   Black, each of the opponent's asked for at once: how long it took is written;
//! - the game's PGN, which tells the change.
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
use femtochess_core::shakmaty::{Board, Move, Position};
use femtochess_ui::{DeviceWindow, EngineMoveTouches, GameMenuTouches, GameTouches};
use slint::{ComponentHandle, Model};

use crate::demo::snapshot;

/// How long a step waits before the run gives up.
const STALL: Duration = Duration::from_secs(120);
/// The moves the opponent plays with White.
const MOVES: usize = 4;

#[derive(Debug)]
pub(crate) struct SwitchDemo {
    dir: PathBuf,
    board: Sender<BoardEvent>,
    _requests: Receiver<BoardRequest>,
    step: u32,
    since: Duration,
}

impl SwitchDemo {
    pub(crate) fn new(
        dir: PathBuf,
        board: Sender<BoardEvent>,
        requests: Receiver<BoardRequest>,
    ) -> SwitchDemo {
        SwitchDemo {
            dir,
            board,
            _requests: requests,
            step: 0,
            since: Duration::ZERO,
        }
    }

    /// Advances the script; returns `false` once it is over.
    #[expect(clippy::too_many_lines, reason = "to be split by #292")]
    pub(crate) fn advance(&mut self, app: &App, device: &DeviceWindow) -> bool {
        let now = app.now();
        let waited = now.saturating_sub(self.since);
        if waited > STALL {
            eprintln!(
                "switch demo: step {} waited {} s on screen {:?}: stopped",
                self.step,
                waited.as_secs(),
                device.get_screen()
            );
            return false;
        }
        let settled = waited > Duration::from_millis(300);
        let phase = app.session().phase();
        let to_play = match phase {
            Phase::EngineMoveToPlay(m) => Some(m),
            _ => None,
        };
        let your_turn = phase == Phase::HumanToMove && settled;
        let next = match self.step {
            0 => {
                let _ = self.board.send(BoardEvent::Connected {
                    trademark: "Chessnut Air".into(),
                });
                self.show(&Board::empty());
                true
            }
            1 if settled => {
                self.show(&Board::new());
                true
            }
            2 | 6 if your_turn => {
                if self.step == 2 {
                    self.save(device, "01-your-turn");
                } else {
                    self.save(device, "05-switched-back");
                }
                open_menu(device);
                true
            }
            3 | 7 if settled => {
                if self.step == 3 {
                    self.save(device, "02-menu");
                }
                if device.get_game_menu().row_count() < 2 {
                    println!("switch demo: this opponent does not take the player's side: done");
                    return false;
                }
                invoke(device, |d| d.global::<GameMenuTouches>().invoke_pick_row(0));
                true
            }
            4 if phase == Phase::EngineThinking && can_hurry(device) => {
                self.save(device, "03-thinking");
                invoke(device, |d| d.global::<GameTouches>().invoke_pick_action(0));
                true
            }
            // Too quick for the button, or it has none.
            4 if to_play.is_some() => true,
            5 if to_play.is_some() && settled => {
                self.save(device, "04-its-move");
                invoke(device, |d| d.global::<EngineMoveTouches>().invoke_undo());
                true
            }
            8 => {
                let played = app.session().game().ply_count() / 2;
                if let Some(m) = to_play {
                    if !settled {
                        return true;
                    }
                    self.play(app, m);
                    self.since = now;
                } else if your_turn {
                    if played == 0 {
                        self.save(device, "06-black-to-move");
                    }
                    if played + 1 >= MOVES {
                        println!("{}", app.game_pgn());
                        return false;
                    }
                    let position = app.session().game().current();
                    let moves = position.legal_moves();
                    self.play(app, moves[moves.len() / 2]);
                    self.since = now;
                } else if phase == Phase::EngineThinking && can_hurry(device) && settled {
                    self.step = 9;
                    self.since = now;
                    invoke(device, |d| d.global::<GameTouches>().invoke_pick_action(0));
                }
                return true;
            }
            9 if to_play.is_some() => {
                println!("switch demo: its move {} ms after", waited.as_millis());
                self.step = 8;
                self.since = now;
                return true;
            }
            _ => false,
        };
        if next {
            self.step += 1;
            self.since = now;
        }
        true
    }

    fn play(&self, app: &App, m: Move) {
        let mut after = app.session().game().current().clone();
        after.play_unchecked(m);
        self.show(after.board());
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

/// The bar's first button is "move now".
fn can_hurry(device: &DeviceWindow) -> bool {
    let actions = device.get_game_actions();
    actions.row_data(0).is_some_and(|action| action.main)
}

/// The bar's last button.
fn open_menu(device: &DeviceWindow) {
    invoke(device, |d| {
        let last = d.get_game_actions().row_count() as i32 - 1;
        d.global::<GameTouches>().invoke_pick_action(last);
    });
}

/// Callbacks run after this tick, once the app is no longer borrowed.
fn invoke(device: &DeviceWindow, f: impl FnOnce(DeviceWindow) + Send + 'static) {
    let _ = device.as_weak().upgrade_in_event_loop(f);
}
