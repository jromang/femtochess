//! `--tutor-demo DIR`: the tutor (#90) in a deterministic game. The script is the board's reader:
//! it shows the pieces and plays the player's moves.
//!
//! - the Ruy Lopez of the tutor's mock-up set up on the board, a game from it against the
//!   opponent of the card (Maia, with its weights; Gaia judging beside it on the PC);
//! - Settings › Tutor: its page, "Mistakes and players" chosen (the judge starts then, on the
//!   Ruy Lopez: what it sees is the same from one run to the next);
//! - a blunder, Bb5?? (the bishop given to a6xb5): the tutor's screen, then Take back and the
//!   board set back;
//! - a mistake, Nxe5? (the mock-up's move, a knight for a pawn): the tutor's screen (once the
//!   opponent has answered: the score after it comes from Gaia's search then), Keep it, the
//!   opponent's move played, then a move whose players' share shows in the game's news;
//! - the game's PGN, with the tutor's marks and comments, written as `tutor-game.pgn`.
//!
//! Saves each screen as a PPM image and quits. Without Gaia's network (and no computer of the
//! network), no verdict: the game shows the tutor's notice, and the steps of the verdicts are
//! skipped with a note on the standard error; a step that never sees what it waits for stops the
//! run. The seed is fixed: Maia's answers are the same from one run to the next.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use femtochess_app::App;
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::reader::{BoardEvent, BoardRequest};
use femtochess_core::session::{Phase, Session};
use femtochess_core::shakmaty::fen::Fen;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, CastlingMode, Chess, Position};
use femtochess_ui::{
    DeviceWindow, HomeTouches, NewGameTouches, PositionSetupTouches, ScreenId, SetUpTouches,
    SettingsTouches, TutorTouches,
};
use femtochess_ui_model::text;
use femtochess_ui_model::tutor::Judge;
use slint::ComponentHandle;

use crate::demo::snapshot;

/// How long a step waits before the run gives up.
const STALL: Duration = Duration::from_secs(60);
/// The seed of this run: Maia's moves the same each time.
pub(crate) const SEED: u64 = 90;

/// The screens waited for.
const SET_UP: ScreenId = ScreenId::SetUpPieces;
const GAME: ScreenId = ScreenId::Game;
const ENGINE_MOVE: ScreenId = ScreenId::EngineMove;
const FIX: ScreenId = ScreenId::FixBoard;
const SETUP: ScreenId = ScreenId::PositionSetup;
const SETTINGS: ScreenId = ScreenId::Settings;
const HOME: ScreenId = ScreenId::Home;
const TUTOR: ScreenId = ScreenId::Tutor;

/// The settings list's Tutor row, and its page's "Mistakes and players".
const TUTOR_ROW: i32 = 10;
const PLAYERS_LEVEL: i32 = 2;

/// The tutor's mock-up's position: the Ruy Lopez, White to play its fifth move.
const RUY: &str = "r1bqkb1r/1ppp1ppp/p1n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 2 5";
/// What the board says it is.
const BOARD_NAME: &str = "Chessnut Air";

#[derive(Debug)]
pub(crate) struct TutorDemo {
    dir: PathBuf,
    board: Sender<BoardEvent>,
    _requests: Receiver<BoardRequest>,
    step: u32,
    since: Duration,
}

impl TutorDemo {
    pub(crate) fn new(
        dir: PathBuf,
        board: Sender<BoardEvent>,
        requests: Receiver<BoardRequest>,
    ) -> TutorDemo {
        TutorDemo {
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
        let session = app.session();
        let waited = now.saturating_sub(self.since);
        let screen = device.get_screen();
        if waited > STALL {
            eprintln!(
                "tutor demo: step {} waited {} s on screen {screen:?}: stopped",
                self.step,
                waited.as_secs()
            );
            return false;
        }
        let settled = waited > Duration::from_millis(500);
        let phase = session.phase();
        // The judge has seen the position the player moves from, and Maia given its policy.
        let judged = || {
            let work = app.ui().tutor_work(session);
            work.judge.is_none() && work.share.is_none()
        };
        let next = match self.step {
            // The board answers, the pieces at the start: Home.
            0 if screen == HOME && waited > Duration::from_millis(1500) => {
                let _ = self.board.send(BoardEvent::Connected {
                    trademark: BOARD_NAME.into(),
                });
                self.show(&Board::new());
                true
            }
            // The Ruy Lopez set up on the board, a game from it (the tutor still off: its judge
            // starts on this position, the same each time).
            1 if screen == HOME && settled => {
                self.show(ruy().board());
                invoke(device, |d| d.global::<HomeTouches>().invoke_set_up_pieces());
                true
            }
            2 if screen == SET_UP && settled => {
                invoke(device, |d| d.global::<SetUpTouches>().invoke_open_setup());
                true
            }
            3 if screen == SETUP && settled => {
                self.save(device, "01-setup-ruy");
                invoke(device, |d| {
                    d.global::<PositionSetupTouches>().invoke_start();
                });
                true
            }
            // Settings › Tutor: its page; "Mistakes and players".
            4 if screen == GAME && settled => {
                invoke(device, |d| {
                    d.global::<NewGameTouches>().invoke_open_settings();
                });
                true
            }
            5 if screen == SETTINGS && settled => {
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_pick_row(TUTOR_ROW);
                });
                true
            }
            6 if screen == SETTINGS && settled => {
                self.save(device, "02-tutor-page");
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_pick_row(PLAYERS_LEVEL);
                });
                true
            }
            // Back on the list: the page again, the level chosen in use.
            7 if screen == SETTINGS && settled => {
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_pick_row(TUTOR_ROW);
                });
                true
            }
            8 if screen == SETTINGS && settled => {
                self.save(device, "03-tutor-chosen-page");
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_back();
                    d.global::<SettingsTouches>().invoke_back();
                });
                true
            }
            // The judge works while the player thinks; without it, no verdict.
            9 if screen == GAME && phase == Phase::HumanToMove && settled && judged() => {
                self.save(device, "04-game-ruy");
                if let Judge::Missing(_) = app.ui().tutor_sources(session).judge {
                    self.play(session, "f3e5");
                    self.skip_to(
                        90,
                        now,
                        "no Gaia's network: no 05-blunder, 06-take-back, 07-mistake, 08-kept",
                    );
                    return true;
                }
                // 5. Bb5??: a6xb5.
                self.play(session, "a4b5");
                true
            }
            // The judge's work done before each touch: the same verdicts from one run to the next.
            10 if screen == TUTOR && settled && judged() => {
                self.save(device, "05-blunder");
                invoke(device, |d| d.global::<TutorTouches>().invoke_pick_action(0));
                true
            }
            // Taken back: the board to set back.
            11 if screen == FIX && settled => {
                self.save(device, "06-take-back");
                self.show(ruy().board());
                true
            }
            // 5. Nxe5?: its verdict once the opponent has answered.
            12 if screen == GAME && phase == Phase::HumanToMove && settled && judged() => {
                self.play(session, "f3e5");
                true
            }
            13 if screen == TUTOR && settled && judged() => {
                self.save(device, "07-mistake");
                invoke(device, |d| d.global::<TutorTouches>().invoke_pick_action(1));
                true
            }
            // Kept: the opponent's move to play; played, then the player's next move, its
            // players' share in the game's news.
            14 if screen == ENGINE_MOVE && settled => {
                self.save(device, "08-kept");
                self.show(&session.expected_board());
                true
            }
            15 if screen == GAME && phase == Phase::HumanToMove && settled && judged() => {
                let next = ["d2d4", "b1c3", "e1g1", "d2d3"]
                    .into_iter()
                    .find(|m| legal(session, m).is_some());
                match next {
                    Some(m) => self.play(session, m),
                    None => eprintln!("tutor demo: no move of the list is legal"),
                }
                true
            }
            16 if screen == GAME && waited > Duration::from_millis(300) => {
                self.save(device, "09-players-news");
                self.write_pgn(app);
                return false;
            }
            // Without a judge: the game's news says so, once.
            90 if screen == GAME && waited > Duration::from_millis(300) => {
                self.save(device, "05-no-verdict");
                let notice = app.ui().notice(now).unwrap_or_default().to_string();
                let lang = app.ui().language();
                let missing = text::tutor_missing_notice(
                    lang,
                    Some(femtochess_ui_model::tutor::Missing::Gaia),
                );
                if notice.contains(&missing) {
                    eprintln!("tutor demo: {notice}");
                }
                self.write_pgn(app);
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

    fn skip_to(&mut self, step: u32, now: Duration, note: &str) {
        eprintln!("tutor demo: {note}");
        self.step = step;
        self.since = now;
    }

    /// The pieces as `board` stands, White at the bottom.
    fn show(&self, board: &Board) {
        let codes = codes_from_board(board, Orientation::WhiteBottom);
        let _ = self.board.send(BoardEvent::Pieces(codes));
    }

    /// The player's move `uci`, played on the board.
    fn play(&self, session: &Session, uci: &str) {
        match legal(session, uci) {
            Some(m) => {
                let mut position = session.game().current().clone();
                position.play_unchecked(m);
                self.show(position.board());
            }
            None => eprintln!("tutor demo: {uci} is not legal here"),
        }
    }

    fn save(&self, device: &DeviceWindow, name: &str) {
        snapshot(device, &self.dir, name);
    }

    /// The game's PGN, as it would be saved, in the run's folder.
    fn write_pgn(&self, app: &App) {
        let path = self.dir.join("tutor-game.pgn");
        match std::fs::write(&path, app.game_pgn()) {
            Ok(()) => println!("saved {}", path.display()),
            Err(e) => eprintln!("could not save {}: {e}", path.display()),
        }
    }
}

/// The Ruy Lopez of the mock-up.
fn ruy() -> Chess {
    RUY.parse::<Fen>()
        .ok()
        .and_then(|fen| fen.into_position(CastlingMode::Standard).ok())
        .unwrap_or_default()
}

/// The move `uci`, if it is legal in the game's position.
fn legal(session: &Session, uci: &str) -> Option<femtochess_core::shakmaty::Move> {
    uci.parse::<UciMove>()
        .ok()?
        .to_move(session.game().current())
        .ok()
}

/// Callbacks run after this tick, once the app is no longer borrowed.
fn invoke(device: &DeviceWindow, f: impl FnOnce(DeviceWindow) + Send + 'static) {
    let _ = device.as_weak().upgrade_in_event_loop(f);
}
