//! `--screens-demo DIR`: the screens no other scripted run shows, with stand-ins for what they
//! need ([`crate::stand_ins`]): Lichess, a computer of the network, a phone app, the secrets.
//! The script is the board's reader: it reports the link (waiting, connected, then lost for
//! each reason) and the pieces. Then:
//! - the game's buttons in each of their states: playing, Gaia watching (Kibitz, Observe, its
//!   analysis on request, the analysis mode), the game over, a game ready;
//! - a game against the vintage program with the longest name on the card;
//! - the voice's page, and the computers of the network: a pairing waiting for its owner, then
//!   refused, too late, with a computer that is not a bridge, with one that is off;
//! - Lichess: its sign-in page that cannot open, the sign-in refused by the player, by Lichess,
//!   its token refused or not kept, then signed in; the lobby's failures, a seek, a challenge,
//!   and an online game: its buttons, a draw offered, the resignation confirmed, the opponent
//!   gone, the connection lost, the board lost, the end;
//! - New game with the player's rating, the clock at rest on 12 hours and Home's top bar;
//! - a phone app on the board, which lights a move.
//!
//! Saves each screen as a PPM image and quits. A step the card cannot show (no Gaia: no hint,
//! no watching) is skipped, with a note on the standard error; a step that never sees what it
//! waits for stops the run.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use femtochess_app::App;
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::reader::{BoardEvent, BoardRequest, Lost};
use femtochess_core::session::{Phase, Session};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Color, Piece, Position, Rank, Role, Square};
use femtochess_platform::BoardKind;
use femtochess_ui::{
    AiTouches, AnalysisTouches, ChallengeTouches, DeviceWindow, GameTouches, HomeTouches, ItemData,
    ItemKind, LichessTouches, LobbyTouches, NewGameTouches, OpponentTouches, RestTouches, RowEnd,
    ScreenId, SeekingTouches, SetUpTouches, SettingsTouches, VintageTouches,
};
use femtochess_ui_model::text;
use slint::{ComponentHandle, Model};

use crate::demo::snapshot;
use crate::stand_ins::{
    AiAnswer, BridgeAnswer, MemorySecrets, PretendLichess, PretendNetwork, PretendPhone,
    TokenAnswer,
};

/// The delay before the clock at rest, in this run: longer than any step out of a game.
pub(crate) const REST_AFTER: Duration = Duration::from_secs(10);
/// How long a step waits before the run gives up.
const STALL: Duration = Duration::from_secs(60);

/// The screens waited for.
const SET_UP: ScreenId = ScreenId::SetUpPieces;
const GAME: ScreenId = ScreenId::Game;
const NEW_GAME: ScreenId = ScreenId::NewGame;
const PHONE: ScreenId = ScreenId::PhoneApp;
const LICHESS: ScreenId = ScreenId::Lichess;
const LOBBY: ScreenId = ScreenId::Lobby;
const AI: ScreenId = ScreenId::Ai;
const SEEKING: ScreenId = ScreenId::Seeking;
const CHALLENGE: ScreenId = ScreenId::Challenge;
const SETTINGS: ScreenId = ScreenId::Settings;
const ANALYSIS: ScreenId = ScreenId::Analysis;
const TABS: ScreenId = ScreenId::VintageTabs;
const VERSIONS: ScreenId = ScreenId::VintageVersions;
const REST: ScreenId = ScreenId::Rest;
const HOME: ScreenId = ScreenId::Home;

/// The settings list's rows, and the Date and time page's.
const VOICE_ROW: i32 = 1;
const DATE_AND_TIME_ROW: i32 = 7;
const MODE_ROW: i32 = 8;
const COMPUTER_ROW: i32 = 11;
const FORMAT_ROW: i32 = 2;
/// The computers' page: the board alone, then the computer heard.
const PAIRING_ROW: i32 = 0;
const COMPUTER_PC_ROW: i32 = 1;

/// What the board says it is.
const BOARD_NAME: &str = "Chessnut Air";

/// The sign-in's port, which Lichess's page cannot open while this run holds it.
const SIGN_IN_PORT: u16 = femtochess_lichess::signin::PORT;

/// What the phone answers on Lichess's page.
#[derive(Clone, Copy, Debug)]
enum OnLichess {
    Refuses,
    Accepts,
}

/// What the run puts in place of the network's far ends, of a phone and of the secrets.
#[derive(Debug)]
pub(crate) struct StandIns {
    pub lichess: PretendLichess,
    pub network: PretendNetwork,
    pub secrets: MemorySecrets,
    pub phone: PretendPhone,
}

#[derive(Debug)]
pub(crate) struct ScreensDemo {
    dir: PathBuf,
    /// The board's reader, as the script plays it; the application's requests to it.
    board: Sender<BoardEvent>,
    _requests: Receiver<BoardRequest>,
    lichess: PretendLichess,
    network: PretendNetwork,
    secrets: MemorySecrets,
    phone: PretendPhone,
    /// Lichess's sign-in port, held for a moment.
    port: Option<TcpListener>,
    /// Gaia's network is on the card (Home's Analyse says so).
    gaia: bool,
    step: u32,
    since: Duration,
}

impl ScreensDemo {
    pub(crate) fn new(
        dir: PathBuf,
        board: Sender<BoardEvent>,
        requests: Receiver<BoardRequest>,
        stand_ins: StandIns,
    ) -> ScreensDemo {
        let StandIns {
            lichess,
            network,
            secrets,
            phone,
        } = stand_ins;
        ScreensDemo {
            dir,
            board,
            _requests: requests,
            lichess,
            network,
            secrets,
            phone,
            port: None,
            gaia: false,
            step: 0,
            since: Duration::ZERO,
        }
    }

    /// Advances the script; returns `false` once it is over.
    #[expect(clippy::too_many_lines, reason = "to be split by #292")]
    pub(crate) fn advance(&mut self, app: &App, device: &DeviceWindow) -> bool {
        let now = app.now();
        let session = app.session();
        let lang = app.ui().language();
        let waited = now.saturating_sub(self.since);
        let screen = device.get_screen();
        if waited > STALL {
            eprintln!(
                "screens demo: step {} waited {} s on screen {screen:?}: stopped",
                self.step,
                waited.as_secs()
            );
            return false;
        }
        let settled = waited > Duration::from_millis(500);
        let phase = session.phase();
        let next = match self.step {
            // The link to the board, on the set-up screen: waiting, connected, lost.
            0 if screen == HOME && waited > Duration::from_millis(1500) => {
                self.save(device, "00-home-no-board");
                invoke(device, |d| d.global::<HomeTouches>().invoke_set_up_pieces());
                true
            }
            1 if screen == SET_UP && settled => {
                self.save(device, "01-link-waiting");
                self.send(BoardEvent::Connected {
                    trademark: BOARD_NAME.into(),
                });
                true
            }
            2 if settled => {
                self.save(device, "02-link-connected");
                let kinds = vec![BoardKind::Certabo, BoardKind::ChessLink];
                self.send(BoardEvent::Disconnected(Lost::Unanswered(kinds)));
                true
            }
            3 if settled => {
                self.save(device, "03-link-unanswered");
                let kind = BoardKind::Unidentified;
                self.send(BoardEvent::Disconnected(Lost::NotSupported(kind)));
                true
            }
            4 if settled => {
                self.save(device, "04-link-not-supported");
                let why = std::io::Error::from_raw_os_error(5).to_string();
                self.send(BoardEvent::Disconnected(Lost::Failed(why)));
                true
            }
            5 if settled => {
                self.save(device, "05-link-failed");
                self.send(BoardEvent::Disconnected(Lost::Unplugged));
                true
            }
            6 if settled => {
                self.save(device, "06-link-unplugged");
                invoke(device, |d| d.global::<SetUpTouches>().invoke_back());
                true
            }
            // Home without its board; then the board back, the pieces at the start.
            7 if screen == HOME && settled => {
                self.save(device, "07-home-board-lost");
                self.send(BoardEvent::Connected {
                    trademark: BOARD_NAME.into(),
                });
                self.show(&Board::new());
                true
            }
            // Without Gaia, a mode that needs it asked on the board: Analysis, a white queen on
            // c5. With Gaia, it would show its analysis: not here.
            8 if screen == HOME && settled => {
                self.gaia = device
                    .get_home()
                    .tiles
                    .row_data(0)
                    .is_some_and(|t| t.enabled);
                if self.gaia {
                    self.skip_to(10, now, "Gaia on the card: no 08-home-needs-gaia");
                    return true;
                }
                let mut board = Board::new();
                board.set_piece_at(Square::C5, piece(Color::White, Role::Queen));
                self.show(&board);
                true
            }
            9 if settled => {
                self.save(device, "08-home-needs-gaia");
                self.show(&Board::new());
                true
            }
            // A game: the player's first move, the engine's answer to play on the board.
            10 if screen == HOME && settled => {
                self.play(session, "e2e4");
                true
            }
            11 if matches!(phase, Phase::EngineMoveToPlay(_)) && settled => {
                self.save(device, "10-engine-move");
                self.show(&session.expected_board());
                true
            }
            12 if phase == Phase::HumanToMove && screen == GAME && settled => {
                self.save(device, "11-bar-playing");
                if !self.gaia {
                    self.skip_to(
                        16,
                        now,
                        "no Gaia: no 12-bar-kibitz, 13-bar-observe, 14-bar-analysis-shown, \
                         15-bar-analysis-mode",
                    );
                    return true;
                }
                // Settings › Mode, three times: Brain, Analysis, Kibitz.
                self.open_settings(device, now, 120);
                return true;
            }
            120 if screen == SETTINGS && settled => {
                self.next_mode(device, now, 3, 13);
                return true;
            }
            13 if screen == GAME && waited > Duration::from_millis(1500) => {
                self.save(device, "12-bar-kibitz");
                self.open_settings(device, now, 130);
                return true;
            }
            130 if screen == SETTINGS && settled => {
                self.next_mode(device, now, 1, 14);
                return true;
            }
            // Observe: its first button shows Gaia's analysis, which a button closes.
            14 if screen == GAME && waited > Duration::from_millis(1500) => {
                self.save(device, "13-bar-observe");
                let analysis = text::analysis(lang);
                if first_action(device).is_some_and(|a| a == analysis) {
                    invoke(device, |d| d.global::<GameTouches>().invoke_pick_action(0));
                }
                true
            }
            // Then the analysis mode: Ponder, Normal, Brain, Analysis.
            15 if screen == ANALYSIS && waited > Duration::from_millis(2500) => {
                self.save(device, "14-bar-analysis-shown");
                invoke(device, |d| {
                    d.global::<AnalysisTouches>().invoke_pick_action(0);
                });
                self.open_settings(device, now, 151);
                return true;
            }
            151 if screen == SETTINGS && settled => {
                self.next_mode(device, now, 4, 152);
                return true;
            }
            // Back to playing: Kibitz, Observe, Ponder, Normal.
            152 if screen == ANALYSIS && waited > Duration::from_millis(2500) => {
                self.save(device, "15-bar-analysis-mode");
                self.open_settings(device, now, 153);
                return true;
            }
            153 if screen == SETTINGS && settled => {
                self.next_mode(device, now, 4, 16);
                return true;
            }
            // Nothing else on the 4th and 5th ranks.
            16 if screen == GAME && settled => {
                let mut board = session.expected_board();
                for square in Square::ALL {
                    let rank = square.rank();
                    if board.piece_at(square).is_some_and(|p| p.role == Role::King)
                        || rank == Rank::Fourth
                        || rank == Rank::Fifth
                    {
                        board.discard_piece_at(square);
                    }
                }
                board.set_piece_at(Square::E4, piece(Color::White, Role::King));
                board.set_piece_at(Square::D5, piece(Color::Black, Role::King));
                self.show(&board);
                true
            }
            // The game over; the pieces set up again: a game ready, nothing played.
            17 if matches!(phase, Phase::Over(_)) && settled => {
                self.save(device, "16-bar-over");
                self.show(&Board::new());
                true
            }
            18 if screen == GAME && phase == Phase::HumanToMove && settled => {
                self.save(device, "17-bar-ready");
                invoke(device, |d| {
                    d.global::<HomeTouches>().invoke_play();
                    d.global::<NewGameTouches>().invoke_pick_opponent(2);
                    d.global::<OpponentTouches>().invoke_open_picker();
                    d.global::<VintageTouches>().invoke_pick_tab(1);
                });
                true
            }
            // The vintage program with the longest name on the card (the Strength tab lists
            // them all), its first version if it has several.
            19 if screen == TABS && settled => {
                let items: Vec<ItemData> = device.get_vintage_tabs().items.iter().collect();
                match longest(&items) {
                    Some(at) => choose_row(device, at),
                    None => {
                        invoke(device, |d| d.global::<VintageTouches>().invoke_back());
                        self.skip_to(23, now, "no vintage program: no 20-vintage-played");
                        return true;
                    }
                }
                true
            }
            20 if screen == VERSIONS && settled => {
                let items: Vec<ItemData> = device.get_vintage_versions().items.iter().collect();
                if let Some(at) = items
                    .iter()
                    .position(|i| i.kind == ItemKind::Row && !i.missing)
                {
                    choose_row(device, at);
                }
                true
            }
            20 | 21 if screen == NEW_GAME && settled => {
                self.save(device, "18-new-game-vintage");
                invoke(device, |d| d.global::<NewGameTouches>().invoke_start());
                self.step = 22;
                self.since = now;
                return true;
            }
            22 if screen == GAME && phase == Phase::HumanToMove && settled => {
                self.play(session, "e2e4");
                self.step = 220;
                self.since = now;
                return true;
            }
            220 if matches!(phase, Phase::EngineMoveToPlay(_)) && settled => {
                self.save(device, "19-vintage-engine-move");
                self.show(&session.expected_board());
                self.step = 221;
                self.since = now;
                return true;
            }
            221 if phase == Phase::HumanToMove && screen == GAME && settled => {
                self.save(device, "20-vintage-played");
                self.step = 23;
                self.since = now;
                return true;
            }
            // Back to Maia, a new game, the settings: the voice's page.
            23 if settled => {
                invoke(device, |d| {
                    d.global::<HomeTouches>().invoke_play();
                    d.global::<NewGameTouches>().invoke_pick_opponent(0);
                    d.global::<NewGameTouches>().invoke_start();
                });
                self.show(&Board::new());
                true
            }
            24 if screen == GAME && settled => {
                self.open_settings(device, now, 240);
                return true;
            }
            240 if screen == SETTINGS && settled => {
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_pick_row(VOICE_ROW);
                });
                self.step = 25;
                self.since = now;
                return true;
            }
            25 if screen == SETTINGS && settled => {
                self.save(device, "30-voice");
                invoke(device, |d| d.global::<SettingsTouches>().invoke_back());
                self.step = 250;
                self.since = now;
                return true;
            }
            250 if screen == SETTINGS && settled => {
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_pick_row(COMPUTER_ROW);
                });
                self.step = 26;
                self.since = now;
                return true;
            }
            // The computers of the network: Study PC heard; a pairing, cancelled.
            26 if screen == SETTINGS && waited > Duration::from_millis(1500) => {
                self.save(device, "31-computers");
                self.network.answer(BridgeAnswer::Waits);
                invoke(device, |d| {
                    d.global::<SettingsTouches>()
                        .invoke_pick_row(COMPUTER_PC_ROW);
                });
                true
            }
            27 if waited > Duration::from_millis(1500) => {
                self.save(device, "32-pairing");
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_pick_row(PAIRING_ROW);
                });
                true
            }
            28 if waited > Duration::from_millis(1000) => {
                self.network.answer(BridgeAnswer::Refuses);
                invoke(device, |d| {
                    d.global::<SettingsTouches>()
                        .invoke_pick_row(COMPUTER_PC_ROW);
                });
                true
            }
            29 if waited > Duration::from_millis(1500) => {
                self.save(device, "34-not-paired-refused");
                self.network.answer(BridgeAnswer::TooLate);
                invoke(device, |d| {
                    d.global::<SettingsTouches>()
                        .invoke_pick_row(COMPUTER_PC_ROW);
                });
                true
            }
            30 if waited > Duration::from_millis(1500) => {
                self.save(device, "35-not-paired-too-late");
                self.network.answer(BridgeAnswer::Babbles);
                invoke(device, |d| {
                    d.global::<SettingsTouches>()
                        .invoke_pick_row(COMPUTER_PC_ROW);
                });
                true
            }
            31 if waited > Duration::from_millis(1500) => {
                self.save(device, "36-not-paired-not-a-bridge");
                self.network.answer(BridgeAnswer::Off);
                invoke(device, |d| {
                    d.global::<SettingsTouches>()
                        .invoke_pick_row(COMPUTER_PC_ROW);
                });
                true
            }
            // Lichess, signed out: its sign-in page cannot open (its port taken), then opens.
            32 if waited > Duration::from_millis(2500) => {
                self.save(device, "37-not-paired-off");
                match TcpListener::bind(("0.0.0.0", SIGN_IN_PORT)) {
                    Ok(port) => self.port = Some(port),
                    Err(e) => eprintln!("screens demo: port {SIGN_IN_PORT} already taken: {e}"),
                }
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_back();
                    d.global::<SettingsTouches>().invoke_back();
                    d.global::<NewGameTouches>().invoke_open_lichess();
                });
                self.step = 34;
                self.since = now;
                return true;
            }
            34 if screen == LICHESS && waited > Duration::from_millis(1000) => {
                self.save(device, "40-lichess-no-page");
                self.port = None;
                invoke(device, |d| d.global::<LichessTouches>().invoke_act());
                true
            }
            // The player refuses on Lichess's page.
            35 if waiting_address(app).is_some() && settled => {
                if let Some(address) = waiting_address(app) {
                    phone(address, OnLichess::Refuses);
                }
                true
            }
            36 if waiting_address(app).is_none() && settled => {
                self.save(device, "41-lichess-denied");
                self.lichess.answer_token(TokenAnswer::Refused);
                invoke(device, |d| d.global::<LichessTouches>().invoke_act());
                true
            }
            // Lichess refuses the code, then the token's request; then the token is not kept.
            37 if waiting_address(app).is_some() && settled => {
                if let Some(address) = waiting_address(app) {
                    phone(address, OnLichess::Accepts);
                }
                true
            }
            38 if waiting_address(app).is_none() && settled => {
                self.save(device, "42-lichess-refused");
                self.lichess.answer_token(TokenAnswer::Unauthorized);
                invoke(device, |d| d.global::<LichessTouches>().invoke_act());
                true
            }
            39 if waiting_address(app).is_some() && settled => {
                if let Some(address) = waiting_address(app) {
                    phone(address, OnLichess::Accepts);
                }
                true
            }
            40 if waiting_address(app).is_none() && settled => {
                self.save(device, "43-lichess-expired");
                self.lichess.answer_token(TokenAnswer::Granted);
                self.secrets.refuse_token(true);
                invoke(device, |d| d.global::<LichessTouches>().invoke_act());
                true
            }
            41 if waiting_address(app).is_some() && settled => {
                if let Some(address) = waiting_address(app) {
                    phone(address, OnLichess::Accepts);
                }
                true
            }
            42 if waiting_address(app).is_none() && settled => {
                self.save(device, "44-lichess-not-kept");
                self.secrets.refuse_token(false);
                invoke(device, |d| d.global::<LichessTouches>().invoke_act());
                true
            }
            43 if waiting_address(app).is_some() && settled => {
                if let Some(address) = waiting_address(app) {
                    phone(address, OnLichess::Accepts);
                }
                true
            }
            // Signed in: the lobby. A game against the AI fails on the network, then Lichess
            // refuses it.
            44 if screen == LOBBY && settled => {
                self.save(device, "45-lichess-lobby");
                self.lichess.answer_ai(AiAnswer::Unreachable);
                invoke(device, |d| d.global::<LobbyTouches>().invoke_open_ai());
                true
            }
            45 if screen == AI && settled => {
                invoke(device, |d| d.global::<AiTouches>().invoke_start());
                true
            }
            46 if screen == LOBBY && waited > Duration::from_millis(1000) => {
                self.save(device, "46-lobby-unreachable");
                self.lichess.answer_ai(AiAnswer::Refused);
                invoke(device, |d| {
                    d.global::<LobbyTouches>().invoke_open_ai();
                    d.global::<AiTouches>().invoke_start();
                });
                true
            }
            // A seek, cancelled.
            // A player's challenge, accepted: the game starts.
            47 if screen == LOBBY && waited > Duration::from_millis(1000) => {
                self.save(device, "47-lobby-refused");
                if !self.lichess.challenge() {
                    eprintln!("screens demo: the account's event stream is not open");
                }
                true
            }
            48 if screen == CHALLENGE && settled => {
                self.save(device, "48-challenge");
                invoke(device, |d| d.global::<ChallengeTouches>().invoke_accept());
                true
            }
            49 if session.remote()
                && phase == Phase::HumanToMove
                && waited > Duration::from_secs(1) =>
            {
                self.save(device, "50-online-start");
                self.play(session, "e2e4");
                true
            }
            50 if matches!(phase, Phase::EngineMoveToPlay(_)) && settled => {
                self.save(device, "51-online-opponent-move");
                self.show(&session.expected_board());
                true
            }
            51 if phase == Phase::HumanToMove && screen == GAME && settled => {
                self.save(device, "52-online-playing");
                self.lichess.offer_draw();
                true
            }
            52 if settled => {
                self.save(device, "53-online-draw-offered");
                invoke(device, |d| d.global::<GameTouches>().invoke_pick_action(1));
                true
            }
            53 if settled => {
                self.save(device, "54-online-confirm-resign");
                self.lichess.opponent_gone();
                true
            }
            54 if settled => {
                self.save(device, "55-online-claim");
                self.lichess.lose_game(true);
                true
            }
            55 if waited > Duration::from_millis(1500) => {
                self.save(device, "56-online-reconnecting");
                self.lichess.lose_game(false);
                true
            }
            // Back after a while; then the board lost, and back.
            56 if waited > Duration::from_secs(5) => {
                self.send(BoardEvent::Disconnected(Lost::Unplugged));
                true
            }
            57 if session.board_lost() && settled => {
                self.save(device, "57-online-board-lost");
                self.send(BoardEvent::Connected {
                    trademark: BOARD_NAME.into(),
                });
                self.show(&session.expected_board());
                true
            }
            // The opponent resigns.
            58 if !session.board_lost() && settled => {
                self.lichess.resign();
                true
            }
            // Over: its Lichess button, the lobby; a seek, cancelled (after the game: a game that
            // starts soon after a cancelled seek is aborted).
            59 if matches!(phase, Phase::Over(_)) && settled => {
                self.save(device, "58-online-over");
                let actions = device.get_game_actions();
                let at = (0..actions.row_count())
                    .find(|&i| {
                        actions
                            .row_data(i)
                            .is_some_and(|a| a.label == text::LICHESS)
                    })
                    .and_then(|i| i32::try_from(i).ok());
                match at {
                    Some(at) => invoke(device, move |d| {
                        d.global::<GameTouches>().invoke_pick_action(at);
                    }),
                    None => invoke(device, |d| {
                        d.global::<NewGameTouches>().invoke_open_lichess();
                    }),
                }
                self.step = 590;
                self.since = now;
                return true;
            }
            590 if screen == LOBBY && settled => {
                invoke(device, |d| d.global::<LobbyTouches>().invoke_seek(0));
                self.step = 591;
                self.since = now;
                return true;
            }
            591 if screen == SEEKING && settled => {
                self.save(device, "59-lobby-seeking");
                invoke(device, |d| d.global::<SeekingTouches>().invoke_cancel());
                self.step = 592;
                self.since = now;
                return true;
            }
            592 if screen == LOBBY && settled => {
                invoke(device, |d| {
                    d.global::<LichessTouches>().invoke_back();
                    d.global::<HomeTouches>().invoke_play();
                });
                self.step = 60;
                self.since = now;
                return true;
            }
            // New game, with the player's Lichess rating under Maia's.
            60 if screen == NEW_GAME && settled => {
                self.save(device, "60-new-game-rating");
                invoke(device, |d| {
                    d.global::<NewGameTouches>().invoke_open_settings();
                });
                self.step = 600;
                self.since = now;
                return true;
            }
            600 if screen == SETTINGS && settled => {
                invoke(device, |d| {
                    d.global::<SettingsTouches>()
                        .invoke_pick_row(DATE_AND_TIME_ROW);
                });
                self.step = 61;
                self.since = now;
                return true;
            }
            // The time on 12 hours (from "as the language", 24-hour, then 12-hour: a row's touch
            // reads the view on the screen, one a tick); Home, then the clock at rest.
            61 | 62 if screen == SETTINGS && settled => {
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_pick_row(FORMAT_ROW);
                });
                true
            }
            63 if screen == SETTINGS && settled => {
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_back();
                    d.global::<SettingsTouches>().invoke_back();
                    d.global::<NewGameTouches>().invoke_back();
                });
                true
            }
            64 if screen == GAME && settled => {
                let home = text::home(lang);
                let actions = device.get_game_actions();
                let at = (0..actions.row_count())
                    .find(|&i| actions.row_data(i).is_some_and(|a| a.label == home))
                    .and_then(|i| i32::try_from(i).ok());
                match at {
                    Some(at) => invoke(device, move |d| {
                        d.global::<GameTouches>().invoke_pick_action(at);
                    }),
                    None => invoke(device, |d| d.global::<SetUpTouches>().invoke_back()),
                }
                true
            }
            // A touch wakes it to Home, its top bar on 12 hours too.
            65 if screen == REST && settled => {
                self.save(device, "70-rest-12-hour");
                invoke(device, |d| d.global::<RestTouches>().invoke_wake());
                true
            }
            // A phone app on the board: it asks for a move, lit on its squares (g1, f3); gone.
            66 if screen == HOME && settled => {
                self.save(device, "71-home-12-hour");
                self.phone.connect();
                true
            }
            67 if screen == PHONE && settled => {
                self.save(device, "72-phone-app");
                self.phone.light(62, 45);
                true
            }
            68 if settled => {
                self.save(device, "73-phone-app-lights");
                self.phone.disconnect();
                true
            }
            69 if screen != PHONE && settled => {
                self.save(device, "74-phone-app-gone");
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

    /// New game, then the settings; on to the step `step` once they show.
    fn open_settings(&mut self, device: &DeviceWindow, now: Duration, step: u32) {
        invoke(device, |d| {
            d.global::<HomeTouches>().invoke_play();
            d.global::<NewGameTouches>().invoke_open_settings();
        });
        self.step = step;
        self.since = now;
    }

    /// The settings' Mode row touched `times` (once the list is on the screen: a row's touch
    /// reads the view drawn), then back to the game; on to the step `step`.
    fn next_mode(&mut self, device: &DeviceWindow, now: Duration, times: usize, step: u32) {
        invoke(device, move |d| {
            for _ in 0..times {
                d.global::<SettingsTouches>().invoke_pick_row(MODE_ROW);
            }
            d.global::<SettingsTouches>().invoke_back();
            d.global::<NewGameTouches>().invoke_back();
        });
        self.step = step;
        self.since = now;
    }

    /// On to the step `step`, the card lacking what the steps between need: `why` on the
    /// standard error.
    fn skip_to(&mut self, step: u32, now: Duration, why: &str) {
        eprintln!("screens demo: {why}");
        self.step = step;
        self.since = now;
    }

    fn send(&self, event: BoardEvent) {
        let _ = self.board.send(event);
    }

    /// The pieces as `board` stands, White at the bottom.
    fn show(&self, board: &Board) {
        let codes = codes_from_board(board, Orientation::WhiteBottom);
        self.send(BoardEvent::Pieces(codes));
    }

    /// The player's move `uci`, played on the board.
    fn play(&self, session: &Session, uci: &str) {
        let mut position = session.game().current().clone();
        match uci
            .parse::<UciMove>()
            .ok()
            .and_then(|m| m.to_move(&position).ok())
        {
            Some(m) => {
                position.play_unchecked(m);
                self.show(position.board());
            }
            None => eprintln!("screens demo: {uci} is not legal here"),
        }
    }

    fn save(&self, device: &DeviceWindow, name: &str) {
        snapshot(device, &self.dir, name);
    }
}

fn piece(color: Color, role: Role) -> Piece {
    Piece { color, role }
}

/// The game's first button.
fn first_action(device: &DeviceWindow) -> Option<slint::SharedString> {
    let actions = device.get_game_actions();
    actions.row_data(0).map(|action| action.label)
}

/// The program of the picker's list with the longest name on the card.
fn longest(items: &[ItemData]) -> Option<usize> {
    (0..items.len())
        .filter(|&i| items[i].kind == ItemKind::Row && !items[i].missing)
        .max_by_key(|&i| {
            let item = &items[i];
            // A program of several versions: its name, and the longest version's.
            let versions = if item.end == RowEnd::Versions { 8 } else { 0 };
            item.name.chars().count() + versions
        })
}

/// The address of Lichess's sign-in page, while it waits for the phone.
fn waiting_address(app: &App) -> Option<String> {
    match app.ui().lichess() {
        femtochess_lichess::service::Account::Waiting { address, .. } => Some(address.clone()),
        _ => None,
    }
}

/// A phone that scans the code: the board's page sends it to Lichess, where the player
/// refuses, or accepts and Lichess sends them back with a code.
fn phone(address: String, answer: OnLichess) {
    std::thread::spawn(move || {
        let Some(location) = get(&address).and_then(|page| header(&page, "location")) else {
            eprintln!("screens demo: the sign-in page sent no one to Lichess");
            return;
        };
        let state = location
            .split(['?', '&'])
            .find_map(|p| p.strip_prefix("state="))
            .unwrap_or_default()
            .to_string();
        let query = match answer {
            OnLichess::Refuses => "error=access_denied&error_description=user+cancelled",
            OnLichess::Accepts => "code=femtochess-screens-demo",
        };
        let back = format!("{address}callback?{query}&state={state}");
        get(&back);
    });
}

/// A browser's GET: the answer, headers and body.
fn get(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let mut stream = std::net::TcpStream::connect(host).ok()?;
    write!(
        stream,
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    Some(answer)
}

/// A header of an HTTP answer, by its name in lower case.
fn header(answer: &str, name: &str) -> Option<String> {
    answer.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (key.trim().to_ascii_lowercase() == name).then(|| value.trim().to_string())
    })
}

/// Callbacks run after this tick, once the app is no longer borrowed.
fn invoke(device: &DeviceWindow, f: impl FnOnce(DeviceWindow) + Send + 'static) {
    let _ = device.as_weak().upgrade_in_event_loop(f);
}

/// The row `at` of the picker's list acts, as a touch on it would.
fn choose_row(device: &DeviceWindow, at: usize) {
    if let Ok(at) = i32::try_from(at) {
        invoke(device, move |d| {
            d.global::<VintageTouches>().invoke_pick_row(at);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_by_its_name() {
        let answer =
            "HTTP/1.1 302 Found\r\nLocation: https://lichess.org/oauth?a=1&state=xyz\r\n\r\n";
        assert_eq!(
            header(answer, "location").as_deref(),
            Some("https://lichess.org/oauth?a=1&state=xyz")
        );
        assert_eq!(header(answer, "content-type"), None);
    }

    #[test]
    fn the_longest_program_on_the_card() {
        let item = |name: &str, missing| ItemData {
            kind: ItemKind::Row,
            name: name.into(),
            missing,
            ..ItemData::default()
        };
        let items = [
            item("Mephisto", false),
            item("Advanced Voice Chess Challenger", true),
            item("Voice Sensory Chess Challenger", false),
        ];
        assert_eq!(longest(&items), Some(2));
        assert_eq!(longest(&items[..2]), Some(0));
    }
}
