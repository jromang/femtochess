//! `--rating-demo DIR`: the player's rating (#137), with Maia: the menu and its guest, a game won
//! that counts, then not, then counts; its page; Maia following it on New game; a game with a
//! takeback, which does not count. The `--sd` card has Maia, and no net for Gaia.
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
use femtochess_core::shakmaty::{Board, Color, Position, Role, Square};
use femtochess_ui::{
    DeviceWindow, GameMenuTouches, GameTouches, GameWhoTouches, HomeTouches, NewGameTouches,
    OpponentTouches, RatingTouches, ScreenId, SetUpTouches, SettingsTouches,
};
use slint::ComponentHandle;

use crate::demo::snapshot;

/// How long a step waits before the run gives up.
const STALL: Duration = Duration::from_secs(60);
/// The half-moves of each game, before its result is declared.
const PLIES: usize = 14;

/// The screens waited for.
const HOME: ScreenId = ScreenId::Home;
const GAME: ScreenId = ScreenId::Game;
const NEW_GAME: ScreenId = ScreenId::NewGame;
const RATING: ScreenId = ScreenId::Rating;

type Touch = fn(DeviceWindow);

/// The screen waited for, the image's name if it is kept, then what is touched.
const TOUCHES: [(ScreenId, &str, Touch); 21] = [
    (HOME, "", |d| d.global::<HomeTouches>().invoke_play()),
    (NEW_GAME, "01-new-game", |d| {
        d.global::<NewGameTouches>().invoke_pick_color(0);
        d.global::<NewGameTouches>().invoke_start();
    }),
    (GAME, "", |d| {
        d.global::<GameTouches>().invoke_pick_action(2);
    }),
    (GAME, "02-menu", |d| {
        d.global::<GameMenuTouches>().invoke_pick_row(2);
    }),
    (GAME, "03-guest", |d| {
        d.global::<GameTouches>().invoke_pick_action(2);
    }),
    (GAME, "04-menu-on", |d| {
        d.global::<GameMenuTouches>().invoke_pick_row(2);
    }),
    // The first game is played here, and won.
    (GAME, "05-counted", |d| {
        d.global::<GameTouches>().invoke_ask_who();
    }),
    (GAME, "06-who", |d| {
        d.global::<GameWhoTouches>().invoke_played(true);
    }),
    (GAME, "07-a-guest", |d| {
        d.global::<GameTouches>().invoke_ask_who();
        d.global::<GameWhoTouches>().invoke_played(false);
    }),
    (GAME, "08-counted-again", |d| {
        d.global::<NewGameTouches>().invoke_open_settings();
    }),
    (ScreenId::Settings, "", |d| {
        d.global::<SettingsTouches>().invoke_pick_row(RATING_ROW);
    }),
    (RATING, "09-page", |d| {
        d.global::<RatingTouches>().invoke_pick_source(1);
    }),
    (RATING, "10-by-hand", |d| {
        d.global::<RatingTouches>().invoke_pick_source(0);
        d.global::<RatingTouches>().invoke_pick_maia(1);
        d.global::<RatingTouches>().invoke_start_over();
    }),
    (RATING, "11-sure", |d| {
        d.global::<SettingsTouches>().invoke_back();
        d.global::<SettingsTouches>().invoke_back();
    }),
    (GAME, "", |d| d.global::<HomeTouches>().invoke_play()),
    (NEW_GAME, "12-your-level", |d| {
        d.global::<OpponentTouches>().invoke_weaker();
    }),
    (NEW_GAME, "13-weaker", |d| {
        d.global::<NewGameTouches>().invoke_start();
    }),
    // The second one, a move taken back.
    (GAME, "14-not-counted", |d| {
        d.global::<NewGameTouches>().invoke_open_settings();
    }),
    (ScreenId::Settings, "", |d| {
        d.global::<SettingsTouches>().invoke_pick_row(RATING_ROW);
    }),
    (RATING, "15-page", |d| {
        d.global::<SettingsTouches>().invoke_back();
        d.global::<SettingsTouches>().invoke_back();
    }),
    (GAME, "", |d| d.global::<SetUpTouches>().invoke_back()),
];
/// The rating's place in the settings.
const RATING_ROW: i32 = 9;
/// The touches before which a game is played.
const GAMES: [usize; 2] = [6, 17];

#[derive(Debug)]
pub(crate) struct RatingDemo {
    dir: PathBuf,
    board: Sender<BoardEvent>,
    _requests: Receiver<BoardRequest>,
    step: usize,
    since: Duration,
    connected: bool,
    /// The game before this touch is over.
    played: usize,
    taken_back: bool,
    /// The pieces are back at the start, for the second game.
    set_up: bool,
}

impl RatingDemo {
    pub(crate) fn new(
        dir: PathBuf,
        board: Sender<BoardEvent>,
        requests: Receiver<BoardRequest>,
    ) -> RatingDemo {
        RatingDemo {
            dir,
            board,
            _requests: requests,
            step: 0,
            since: Duration::ZERO,
            connected: false,
            played: 0,
            taken_back: false,
            set_up: false,
        }
    }

    /// Advances the script; returns `false` once it is over.
    pub(crate) fn advance(&mut self, app: &App, device: &DeviceWindow) -> bool {
        let now = app.now();
        let waited = now.saturating_sub(self.since);
        let screen = device.get_screen();
        if waited > STALL {
            eprintln!(
                "rating demo: step {} waited {} s on screen {screen:?}: stopped",
                self.step,
                waited.as_secs()
            );
            return false;
        }
        if waited < Duration::from_millis(400) {
            return true;
        }
        if !self.connected {
            self.connected = true;
            let _ = self.board.send(BoardEvent::Connected {
                trademark: "Chessnut Air".into(),
            });
            self.show(&Board::new());
            self.since = now;
            return true;
        }
        if GAMES.get(self.played) == Some(&self.step) {
            self.play(app, now);
            return true;
        }
        let Some(&(expected, name, touch)) = TOUCHES.get(self.step) else {
            println!("{}", app.ui().estimate().to_toml());
            println!("{}", app.game_pgn());
            return false;
        };
        if screen == expected {
            if !name.is_empty() {
                snapshot(device, &self.dir, name);
            }
            let _ = device.as_weak().upgrade_in_event_loop(touch);
            self.step += 1;
            self.since = now;
        }
        true
    }

    /// A move of the game, or its end: White wins, the kings alone in the centre.
    fn play(&mut self, app: &App, now: Duration) {
        let session = app.session();
        if self.played == 1 && !self.set_up {
            self.set_up = true;
            self.show(&Board::new());
            self.since = now;
            return;
        }
        match session.phase() {
            Phase::EngineMoveToPlay(m) => {
                let mut after = session.game().current().clone();
                after.play_unchecked(m);
                self.show(after.board());
                self.since = now;
            }
            Phase::HumanToMove if self.played == 1 && !self.taken_back => {
                let positions = session.game().positions();
                if let Some(before) = positions.len().checked_sub(3).filter(|&at| at > 0) {
                    self.taken_back = true;
                    self.show(positions[before].board());
                } else {
                    self.step_on(session.game().current());
                }
                self.since = now;
            }
            Phase::HumanToMove if session.game().ply_count() < PLIES => {
                self.step_on(session.game().current());
                self.since = now;
            }
            Phase::HumanToMove => {
                let mut kings = Board::empty();
                kings.set_piece_at(Square::E4, Role::King.of(Color::White));
                kings.set_piece_at(Square::D5, Role::King.of(Color::Black));
                self.show(&kings);
                self.since = now;
            }
            Phase::Over(_) => {
                self.played += 1;
                self.since = now;
            }
            _ => {
                // The board as at the start, for the next game.
                self.show(session.game().current().board());
            }
        }
    }

    fn step_on(&self, position: &femtochess_core::shakmaty::Chess) {
        let moves = position.legal_moves();
        let mut after = position.clone();
        after.play_unchecked(moves[moves.len() / 2]);
        self.show(after.board());
    }

    /// The pieces as `board` stands, White at the bottom.
    fn show(&self, board: &Board) {
        let codes = codes_from_board(board, Orientation::WhiteBottom);
        let _ = self.board.send(BoardEvent::Pieces(codes));
    }
}
