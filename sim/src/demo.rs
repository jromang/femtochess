//! `--snapshots DIR`: plays a short scripted game on the emulated board and saves each screen
//! as a PPM image, then quits. For checking the screens without clicking, and for the docs.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::session::{Phase, Session};
use femtochess_core::shakmaty::{Board, Square};
use femtochess_eboard_proto::{BoardEmulator, PieceCode};
use slint::ComponentHandle;

use crate::links::lock;
use crate::{DeviceWindow, EboardWindow};

#[derive(Debug)]
pub struct Demo {
    dir: PathBuf,
    board: Arc<Mutex<BoardEmulator>>,
    step: usize,
    since: Duration,
}

impl Demo {
    pub fn new(dir: PathBuf, board: Arc<Mutex<BoardEmulator>>) -> Demo {
        Demo {
            dir,
            board,
            step: 0,
            since: Duration::ZERO,
        }
    }

    /// Advances the script; returns `false` once it is over.
    pub fn advance(
        &mut self,
        session: &Session,
        now: Duration,
        device: &DeviceWindow,
        eboard: &EboardWindow,
    ) -> bool {
        let waited = now.saturating_sub(self.since);
        let next = match self.step {
            // The starting position is on the board: a new game.
            0 if waited > Duration::from_millis(1500) => {
                self.save(eboard, "00-eboard");
                self.save(device, "01-new-game");
                self.move_piece(Square::E2, Square::E4, session);
                true
            }
            // The engine has answered: its move is to be played.
            1 if matches!(session.phase(), Phase::EngineMoveToPlay(_))
                && waited > Duration::from_millis(300) =>
            {
                self.save(device, "02-engine-move");
                let codes = codes_from_board(&session.expected_board(), session.orientation());
                lock(&self.board).set_all(&codes);
                true
            }
            // The engine's move stands on the board; now a knight is knocked over.
            2 if session.phase() == Phase::HumanToMove && waited > Duration::from_millis(500) => {
                self.save(device, "03-your-move");
                self.move_piece(Square::G1, Square::D5, session);
                true
            }
            // The corrections show after the delay.
            3 if session.corrections().is_some() && waited > Duration::from_millis(300) => {
                self.save(device, "04-fix-the-board");
                // Callbacks run after this tick, once the app is no longer borrowed.
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.invoke_open_new_game());
                true
            }
            // The New game screen with the last choices, then with new ones.
            4 if device.get_screen() == 4 && waited > Duration::from_millis(300) => {
                self.save(device, "05-new-game");
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    for _ in 0..4 {
                        d.invoke_weaker();
                    }
                    d.invoke_pick_color(2);
                    d.invoke_open_clock();
                    d.invoke_clock_mode(1);
                });
                self.step = 40;
                self.since = now;
                return true;
            }
            // The clock screen: a tournament, 40 moves in 90 minutes, then 30, +30 s.
            40 if device.get_screen() == 14 && waited > Duration::from_millis(300) => {
                self.save(device, "05-clock");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.invoke_pick_clock(6));
                self.step = 5;
                self.since = now;
                return true;
            }
            5 if waited > Duration::from_millis(300) => {
                self.save(device, "06-new-game-choices");
                let _ = device.as_weak().upgrade_in_event_loop(|d| d.invoke_start());
                true
            }
            // Started as Black: the board, still in the old game, must be set up again.
            6 if waited > Duration::from_millis(500) => {
                self.save(device, "07-after-start");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.invoke_open_setup());
                true
            }
            // The position left on the board, set up as a new game.
            7 if device.get_screen() == 5 && waited > Duration::from_millis(300) => {
                self.save(device, "08-setup");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.invoke_start_setup());
                true
            }
            8 if waited > Duration::from_millis(500) => {
                self.save(device, "09-from-setup");
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.invoke_open_new_game();
                    d.invoke_open_lichess();
                });
                true
            }
            // Lichess: the sign-in's QR code, or the lobby if signed in on this PC.
            9 if (device.get_screen() == 7
                && (device.get_lc_has_qr() || !device.get_lc_action().is_empty())
                || device.get_screen() == 8)
                && waited > Duration::from_millis(500) =>
            {
                self.save(device, "10-lichess");
                let lobby = device.get_screen() == 8;
                let _ = device.as_weak().upgrade_in_event_loop(move |d| {
                    if lobby {
                        d.invoke_open_ai();
                    } else {
                        d.invoke_close_lichess();
                    }
                });
                true
            }
            10 if waited > Duration::from_millis(300) => {
                if device.get_screen() == 9 {
                    self.save(device, "11-lichess-ai");
                    let _ = device.as_weak().upgrade_in_event_loop(|d| {
                        d.invoke_close_lichess();
                        d.invoke_close_lichess();
                    });
                }
                true
            }
            // The settings, from the New game screen.
            11 if waited > Duration::from_millis(300) => {
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.invoke_open_new_game();
                    d.invoke_open_settings();
                });
                true
            }
            12 if device.get_screen() == 12 && waited > Duration::from_millis(300) => {
                self.save(device, "12-settings");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.invoke_settings_row(0));
                true
            }
            13 if device.get_screen() == 13 && waited > Duration::from_millis(300) => {
                self.save(device, "13-sound-and-voice");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.invoke_close_settings());
                self.step = 130;
                self.since = now;
                return true;
            }
            // Back on the list (its rows are known once shown): the opening books.
            130 if device.get_screen() == 12 && waited > Duration::from_millis(300) => {
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.invoke_settings_row(2));
                self.step = 14;
                self.since = now;
                return true;
            }
            // The books' page, when the card has books.
            14 if waited > Duration::from_millis(500) => {
                if device.get_screen() == 15 {
                    self.save(device, "14-opening-book");
                }
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.invoke_close_settings();
                    d.invoke_close_settings();
                    d.invoke_close_new_game();
                });
                // The starting position: a new game.
                let codes = codes_from_board(&Board::new(), Orientation::WhiteBottom);
                lock(&self.board).set_all(&codes);
                true
            }
            // An extra black queen on a4 picks the fourth rank's first book.
            15 if session.phase() == Phase::HumanToMove && waited > Duration::from_millis(500) => {
                lock(&self.board).set(
                    Orientation::WhiteBottom.field(Square::A4),
                    PieceCode::BlackQueen,
                );
                true
            }
            16 if waited > Duration::from_millis(500) => {
                self.save(device, "15-book-from-the-board");
                true
            }
            17 if waited > Duration::from_millis(300) => {
                self.step = usize::MAX;
                return false;
            }
            usize::MAX => return false,
            _ => false,
        };
        if next {
            self.step += 1;
            self.since = now;
        }
        true
    }

    fn move_piece(&self, from: Square, to: Square, session: &Session) {
        let orientation = session.orientation();
        let mut board = lock(&self.board);
        let (from, to) = (orientation.field(from), orientation.field(to));
        let piece = board.get(from);
        board.set(from, PieceCode::Empty);
        board.set(to, piece);
    }

    fn save(&self, window: &impl ComponentHandle, name: &str) {
        snapshot(window, &self.dir, name);
    }
}

/// Saves a window as `DIR/NAME.ppm`: as the board draws it (RGB565, scale 1) when headless.
pub fn snapshot(window: &impl ComponentHandle, dir: &std::path::Path, name: &str) {
    let path = dir.join(format!("{name}.ppm"));
    let pixels = match crate::headless::render(window.window()) {
        Some(pixels) => Ok(pixels),
        None => window
            .window()
            .take_snapshot()
            .map(|p| {
                let rgb = p.as_slice().iter().map(|p| [p.r, p.g, p.b]).collect();
                (p.width(), p.height(), rgb)
            })
            .map_err(|e| e.to_string()),
    };
    let result = pixels.and_then(|(width, height, rgb)| {
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        ppm.extend(rgb.iter().flatten());
        std::fs::write(&path, ppm).map_err(|e| e.to_string())
    });
    match result {
        Ok(()) => println!("saved {}", path.display()),
        Err(e) => eprintln!("could not save {}: {e}", path.display()),
    }
}
