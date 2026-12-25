//! `--snapshots DIR`: plays a short scripted game on the emulated board and saves each screen
//! as a PPM image, then quits. For checking the screens without clicking, and for the docs. It
//! starts on Home, the set-up screen and Gaia's analysis from Home's Analyse.
//!
//! The steps that need what the device lacks (the e-board, the sound output, the Wi-Fi) or the
//! card (its opening books) are skipped, with a note on the standard error; a step that never
//! sees what it waits for stops the demo.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::session::{NOTE_DURATION, Phase, Session};
use femtochess_core::shakmaty::{Board, Square};
use femtochess_eboard_proto::{BoardEmulator, PieceCode};
use femtochess_platform::Part;
use slint::{ComponentHandle, Model};

use femtochess_ui_model::{Ui, WifiState, text};

use crate::links::lock;
use femtochess_ui::platform::{self, Rgb565Pixel};
use femtochess_ui::{
    AnalysisTouches, ClockTouches, DeviceWindow, EboardWindow, GameTouches, HomeTouches,
    LichessTouches, LobbyTouches, NewGameTouches, OpponentTouches, PositionSetupTouches, ScreenId,
    SetUpTouches, SettingsTouches, WifiTouches,
};

/// How long a step waits before the demo gives up.
const STALL: Duration = Duration::from_secs(60);

/// The screens waited for.
const SET_UP: ScreenId = ScreenId::SetUpPieces;
const GAME: ScreenId = ScreenId::Game;
const ANALYSIS: ScreenId = ScreenId::Analysis;
const HOME: ScreenId = ScreenId::Home;

/// The settings list's rows.
const LANGUAGE_ROW: i32 = 0;
const VOICE_ROW: i32 = 1;
const SOUND_ROW: i32 = 2;
const BOOKS_ROW: i32 = 4;
const WIFI_ROW: i32 = 5;
const MODE_ROW: i32 = 8;
const COMPUTER_ROW: i32 = 11;

/// What the board's commands show, which a device without an e-board skips.
const NO_BOARD_COMMANDS: &str = "no e-board: no 15-book-from-the-board, 15-level-from-the-board, \
                                 15-analysis-from-the-board, 15-hint, 15b-game-over, \
                                 15c-home-after-the-game";

#[derive(Debug)]
pub(crate) struct Demo {
    dir: PathBuf,
    board: Arc<Mutex<BoardEmulator>>,
    step: usize,
    since: Duration,
}

impl Demo {
    pub(crate) fn new(dir: PathBuf, board: Arc<Mutex<BoardEmulator>>) -> Demo {
        Demo {
            dir,
            board,
            step: 0,
            since: Duration::ZERO,
        }
    }

    /// Advances the script; returns `false` once it is over.
    #[expect(clippy::too_many_lines, reason = "to be split by #292")]
    pub(crate) fn advance(
        &mut self,
        session: &Session,
        ui: &Ui,
        now: Duration,
        device: &DeviceWindow,
        eboard: &EboardWindow,
    ) -> bool {
        let waited = now.saturating_sub(self.since);
        if waited > STALL && self.step != usize::MAX {
            eprintln!(
                "snapshots demo: step {} waited {} s on screen {:?}: stopped",
                self.step,
                waited.as_secs(),
                device.get_screen()
            );
            return false;
        }
        let has = |part| ui.capabilities().has(part);
        let next = match self.step {
            // The starting position is on the board: Home, a game ready.
            0 if waited > Duration::from_millis(1500) => {
                self.save(eboard, "00-eboard");
                self.save(device, "01-home");
                if !has(Part::Eboard) {
                    let _ = device
                        .as_weak()
                        .upgrade_in_event_loop(|d| d.global::<HomeTouches>().invoke_play());
                    self.skip_to(
                        4,
                        now,
                        "no e-board: no 01a-set-up-the-pieces, 01b-analyse, 01c-ready, \
                         02-engine-move, 03-your-move, 03a-board-lost, 03b-board-back, \
                         04-fix-the-board",
                    );
                    return true;
                }
                // Its "or set up the pieces": the set-up screen.
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<HomeTouches>().invoke_set_up_pieces());
                self.step = 1000;
                self.since = now;
                return true;
            }
            1000 if device.get_screen() == SET_UP && waited > Duration::from_millis(300) => {
                self.save(device, "01a-set-up-the-pieces");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<SetUpTouches>().invoke_back());
                self.step = 1001;
                self.since = now;
                return true;
            }
            // Back on Home: Analyse, Gaia watching the game ready.
            1001 if device.get_screen() == HOME && waited > Duration::from_millis(300) => {
                let gaia = device
                    .get_home()
                    .tiles
                    .row_data(0)
                    .is_some_and(|t| t.enabled);
                if gaia {
                    let _ = device
                        .as_weak()
                        .upgrade_in_event_loop(|d| d.global::<HomeTouches>().invoke_pick_tile(0));
                    self.step = 1002;
                } else {
                    eprintln!("snapshots demo: no Gaia's network: no 01b-analyse, 01c-ready");
                    self.move_piece(Square::E2, Square::E4, session);
                    self.step = 1;
                }
                self.since = now;
                return true;
            }
            // Gaia's network loaded and a few depths seen: back to playing against Maia.
            1002 if device.get_screen() == ANALYSIS && waited > Duration::from_millis(3000) => {
                self.save(device, "01b-analyse");
                let actions = device.get_analysis().actions;
                let play = (0..actions.row_count())
                    .find(|&i| {
                        actions
                            .row_data(i)
                            .is_some_and(|a| a.label == text::play(ui.language()))
                    })
                    .and_then(|i| i32::try_from(i).ok())
                    .unwrap_or(0);
                let _ = device.as_weak().upgrade_in_event_loop(move |d| {
                    d.global::<AnalysisTouches>().invoke_pick_action(play);
                });
                self.step = 1003;
                self.since = now;
                return true;
            }
            // The game ready; its first move on the board once the mode's news is gone.
            1003 if device.get_screen() == GAME && waited > Duration::from_millis(300) => {
                self.save(device, "01c-ready");
                self.step = 1004;
                self.since = now;
                return true;
            }
            1004 if waited > NOTE_DURATION => {
                self.move_piece(Square::E2, Square::E4, session);
                self.step = 1;
                self.since = now;
                return true;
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
            // The engine's move stands on the board; now the board is unplugged.
            2 if session.phase() == Phase::HumanToMove && waited > Duration::from_millis(500) => {
                self.save(device, "03-your-move");
                lock(&self.board).plug(false);
                self.step = 230;
                self.since = now;
                return true;
            }
            // Lost: the clock waits. A move is made meanwhile, and the board plugged back in.
            230 if session.board_lost() && waited > Duration::from_millis(300) => {
                self.save(device, "03a-board-lost");
                self.move_piece(Square::D2, Square::D4, session);
                lock(&self.board).plug(true);
                self.step = 231;
                self.since = now;
                return true;
            }
            // Back: the move made meanwhile is played, and the engine answers it.
            231 if !session.board_lost()
                && matches!(session.phase(), Phase::EngineMoveToPlay(_))
                && waited > Duration::from_millis(300) =>
            {
                self.save(device, "03b-board-back");
                let codes = codes_from_board(&session.expected_board(), session.orientation());
                lock(&self.board).set_all(&codes);
                self.step = 232;
                self.since = now;
                return true;
            }
            // Now a knight is knocked over.
            232 if session.phase() == Phase::HumanToMove && waited > Duration::from_millis(500) => {
                self.move_piece(Square::G1, Square::D5, session);
                self.step = 3;
                self.since = now;
                return true;
            }
            // The corrections show after the delay.
            3 if session.corrections().is_some() && waited > Duration::from_millis(300) => {
                self.save(device, "04-fix-the-board");
                // Callbacks run after this tick, once the app is no longer borrowed.
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<HomeTouches>().invoke_play());
                true
            }
            // The New game screen with the last choices, then with new ones.
            4 if device.get_screen() == ScreenId::NewGame
                && waited > Duration::from_millis(300) =>
            {
                self.save(device, "05-new-game");
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    for _ in 0..4 {
                        d.global::<OpponentTouches>().invoke_weaker();
                    }
                    d.global::<NewGameTouches>().invoke_pick_color(2);
                    d.global::<NewGameTouches>().invoke_open_clock();
                    d.global::<ClockTouches>().invoke_pick_mode(1);
                });
                self.step = 40;
                self.since = now;
                return true;
            }
            // The clock screen: a tournament, 40 moves in 90 minutes, then 30, +30 s.
            40 if device.get_screen() == ScreenId::Clock && waited > Duration::from_millis(300) => {
                self.save(device, "05-clock");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<ClockTouches>().invoke_pick_clock(6));
                self.step = 5;
                self.since = now;
                return true;
            }
            5 if waited > Duration::from_millis(300) => {
                self.save(device, "06-new-game-choices");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<NewGameTouches>().invoke_start());
                true
            }
            // Started as Black: the board, still in the old game, must be set up again.
            6 if waited > Duration::from_millis(500) => {
                self.save(device, "07-after-start");
                if !has(Part::Eboard) {
                    // On to Lichess, as from the set-up.
                    let _ = device.as_weak().upgrade_in_event_loop(|d| {
                        d.global::<HomeTouches>().invoke_play();
                        d.global::<NewGameTouches>().invoke_open_lichess();
                    });
                    self.skip_to(9, now, "no e-board: no 08-setup, 09-from-setup");
                    return true;
                }
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<SetUpTouches>().invoke_open_setup());
                true
            }
            // The position left on the board, set up as a new game.
            7 if device.get_screen() == ScreenId::PositionSetup
                && waited > Duration::from_millis(300) =>
            {
                self.save(device, "08-setup");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<PositionSetupTouches>().invoke_start());
                true
            }
            8 if waited > Duration::from_millis(500) => {
                self.save(device, "09-from-setup");
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<HomeTouches>().invoke_play();
                    d.global::<NewGameTouches>().invoke_open_lichess();
                });
                true
            }
            // Lichess needs the Wi-Fi: on to the settings.
            9 if !has(Part::Wifi) && waited > Duration::from_millis(300) => {
                self.skip_to(11, now, "no Wi-Fi: no 10-lichess, 11-lichess-ai");
                return true;
            }
            // Lichess: the sign-in's QR code, or the lobby if signed in on this PC.
            9 if (device.get_screen() == ScreenId::Lichess
                && (device.get_lichess().qr.shown || device.get_lichess().has_action)
                || device.get_screen() == ScreenId::Lobby)
                && waited > Duration::from_millis(500) =>
            {
                self.save(device, "10-lichess");
                let lobby = device.get_screen() == ScreenId::Lobby;
                let _ = device.as_weak().upgrade_in_event_loop(move |d| {
                    if lobby {
                        d.global::<LobbyTouches>().invoke_open_ai();
                    } else {
                        d.global::<LichessTouches>().invoke_back();
                    }
                });
                true
            }
            10 if waited > Duration::from_millis(300) => {
                if device.get_screen() == ScreenId::Ai {
                    self.save(device, "11-lichess-ai");
                    let _ = device.as_weak().upgrade_in_event_loop(|d| {
                        d.global::<LichessTouches>().invoke_back();
                        d.global::<LichessTouches>().invoke_back();
                    });
                }
                true
            }
            // The settings, from the New game screen.
            11 if waited > Duration::from_millis(300) => {
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<HomeTouches>().invoke_play();
                    d.global::<NewGameTouches>().invoke_open_settings();
                });
                true
            }
            12 if device.get_screen() == ScreenId::Settings
                && waited > Duration::from_millis(300) =>
            {
                self.save(device, "12-settings");
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<SettingsTouches>().invoke_pick_row(LANGUAGE_ROW);
                });
                self.step = 120;
                self.since = now;
                return true;
            }
            // The languages, each by its own name; back to the list.
            120 if device.get_screen() == ScreenId::Settings
                && waited > Duration::from_millis(300) =>
            {
                self.save(device, "12a-language");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<SettingsTouches>().invoke_back());
                self.step = 121;
                self.since = now;
                return true;
            }
            121 if device.get_screen() == ScreenId::Settings
                && waited > Duration::from_millis(300) =>
            {
                if !has(Part::AudioOut) {
                    self.skip_to(
                        130,
                        now,
                        "no sound output: no 12b-voice, 13-sound-and-voice",
                    );
                    return true;
                }
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<SettingsTouches>().invoke_pick_row(VOICE_ROW);
                });
                self.step = 122;
                self.since = now;
                return true;
            }
            // The card's voices of the language, by their names; back to the list.
            122 if device.get_screen() == ScreenId::Settings
                && waited > Duration::from_millis(300) =>
            {
                self.save(device, "12b-voice");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<SettingsTouches>().invoke_back());
                self.step = 123;
                self.since = now;
                return true;
            }
            123 if device.get_screen() == ScreenId::Settings
                && waited > Duration::from_millis(300) =>
            {
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<SettingsTouches>().invoke_pick_row(SOUND_ROW);
                });
                self.step = 13;
                self.since = now;
                return true;
            }
            13 if device.get_screen() == ScreenId::Sound && waited > Duration::from_millis(300) => {
                self.save(device, "13-sound-and-voice");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<SettingsTouches>().invoke_back());
                self.step = 130;
                self.since = now;
                return true;
            }
            // Back on the list (its rows are known once shown): the opening books.
            130 if device.get_screen() == ScreenId::Settings
                && waited > Duration::from_millis(300) =>
            {
                if ui.books().is_empty() {
                    self.skip_to(140, now, "no opening book on the card: no 14-opening-book");
                    return true;
                }
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<SettingsTouches>().invoke_pick_row(BOOKS_ROW);
                });
                self.step = 14;
                self.since = now;
                return true;
            }
            // The books' page, when the card has books.
            14 if waited > Duration::from_millis(500) => {
                if device.get_screen() == ScreenId::Books {
                    self.save(device, "14-opening-book");
                }
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<SettingsTouches>().invoke_back());
                self.step = 140;
                self.since = now;
                return true;
            }
            // The computers of the network, for their engines (none in a scripted run).
            140 if device.get_screen() == ScreenId::Settings
                && waited > Duration::from_millis(300) =>
            {
                if !has(Part::Wifi) {
                    if has(Part::Eboard) {
                        eprintln!("snapshots demo: no Wi-Fi: no 14b-computer-engine");
                        self.new_game_on_the_board(device, now);
                    } else {
                        eprintln!("snapshots demo: no Wi-Fi: no 14b-computer-engine");
                        self.skip_to(17, now, NO_BOARD_COMMANDS);
                    }
                    return true;
                }
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<SettingsTouches>().invoke_pick_row(COMPUTER_ROW);
                });
                self.step = 141;
                self.since = now;
                return true;
            }
            141 if waited > Duration::from_millis(2000) => {
                self.save(device, "14b-computer-engine");
                if !has(Part::Eboard) {
                    // Back to the settings list, for the Wi-Fi.
                    let _ = device
                        .as_weak()
                        .upgrade_in_event_loop(|d| d.global::<SettingsTouches>().invoke_back());
                    self.skip_to(17, now, NO_BOARD_COMMANDS);
                    return true;
                }
                self.new_game_on_the_board(device, now);
                return true;
            }
            // An extra black queen on a4 picks the fourth rank's first book.
            15 if session.phase() == Phase::HumanToMove && waited > Duration::from_millis(500) => {
                lock(&self.board).set(
                    Orientation::WhiteBottom.field(Square::A4),
                    PieceCode::BlackQueen,
                );
                true
            }
            // The queen on h5: Maia's strongest level, for this game, which has no move yet.
            16 if waited > Duration::from_millis(500) => {
                self.save(device, "15-book-from-the-board");
                let mut board = lock(&self.board);
                board.set(Orientation::WhiteBottom.field(Square::A4), PieceCode::Empty);
                board.set(
                    Orientation::WhiteBottom.field(Square::H5),
                    PieceCode::BlackQueen,
                );
                self.step = 160;
                self.since = now;
                return true;
            }
            // A white queen on c5: Gaia analyses.
            160 if waited > Duration::from_millis(500) => {
                self.save(device, "15-level-from-the-board");
                let mut board = lock(&self.board);
                board.set(Orientation::WhiteBottom.field(Square::H5), PieceCode::Empty);
                board.set(
                    Orientation::WhiteBottom.field(Square::C5),
                    PieceCode::WhiteQueen,
                );
                self.step = 161;
                self.since = now;
                return true;
            }
            // Gaia's network loaded and a few depths seen: back to playing with a5.
            161 if device.get_screen() == ScreenId::Analysis
                && waited > Duration::from_millis(3000) =>
            {
                self.save(device, "15-analysis-from-the-board");
                let mut board = lock(&self.board);
                board.set(Orientation::WhiteBottom.field(Square::C5), PieceCode::Empty);
                board.set(
                    Orientation::WhiteBottom.field(Square::A5),
                    PieceCode::WhiteQueen,
                );
                self.step = 162;
                self.since = now;
                return true;
            }
            162 if waited > Duration::from_millis(500) => {
                lock(&self.board).set(Orientation::WhiteBottom.field(Square::A5), PieceCode::Empty);
                self.step = 163;
                self.since = now;
                return true;
            }
            // A hint, the game's first button.
            163 if session.phase() == Phase::HumanToMove && waited > Duration::from_millis(500) => {
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<GameTouches>().invoke_pick_action(0));
                self.step = 164;
                self.since = now;
                return true;
            }
            // The two kings in the centre, on d5 and e4: White wins.
            164 if waited > Duration::from_millis(2500) => {
                self.save(device, "15-hint");
                let mut board = lock(&self.board);
                let field = |square| Orientation::WhiteBottom.field(square);
                board.set(field(Square::E1), PieceCode::Empty);
                board.set(field(Square::E8), PieceCode::Empty);
                board.set(field(Square::E4), PieceCode::WhiteKing);
                board.set(field(Square::D5), PieceCode::BlackKing);
                self.step = 165;
                self.since = now;
                return true;
            }
            // The game over, then Home.
            165 if matches!(session.phase(), Phase::Over(_))
                && waited > Duration::from_millis(500) =>
            {
                self.save(device, "15b-game-over");
                let actions = device.get_game_actions();
                let home = (0..actions.row_count())
                    .find(|&i| {
                        actions
                            .row_data(i)
                            .is_some_and(|a| a.label == text::home(ui.language()))
                    })
                    .and_then(|i| i32::try_from(i).ok())
                    .unwrap_or(0);
                let _ = device.as_weak().upgrade_in_event_loop(move |d| {
                    d.global::<GameTouches>().invoke_pick_action(home);
                });
                self.step = 166;
                self.since = now;
                return true;
            }
            166 if device.get_screen() == HOME && waited > Duration::from_millis(300) => {
                self.save(device, "15c-home-after-the-game");
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<HomeTouches>().invoke_play();
                    d.global::<NewGameTouches>().invoke_open_settings();
                });
                self.step = 17;
                self.since = now;
                return true;
            }
            // Wi-Fi, from the settings' fourth row.
            17 if device.get_screen() == ScreenId::Settings
                && waited > Duration::from_millis(300) =>
            {
                if !has(Part::Wifi) {
                    self.skip_to(
                        22,
                        now,
                        "no Wi-Fi: no 16-wifi, 17-wifi-scan, 18-wifi-try-again, \
                         19-wifi-connected",
                    );
                    return true;
                }
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<SettingsTouches>().invoke_pick_row(WIFI_ROW);
                });
                true
            }
            18 if device.get_screen() == ScreenId::Wifi && waited > Duration::from_millis(300) => {
                self.save(device, "16-wifi");
                let _ = device
                    .as_weak()
                    .upgrade_in_event_loop(|d| d.global::<WifiTouches>().invoke_pick_action(0));
                true
            }
            // The board's network is open: a phone opens the page and tries a short password.
            19 if matches!(ui.wifi(), WifiState::SettingUp(s) if !s.phone)
                && waited > Duration::from_millis(300) =>
            {
                self.save(device, "17-wifi-scan");
                if let WifiState::SettingUp(setup) = ui.wifi() {
                    let (address, dir) = (setup.address.clone(), self.dir.clone());
                    std::thread::spawn(move || {
                        if let Some(page) = phone(&address, "GET", "") {
                            let _ = std::fs::write(dir.join("wifi-page.html"), page);
                        }
                        phone(&address, "POST", "ssid=Home&password=short");
                    });
                }
                true
            }
            20 if matches!(ui.wifi(), WifiState::SettingUp(s) if s.failed.is_some())
                && waited > Duration::from_millis(300) =>
            {
                self.save(device, "18-wifi-try-again");
                if let WifiState::SettingUp(setup) = ui.wifi() {
                    let address = setup.address.clone();
                    std::thread::spawn(move || {
                        phone(&address, "POST", "ssid=Home&password=long+enough");
                    });
                }
                true
            }
            21 if matches!(ui.wifi(), WifiState::Connected { .. })
                && waited > Duration::from_millis(300) =>
            {
                self.save(device, "19-wifi-connected");
                true
            }
            // An ending of the tables: king and rook against king, set up on the board, then Gaia
            // analysing (the settings' Mode row, twice: Brain, then Analysis).
            22 if waited > Duration::from_millis(300) => {
                if !has(Part::Eboard) {
                    eprintln!("snapshots demo: no e-board: no 20-endgame-analysis");
                    self.step = usize::MAX;
                    return false;
                }
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<SettingsTouches>().invoke_back();
                    d.global::<SettingsTouches>().invoke_back();
                    d.global::<NewGameTouches>().invoke_back();
                    d.global::<SetUpTouches>().invoke_open_setup();
                });
                // King on d1: no castling right, which the tables do not cover.
                let ending: Board = "8/8/8/4k3/8/8/8/R2K4"
                    .parse()
                    .unwrap_or_else(|_| Board::empty());
                lock(&self.board).set_all(&codes_from_board(&ending, Orientation::WhiteBottom));
                self.step = 220;
                self.since = now;
                return true;
            }
            220 if waited > Duration::from_millis(500) => {
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<PositionSetupTouches>().invoke_pick_turn(0);
                    d.global::<PositionSetupTouches>().invoke_start();
                    d.global::<HomeTouches>().invoke_play();
                    d.global::<NewGameTouches>().invoke_open_settings();
                });
                self.step = 221;
                self.since = now;
                return true;
            }
            221 if device.get_screen() == ScreenId::Settings
                && waited > Duration::from_millis(300) =>
            {
                let _ = device.as_weak().upgrade_in_event_loop(|d| {
                    d.global::<SettingsTouches>().invoke_pick_row(MODE_ROW);
                    d.global::<SettingsTouches>().invoke_pick_row(MODE_ROW);
                    d.global::<SettingsTouches>().invoke_back();
                    d.global::<NewGameTouches>().invoke_back();
                });
                self.step = 222;
                self.since = now;
                return true;
            }
            222 if device.get_screen() == ScreenId::Analysis
                && waited > Duration::from_millis(1500) =>
            {
                self.save(device, "20-endgame-analysis");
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

    /// On to the step `step`, the device or the card lacking what the steps between need: `why`
    /// on the standard error.
    fn skip_to(&mut self, step: usize, now: Duration, why: &str) {
        eprintln!("snapshots demo: {why}");
        self.step = step;
        self.since = now;
    }

    /// From the settings, back to the game, and a new game set up on the board.
    fn new_game_on_the_board(&mut self, device: &DeviceWindow, now: Duration) {
        let _ = device.as_weak().upgrade_in_event_loop(|d| {
            d.global::<SettingsTouches>().invoke_back();
            d.global::<SettingsTouches>().invoke_back();
            d.global::<NewGameTouches>().invoke_back();
        });
        self.step = 15;
        self.since = now;
        // The starting position: a new game.
        let codes = codes_from_board(&Board::new(), Orientation::WhiteBottom);
        lock(&self.board).set_all(&codes);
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
pub(crate) fn snapshot(window: &impl ComponentHandle, dir: &std::path::Path, name: &str) {
    let path = dir.join(format!("{name}.ppm"));
    let pixels = match board_pixels(window.window()) {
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

/// The window as the board draws it (RGB565, scale 1), widened to 8 bits a channel; `None` when
/// it is not drawn headless.
fn board_pixels(window: &slint::Window) -> Option<(u32, u32, Vec<[u8; 3]>)> {
    let size = window.size();
    let mut frame = vec![Rgb565Pixel::default(); size.width as usize * size.height as usize];
    platform::render(window, &mut frame)?;
    Some((
        size.width,
        size.height,
        frame.into_iter().map(platform::rgb888).collect(),
    ))
}

/// What a phone on the board's network sends: the page, or the form; the page in reply.
fn phone(address: &str, method: &str, form: &str) -> Option<String> {
    use std::io::{Read, Write};
    let host = address.trim_start_matches("http://").trim_end_matches('/');
    let mut stream = std::net::TcpStream::connect(host).ok()?;
    let path = if method == "POST" { "/join" } else { "/" };
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{form}",
        form.len()
    )
    .ok()?;
    let mut response = String::new();
    stream.read_to_string(&mut response).ok()?;
    Some(response.split_once("\r\n\r\n")?.1.to_string())
}
