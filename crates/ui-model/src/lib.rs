//! What the screens show, computed from the play session.
//!
//! Front-ends (the touch GUI, the "Pico" front-end, the simulator) draw a [`View`] and send
//! [`Command`]s; they hold no game logic.

use std::time::Duration;

use femtochess_core::board::Orientation;
use femtochess_core::movedetect::Correction;
use femtochess_core::openings::{Opening, Openings};
use femtochess_core::preferences::{
    ColorChoice, ELO_MAX, ELO_MIN, Opponent, Preferences, TIME_CONTROLS,
};
use femtochess_core::session::{Effect, Phase, Session};
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{
    Bitboard, Board, CastlingMode, Chess, Color, File, FromSetup, Move, Piece, Position,
    PositionError, Rank, Role, Setup, Square,
};

pub mod text;

/// What the player asks for from the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Undo,
    /// Opens the New game screen with the last choices.
    OpenNewGame,
    /// Leaves the New game screen without starting.
    CloseNewGame,
    Opponent(Opponent),
    Weaker,
    Stronger,
    /// An Elo picked on the slider (rounded to 50).
    SetElo(u32),
    Color(ColorChoice),
    NextTimeControl,
    /// Starts the game set on the New game screen.
    Start,
    /// Opens the position setup screen (the game is suspended).
    OpenSetup,
    /// Leaves the setup screen: the game goes on.
    CloseSetup,
    SetupTurn(Color),
    /// Castling right: 0 White O-O, 1 White O-O-O, 2 Black O-O, 3 Black O-O-O.
    ToggleCastling(usize),
    /// Turns the board round: the other side faces the player.
    FlipBoard,
    /// Starts a game from the position on the board.
    StartFromSetup,
    /// Opens the Lichess screen; signed out, it starts a sign-in at once.
    OpenLichess,
    CloseLichess,
    /// The Lichess screen's button: sign out, or sign in again.
    LichessAction,
}

/// Where the board stands with Lichess, as the network side reports it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum LichessStatus {
    /// Checking a saved sign-in.
    #[default]
    Checking,
    SignedOut,
    /// A sign-in is open: what the QR code holds and the page's address.
    Waiting {
        qr_text: String,
        address: String,
    },
    SignedIn {
        user: String,
    },
    /// The last attempt failed.
    Failed(Failure),
}

/// Why signing in failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The player refused on Lichess's page.
    Denied,
    /// The board is on no network.
    NoNetwork,
    /// Lichess could not be reached.
    Unreachable,
    /// Anything else, as the network side tells it.
    Other(String),
}

/// What the screens ask of the network side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnlineRequest {
    SignIn,
    CancelSignIn,
    SignOut,
}

/// The setup screen's choices.
#[derive(Clone, Debug)]
struct SetupDraft {
    orientation: Orientation,
    turn: Color,
    /// Castling rights the player set; `None` follows where king and rooks stand.
    castling: [Option<bool>; 4],
    error: Option<String>,
}

/// King square and rook square of each castling right, in [`Command::ToggleCastling`] order.
const CASTLING: [(Square, Square); 4] = [
    (Square::E1, Square::H1),
    (Square::E1, Square::A1),
    (Square::E8, Square::H8),
    (Square::E8, Square::A8),
];

impl SetupDraft {
    /// The castling rights in effect on `board`.
    fn castling(&self, board: &Board) -> [bool; 4] {
        let mut rights = [false; 4];
        for (i, &(king, rook)) in CASTLING.iter().enumerate() {
            let color = if i < 2 { Color::White } else { Color::Black };
            let plausible = board.piece_at(king) == Some(color.king())
                && board.piece_at(rook) == Some(color.rook());
            rights[i] = self.castling[i].unwrap_or(plausible);
        }
        rights
    }
}

/// What a command changed, beyond the session's effects.
#[derive(Debug, Default)]
pub struct Applied {
    pub effects: Vec<Effect>,
    /// The preferences changed: save them and apply them (engine level, sounds).
    pub preferences_changed: bool,
    /// For the network side.
    pub online: Vec<OnlineRequest>,
}

/// The screens' own state: the player's preferences and the New game screen while it is open.
#[derive(Clone, Debug)]
pub struct Ui {
    prefs: Preferences,
    draft: Option<Preferences>,
    setup: Option<SetupDraft>,
    /// A phone app uses the board: the squares it asks to light.
    phone: Option<Vec<Square>>,
    openings: Openings,
    lichess: LichessStatus,
    lichess_open: bool,
    available: Vec<Opponent>,
    rng: u64,
}

impl Ui {
    /// `available`: the opponents this board can offer now.
    pub fn new(prefs: Preferences, available: Vec<Opponent>, seed: u64) -> Ui {
        Ui {
            prefs,
            draft: None,
            setup: None,
            phone: None,
            openings: Openings::default(),
            lichess: LichessStatus::default(),
            lichess_open: false,
            available,
            rng: seed | 1,
        }
    }

    pub fn preferences(&self) -> &Preferences {
        &self.prefs
    }

    /// The opening names to show (empty: none).
    pub fn set_openings(&mut self, openings: Openings) {
        self.openings = openings;
    }

    /// The opening names.
    pub fn openings(&self) -> &Openings {
        &self.openings
    }

    /// The name of the game's opening, if it has one.
    pub fn opening(&self, session: &Session) -> Option<&Opening> {
        self.openings.of_game(session.game().positions())
    }

    /// What the network side says about Lichess.
    pub fn set_lichess(&mut self, status: LichessStatus) {
        self.lichess = status;
    }

    pub fn lichess(&self) -> &LichessStatus {
        &self.lichess
    }

    /// A phone app connected: the local game is suspended while the app uses the board.
    pub fn phone_connected(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        self.draft = None;
        self.setup = None;
        self.phone = Some(Vec::new());
        session.suspend(now)
    }

    /// The app left: the local game goes on.
    pub fn phone_disconnected(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        match self.phone.take() {
            Some(_) => session.resume(now),
            None => Vec::new(),
        }
    }

    /// The squares the app asks to light (from, then to, for a move); none to clear them.
    pub fn phone_lights(&mut self, squares: Vec<Square>) {
        if let Some(lights) = self.phone.as_mut() {
            *lights = squares;
        }
    }

    /// Whether a phone app uses the board.
    pub fn phone_mode(&self) -> bool {
        self.phone.is_some()
    }

    /// Applies a command to the screens and the session.
    pub fn apply(&mut self, session: &mut Session, command: Command, now: Duration) -> Applied {
        let mut applied = Applied::default();
        match (command, self.draft.as_mut()) {
            (Command::Undo, _) => applied.effects = session.undo(now),
            (Command::OpenNewGame, _) => self.draft = Some(self.prefs.clone()),
            (Command::CloseNewGame, _) => self.draft = None,
            (Command::Opponent(o), Some(d)) if self.available.contains(&o) => d.opponent = o,
            (Command::Weaker, Some(d)) => d.elo = clamp_elo(d.elo.saturating_sub(100)),
            (Command::Stronger, Some(d)) => d.elo = clamp_elo(d.elo + 100),
            (Command::SetElo(elo), Some(d)) => d.elo = clamp_elo((elo + 25) / 50 * 50),
            (Command::Color(c), Some(d)) => d.color = c,
            (Command::NextTimeControl, Some(d)) => {
                let next = TIME_CONTROLS
                    .iter()
                    .position(|&tc| tc == d.time_control)
                    .map_or(0, |i| (i + 1) % TIME_CONTROLS.len());
                d.time_control = TIME_CONTROLS[next];
            }
            (Command::OpenSetup, _) => {
                self.setup = Some(SetupDraft {
                    orientation: session.orientation(),
                    turn: Color::White,
                    castling: [None; 4],
                    error: None,
                });
                applied.effects = session.suspend(now);
            }
            (Command::CloseSetup, _) => {
                self.setup = None;
                applied.effects = session.resume(now);
            }
            (Command::SetupTurn(turn), _) => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.turn = turn;
                    setup.error = None;
                }
            }
            (Command::ToggleCastling(i), _) => {
                let board = self
                    .setup
                    .as_ref()
                    .and_then(|s| session.board_seen(s.orientation));
                if let (Some(setup), Some(board)) = (self.setup.as_mut(), board)
                    && i < 4
                {
                    let current = setup.castling(&board)[i];
                    setup.castling[i] = Some(!current);
                    setup.error = None;
                }
            }
            (Command::FlipBoard, _) => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.orientation = match setup.orientation {
                        Orientation::WhiteBottom => Orientation::BlackBottom,
                        Orientation::BlackBottom => Orientation::WhiteBottom,
                    };
                    setup.castling = [None; 4];
                    setup.error = None;
                }
            }
            (Command::OpenLichess, _) => {
                self.lichess_open = true;
                if matches!(
                    self.lichess,
                    LichessStatus::SignedOut | LichessStatus::Failed(_)
                ) {
                    applied.online.push(OnlineRequest::SignIn);
                }
            }
            (Command::CloseLichess, _) => {
                self.lichess_open = false;
                if let LichessStatus::Waiting { .. } = self.lichess {
                    applied.online.push(OnlineRequest::CancelSignIn);
                }
            }
            (Command::LichessAction, _) => match self.lichess {
                LichessStatus::SignedIn { .. } => applied.online.push(OnlineRequest::SignOut),
                LichessStatus::SignedOut | LichessStatus::Failed(_) => {
                    applied.online.push(OnlineRequest::SignIn)
                }
                LichessStatus::Checking | LichessStatus::Waiting { .. } => {}
            },
            (Command::StartFromSetup, _) => {
                let Some(setup) = self.setup.as_mut() else {
                    return applied;
                };
                let board = session
                    .board_seen(setup.orientation)
                    .unwrap_or_else(Board::empty);
                let mut rooks = Bitboard::EMPTY;
                for (on, &(_, rook)) in setup.castling(&board).iter().zip(&CASTLING) {
                    if *on {
                        rooks.add(rook);
                    }
                }
                let position = Chess::from_setup(
                    Setup {
                        board,
                        turn: setup.turn,
                        castling_rights: rooks,
                        ..Setup::empty()
                    },
                    CastlingMode::Standard,
                )
                .or_else(PositionError::ignore_invalid_castling_rights);
                match position {
                    Ok(position) => {
                        let orientation = setup.orientation;
                        self.setup = None;
                        applied.effects = session.new_game_from(position, orientation, now);
                    }
                    Err(e) => setup.error = Some(text::position_error(e.kinds())),
                }
            }
            (Command::Start, Some(_)) => {
                if let Some(draft) = self.draft.take() {
                    let human = match draft.color {
                        ColorChoice::White => Color::White,
                        ColorChoice::Black => Color::Black,
                        ColorChoice::Random => {
                            self.rng ^= self.rng << 13;
                            self.rng ^= self.rng >> 7;
                            self.rng ^= self.rng << 17;
                            if self.rng & 1 == 0 {
                                Color::White
                            } else {
                                Color::Black
                            }
                        }
                    };
                    session.set_time_control(draft.time_control);
                    applied.preferences_changed = draft != self.prefs;
                    self.prefs = draft;
                    applied.effects = session.new_game(human, now);
                }
            }
            _ => {}
        }
        applied
    }
}

fn clamp_elo(elo: u32) -> u32 {
    elo.clamp(ELO_MIN, ELO_MAX)
}

/// The screen to show.
#[derive(Clone, Debug, PartialEq)]
pub enum View {
    SetUp(SetUpView),
    Lichess(LichessView),
    PhoneApp(PhoneView),
    NewGame(NewGameView),
    Setup(SetupView),
    Game(GameView),
    EngineMove(EngineMoveView),
    FixBoard(FixView),
}

/// One option of a choice (a segmented control).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub selected: bool,
    pub enabled: bool,
}

/// The New game screen.
#[derive(Clone, Debug, PartialEq)]
pub struct NewGameView {
    pub title: String,
    pub opponents: Vec<Choice>,
    pub elo: String,
    pub elo_unit: String,
    /// Position of the Elo on the slider, 0 to 1.
    pub elo_fraction: f32,
    pub colors: Vec<Choice>,
    pub clock_label: String,
    pub time_control: String,
    pub start: String,
    /// The way to the Lichess screen.
    pub online: String,
}

/// A QR code: `size` × `size` modules, row by row, without the quiet zone around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Qr {
    pub size: usize,
    pub dark: Vec<bool>,
}

impl Qr {
    /// The code for `text`, with medium error correction; `None` if the text is too long.
    pub fn new(text: &str) -> Option<Qr> {
        let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
        let size = code.size();
        let dark = (0..size)
            .flat_map(|y| (0..size).map(move |x| (x, y)))
            .map(|(x, y)| code.get_module(x, y))
            .collect();
        Some(Qr {
            size: usize::try_from(size).ok()?,
            dark,
        })
    }
}

/// The Lichess screen: signing in by QR code, then the account.
#[derive(Clone, Debug, PartialEq)]
pub struct LichessView {
    pub title: String,
    /// At the top right: "Signed in", or nothing.
    pub status: String,
    pub qr: Option<Qr>,
    pub headline: String,
    pub text: String,
    /// The sign-in page's address, for a computer.
    pub address: String,
    /// The button: "Sign out", "Try again"; none while waiting.
    pub action: Option<String>,
}

/// A phone app uses the board: what it asks to show, since the board has no lights.
#[derive(Clone, Debug, PartialEq)]
pub struct PhoneView {
    pub title: String,
    pub status: String,
    pub board: BoardView,
    /// "The app asks", when squares are lit.
    pub asks: String,
    pub from: String,
    pub to: String,
    pub hint: String,
}

/// The position setup screen.
#[derive(Clone, Debug, PartialEq)]
pub struct SetupView {
    pub title: String,
    /// The board as read, from the side facing the player.
    pub board: BoardView,
    pub turn_label: String,
    /// White to move, Black to move.
    pub turns: Vec<Choice>,
    pub castling_label: String,
    /// White O-O, White O-O-O, Black O-O, Black O-O-O (labels without the colour).
    pub castling: Vec<Choice>,
    pub flip: String,
    pub start: String,
    /// What is wrong with the position, after a Start that failed; else a hint.
    pub message: String,
    pub error: bool,
}

/// Waiting for the starting position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetUpView {
    pub title: String,
    pub hint: String,
}

/// One player's line: name, detail, clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerLine {
    pub name: String,
    pub detail: String,
    pub clock: String,
    pub running: bool,
}

/// The glance view during a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameView {
    pub opponent: PlayerLine,
    pub you: PlayerLine,
    /// Above the move: who played it.
    pub caption: String,
    /// The last move, large, in figurine notation.
    pub headline: String,
    /// Below the move: news, thinking, result, else the opening's name.
    pub detail: String,
    pub game_over: bool,
}

/// The engine's move, to be played on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineMoveView {
    pub title: String,
    pub status: String,
    pub san: String,
    pub from_to: String,
    pub spoken: String,
    pub board: BoardView,
}

/// The board does not match the game.
#[derive(Clone, Debug, PartialEq)]
pub struct FixView {
    pub title: String,
    pub status: String,
    pub corrections: Vec<CorrectionLine>,
    pub board: BoardView,
}

/// One change to make on the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorrectionLine {
    pub verb: String,
    pub target: String,
}

/// A board drawn from the player's side: `squares` holds 64 squares, top-left first.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardView {
    pub squares: Vec<SquareView>,
    /// From and to, in square units from the top-left corner (centres at .5).
    pub arrow: Option<((f32, f32), (f32, f32))>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SquareView {
    pub col: u8,
    pub row: u8,
    pub dark: bool,
    pub piece: Option<PieceView>,
    pub mark: Mark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceView {
    pub white: bool,
    /// The filled figure (♚…♟).
    pub solid: char,
    /// The outline drawn over a white piece (♔…♙).
    pub outline: Option<char>,
    /// A piece that should be there and is not.
    pub ghost: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mark {
    #[default]
    None,
    /// The last move.
    Last,
    /// The squares of the move to play.
    Target,
    /// A square to fix.
    Wrong,
}

/// The view for the session's state at `now`; `opponent` is the engine's name.
pub fn view(session: &Session, ui: &Ui, opponent: &str, now: Duration) -> View {
    if let Some(lights) = &ui.phone {
        return View::PhoneApp(phone_view(session, lights));
    }
    if ui.lichess_open {
        return View::Lichess(lichess_view(&ui.lichess));
    }
    if let Some(draft) = &ui.draft {
        return View::NewGame(new_game_view(draft, &ui.available));
    }
    if let Some(setup) = &ui.setup {
        return View::Setup(setup_view(session, setup));
    }
    if session.phase() == Phase::WaitingForStart {
        return View::SetUp(SetUpView {
            title: text::SET_UP_TITLE.into(),
            hint: text::SET_UP_HINT.into(),
        });
    }
    if let Some(corrections) = session.corrections() {
        return View::FixBoard(fix_view(session, corrections));
    }
    match session.phase() {
        Phase::EngineMoveToPlay(m) => View::EngineMove(engine_move_view(session, m, opponent)),
        _ => View::Game(game_view(session, ui, opponent, now)),
    }
}

fn phone_view(session: &Session, lights: &[Square]) -> PhoneView {
    let board = session
        .board_seen(session.orientation())
        .unwrap_or_else(Board::empty);
    let facing = match session.orientation() {
        Orientation::WhiteBottom => Color::White,
        Orientation::BlackBottom => Color::Black,
    };
    let marks: Vec<(Square, Mark)> = lights.iter().map(|&s| (s, Mark::Target)).collect();
    let arrow = match lights {
        [from, to, ..] => Some((*from, *to)),
        _ => None,
    };
    PhoneView {
        title: text::PHONE_APP.to_string(),
        status: text::CONNECTED.to_string(),
        board: board_view(&board, facing, &marks, &[], arrow),
        asks: if lights.is_empty() {
            String::new()
        } else {
            text::APP_ASKS.to_string()
        },
        from: lights.first().map(Square::to_string).unwrap_or_default(),
        to: lights.get(1).map(|s| format!("→ {s}")).unwrap_or_default(),
        hint: if lights.is_empty() {
            text::PHONE_HINT
        } else {
            text::PHONE_LIGHTS
        }
        .to_string(),
    }
}

fn setup_view(session: &Session, setup: &SetupDraft) -> SetupView {
    let board = session
        .board_seen(setup.orientation)
        .unwrap_or_else(Board::empty);
    let facing = match setup.orientation {
        Orientation::WhiteBottom => Color::White,
        Orientation::BlackBottom => Color::Black,
    };
    let rights = setup.castling(&board);
    let choice = |label: &str, selected: bool| Choice {
        label: label.to_string(),
        selected,
        enabled: true,
    };
    SetupView {
        title: text::SET_UP_POSITION.to_string(),
        turn_label: text::TO_MOVE_LABEL.to_string(),
        turns: vec![
            choice(text::WHITE, setup.turn == Color::White),
            choice(text::BLACK, setup.turn == Color::Black),
        ],
        castling_label: text::CASTLING.to_string(),
        castling: vec![
            choice("O-O", rights[0]),
            choice("O-O-O", rights[1]),
            choice("O-O", rights[2]),
            choice("O-O-O", rights[3]),
        ],
        flip: text::FLIP.to_string(),
        start: text::START.to_string(),
        message: setup
            .error
            .clone()
            .unwrap_or_else(|| text::SETUP_HINT.to_string()),
        error: setup.error.is_some(),
        board: board_view(&board, facing, &[], &[], None),
    }
}

fn new_game_view(draft: &Preferences, available: &[Opponent]) -> NewGameView {
    let opponents = [
        (Opponent::HumanLike, text::HUMAN_LIKE),
        (Opponent::Strong, text::STRONG),
        (Opponent::Vintage, text::VINTAGE),
    ];
    let colors = [
        (ColorChoice::White, text::WHITE),
        (ColorChoice::Random, text::RANDOM),
        (ColorChoice::Black, text::BLACK),
    ];
    NewGameView {
        title: text::NEW_GAME.to_string(),
        opponents: opponents
            .iter()
            .map(|&(o, label)| Choice {
                label: label.to_string(),
                selected: draft.opponent == o,
                enabled: available.contains(&o),
            })
            .collect(),
        elo: draft.elo.to_string(),
        elo_unit: text::ELO.to_string(),
        elo_fraction: (draft.elo - ELO_MIN) as f32 / (ELO_MAX - ELO_MIN) as f32,
        colors: colors
            .iter()
            .map(|&(c, label)| Choice {
                label: label.to_string(),
                selected: draft.color == c,
                enabled: true,
            })
            .collect(),
        clock_label: text::CLOCK.to_string(),
        time_control: draft.time_control.label(),
        start: text::START.to_string(),
        online: text::LICHESS.to_string(),
    }
}

fn lichess_view(status: &LichessStatus) -> LichessView {
    let mut view = LichessView {
        title: text::LICHESS.to_string(),
        status: String::new(),
        qr: None,
        headline: String::new(),
        text: String::new(),
        address: String::new(),
        action: None,
    };
    match status {
        LichessStatus::Checking => view.headline = text::CHECKING.to_string(),
        LichessStatus::SignedOut => {
            view.headline = text::NOT_SIGNED_IN.to_string();
            view.action = Some(text::SIGN_IN.to_string());
        }
        LichessStatus::Waiting { qr_text, address } => {
            view.qr = Qr::new(qr_text);
            view.headline = text::SCAN.to_string();
            view.text = text::SCAN_HINT.to_string();
            view.address = text::or_open(address);
        }
        LichessStatus::SignedIn { user } => {
            view.status = text::SIGNED_IN.to_string();
            view.headline = user.clone();
            view.text = text::READY_ONLINE.to_string();
            view.action = Some(text::SIGN_OUT.to_string());
        }
        LichessStatus::Failed(why) => {
            view.headline = text::CANNOT_SIGN_IN.to_string();
            view.text = text::failure(why);
            view.action = Some(text::TRY_AGAIN.to_string());
        }
    }
    view
}

fn game_view(session: &Session, ui: &Ui, opponent: &str, now: Duration) -> GameView {
    let human = session.human();
    let clock = session.clock();
    let game = session.game();
    let (caption, headline) = match (game.last_san(), game.last_move_number()) {
        (Some(san), Some(number)) => {
            let mover = !game.current().turn();
            let who = if mover == human { text::YOU } else { opponent };
            (text::played(who, number), figurine(&san.to_string(), mover))
        }
        _ => {
            let colour = match human {
                Color::White => text::YOU_PLAY_WHITE,
                Color::Black => text::YOU_PLAY_BLACK,
            };
            let pawn = figure(Piece {
                color: human,
                role: Role::Pawn,
            });
            (colour.to_string(), pawn.to_string())
        }
    };
    let detail = match session.phase() {
        Phase::Over(end) => text::game_end(end, human),
        _ => match session.note(now) {
            Some(note) => text::note(note),
            None if session.phase() == Phase::EngineThinking => text::thinking(opponent),
            None => ui
                .opening(session)
                .map(|o| o.name.clone())
                .unwrap_or_default(),
        },
    };
    GameView {
        opponent: PlayerLine {
            name: opponent.to_string(),
            detail: String::new(),
            clock: format_clock(clock.remaining(!human, now)),
            running: clock.running() == Some(!human),
        },
        you: PlayerLine {
            name: text::YOU.to_string(),
            detail: if session.phase() == Phase::HumanToMove {
                text::TO_MOVE.to_string()
            } else {
                String::new()
            },
            clock: format_clock(clock.remaining(human, now)),
            running: clock.running() == Some(human),
        },
        caption,
        headline,
        detail,
        game_over: matches!(session.phase(), Phase::Over(_)),
    }
}

fn engine_move_view(session: &Session, m: Move, opponent: &str) -> EngineMoveView {
    let current = session.game().current();
    let mover = current.turn();
    let uci = UciMove::from_standard(m).to_string();
    let (from, to) = (squares_of(&uci).0, squares_of(&uci).1);
    let marks: Vec<(Square, Mark)> = [from, to]
        .into_iter()
        .flatten()
        .map(|s| (s, Mark::Target))
        .collect();
    let arrow = from.zip(to);
    EngineMoveView {
        title: text::plays(opponent),
        status: text::CLOCKS_PAUSED.to_string(),
        san: figurine(&SanPlus::from_move(current.clone(), m).to_string(), mover),
        from_to: format!(
            "{} → {}",
            uci.get(0..2).unwrap_or(""),
            uci.get(2..4).unwrap_or("")
        ),
        spoken: text::spoken(current, m),
        board: board_view(current.board(), session.human(), &marks, &[], arrow),
    }
}

fn fix_view(session: &Session, corrections: &[Correction]) -> FixView {
    let mut marks = Vec::new();
    let mut ghosts = Vec::new();
    let mut lines = Vec::new();
    for correction in corrections {
        match *correction {
            Correction::Put { square, piece } => {
                marks.push((square, Mark::Wrong));
                ghosts.push((square, piece));
                lines.push(CorrectionLine {
                    verb: text::PUT.to_string(),
                    target: format!("{}{square}", figure(piece)),
                });
            }
            Correction::Clear { square } => {
                marks.push((square, Mark::Wrong));
                lines.push(CorrectionLine {
                    verb: text::CLEAR.to_string(),
                    target: square.to_string(),
                });
            }
        }
    }
    let empty = Board::empty();
    let actual = session.actual_board().unwrap_or(&empty);
    FixView {
        title: text::FIX_THE_BOARD.to_string(),
        status: if session.clock().running().is_none() {
            text::CLOCKS_PAUSED.to_string()
        } else {
            String::new()
        },
        corrections: lines,
        board: board_view(actual, session.human(), &marks, &ghosts, None),
    }
}

fn squares_of(uci: &str) -> (Option<Square>, Option<Square>) {
    let square =
        |range: std::ops::Range<usize>| uci.get(range).and_then(|s| s.parse::<Square>().ok());
    (square(0..2), square(2..4))
}

/// A board seen from `human`'s side.
fn board_view(
    board: &Board,
    human: Color,
    marks: &[(Square, Mark)],
    ghosts: &[(Square, Piece)],
    arrow: Option<(Square, Square)>,
) -> BoardView {
    let mut squares = Vec::with_capacity(64);
    for row in 0..8u8 {
        for col in 0..8u8 {
            let square = square_at(col, row, human);
            let ghost = ghosts.iter().find(|(s, _)| *s == square).map(|&(_, p)| p);
            let piece = match ghost {
                Some(p) => Some(piece_view(p, true)),
                None => board.piece_at(square).map(|p| piece_view(p, false)),
            };
            let mark = marks
                .iter()
                .find(|(s, _)| *s == square)
                .map_or(Mark::None, |&(_, m)| m);
            squares.push(SquareView {
                col,
                row,
                dark: (square.file().to_u32() + square.rank().to_u32()).is_multiple_of(2),
                piece,
                mark,
            });
        }
    }
    let centre = |square: Square| {
        let (col, row) = cell_of(square, human);
        (f32::from(col) + 0.5, f32::from(row) + 0.5)
    };
    BoardView {
        squares,
        arrow: arrow.map(|(from, to)| (centre(from), centre(to))),
    }
}

fn square_at(col: u8, row: u8, human: Color) -> Square {
    let (file, rank) = match human {
        Color::White => (u32::from(col), 7 - u32::from(row)),
        Color::Black => (7 - u32::from(col), u32::from(row)),
    };
    Square::from_coords(File::new(file), Rank::new(rank))
}

fn cell_of(square: Square, human: Color) -> (u8, u8) {
    let (file, rank) = (square.file().to_u32() as u8, square.rank().to_u32() as u8);
    match human {
        Color::White => (file, 7 - rank),
        Color::Black => (7 - file, rank),
    }
}

fn piece_view(piece: Piece, ghost: bool) -> PieceView {
    let white = piece.color == Color::White;
    PieceView {
        white,
        solid: solid_figure(piece.role),
        outline: white.then(|| outline_figure(piece.role)),
        ghost,
    }
}

fn solid_figure(role: Role) -> char {
    match role {
        Role::King => '♚',
        Role::Queen => '♛',
        Role::Rook => '♜',
        Role::Bishop => '♝',
        Role::Knight => '♞',
        Role::Pawn => '♟',
    }
}

fn outline_figure(role: Role) -> char {
    match role {
        Role::King => '♔',
        Role::Queen => '♕',
        Role::Rook => '♖',
        Role::Bishop => '♗',
        Role::Knight => '♘',
        Role::Pawn => '♙',
    }
}

/// The figure of a piece in text: outline for White, filled for Black.
fn figure(piece: Piece) -> char {
    match piece.color {
        Color::White => outline_figure(piece.role),
        Color::Black => solid_figure(piece.role),
    }
}

/// SAN with figurines for the pieces of `mover` ("Nf3" → "♘f3").
pub fn figurine(san: &str, mover: Color) -> String {
    san.chars()
        .map(|c| match Role::from_char(c.to_ascii_lowercase()) {
            Some(role) if c.is_ascii_uppercase() && role != Role::Pawn => {
                figure(Piece { color: mover, role })
            }
            _ => c,
        })
        .collect()
}

/// A clock: "14:32", or "1:02:03" from one hour. Seconds round up, so that "0:00" means the
/// time is out.
pub fn format_clock(left: Duration) -> String {
    let s = left.as_millis().div_ceil(1000);
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::session::Settings;

    #[test]
    fn figurines_and_clocks() {
        assert_eq!(figurine("Nf3", Color::White), "♘f3");
        assert_eq!(figurine("exd8=Q+", Color::Black), "exd8=♛+");
        assert_eq!(figurine("O-O", Color::White), "O-O");
        assert_eq!(format_clock(Duration::from_secs(872)), "14:32");
        assert_eq!(format_clock(Duration::from_secs(3723)), "1:02:03");
    }

    #[test]
    fn screens_follow_the_session() {
        let mut s = Session::new(Settings::default());
        let ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let t = Duration::from_millis;
        assert!(matches!(view(&s, &ui, "Maia", t(0)), View::SetUp(_)));

        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            t(0),
        );
        let View::Game(g) = view(&s, &ui, "Maia", t(10)) else {
            panic!("game view")
        };
        assert_eq!(
            (g.you.detail.as_str(), g.you.clock.as_str(), g.you.running),
            ("to move", "15:00", true)
        );

        let mut board = Board::new();
        let pawn = board.remove_piece_at(Square::E2).expect("pawn");
        board.set_piece_at(Square::E4, pawn);
        let effects = s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(5000));
        let Some(Effect::Search { id, position, .. }) = effects.first() else {
            panic!("search")
        };
        let reply = "g8f6"
            .parse::<UciMove>()
            .expect("uci")
            .to_move(position)
            .expect("legal");
        s.on_engine_move(*id, reply, t(6000));

        let View::EngineMove(e) = view(&s, &ui, "Maia", t(6000)) else {
            panic!("engine move view")
        };
        assert_eq!(
            (e.san.as_str(), e.from_to.as_str(), e.spoken.as_str()),
            ("♞f6", "g8 → f6", "Knight f6")
        );
        assert_eq!(e.board.arrow, Some(((6.5, 0.5), (5.5, 2.5))));
        let g8 = &e.board.squares[6];
        assert_eq!(
            (g8.mark, g8.piece.map(|p| p.solid)),
            (Mark::Target, Some('♞'))
        );
    }

    #[test]
    fn the_new_game_screen_keeps_its_choices() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 7);
        let t = Duration::from_millis;
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            t(0),
        );

        ui.apply(&mut s, Command::OpenNewGame, t(10));
        for c in [
            Command::Weaker,
            Command::Weaker,
            Command::Weaker,
            Command::Weaker,
        ] {
            ui.apply(&mut s, c, t(20));
        }
        ui.apply(&mut s, Command::Opponent(Opponent::Strong), t(30));
        ui.apply(&mut s, Command::Color(ColorChoice::Black), t(40));
        ui.apply(&mut s, Command::NextTimeControl, t(50));
        let View::NewGame(v) = view(&s, &ui, "Maia", t(60)) else {
            panic!("new game view")
        };
        assert_eq!((v.elo.as_str(), v.time_control.as_str()), ("1100", "30+0"));
        assert!(
            v.opponents[0].selected && !v.opponents[1].enabled,
            "strong is not available"
        );
        assert!(v.colors[2].selected);

        let applied = ui.apply(&mut s, Command::Start, t(70));
        assert!(applied.preferences_changed);
        assert_eq!(s.human(), Color::Black);
        assert_eq!(s.settings().time_control.label(), "30+0");
        assert_eq!(ui.preferences().elo, 1100);
        assert!(!matches!(view(&s, &ui, "Maia", t(80)), View::NewGame(_)));

        ui.apply(&mut s, Command::OpenNewGame, t(90));
        ui.apply(&mut s, Command::SetElo(2580), t(91));
        ui.apply(&mut s, Command::CloseNewGame, t(92));
        assert_eq!(ui.preferences().elo, 1100, "closing keeps the old choices");
    }

    #[test]
    fn a_position_is_set_up_and_checked() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 3);
        let t = Duration::from_millis;
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            t(0),
        );
        ui.apply(&mut s, Command::OpenSetup, t(10));

        // Kings only: castling is not offered, and a lone pawn on the back rank is refused.
        let mut board = Board::empty();
        board.set_piece_at(Square::E1, Color::White.king());
        board.set_piece_at(Square::E8, Color::Black.king());
        board.set_piece_at(Square::A8, Color::White.pawn());
        s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(20));
        let View::Setup(v) = view(&s, &ui, "Maia", t(30)) else {
            panic!("setup view")
        };
        assert!(v.castling.iter().all(|c| !c.selected));
        ui.apply(&mut s, Command::StartFromSetup, t(40));
        let View::Setup(v) = view(&s, &ui, "Maia", t(50)) else {
            panic!("still the setup view")
        };
        assert!(v.error);
        assert_eq!(v.message, "A pawn is on the first or last rank");

        // Fixed, Black to move, and a castling right asked without its rook: dropped.
        board.discard_piece_at(Square::A8);
        board.set_piece_at(Square::H1, Color::White.rook());
        s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(60));
        ui.apply(&mut s, Command::SetupTurn(Color::Black), t(70));
        ui.apply(&mut s, Command::ToggleCastling(3), t(80));
        let applied = ui.apply(&mut s, Command::StartFromSetup, t(90));
        assert!(
            applied
                .effects
                .iter()
                .any(|e| matches!(e, Effect::Search { .. }))
        );
        let start = &s.game().positions()[0];
        assert_eq!(start.turn(), Color::Black);
        assert_eq!(
            femtochess_core::shakmaty::fen::Fen::from_position(
                start,
                femtochess_core::shakmaty::EnPassantMode::Legal
            )
            .to_string(),
            "4k3/8/8/8/8/8/8/4K2R b K - 0 1"
        );
    }

    #[test]
    fn a_phone_app_suspends_the_game_and_its_lights_are_shown() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 5);
        let t = Duration::from_millis;
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            t(0),
        );
        ui.phone_connected(&mut s, t(10));
        assert!(s.suspended());
        ui.phone_lights(vec![Square::E7, Square::E5]);
        let View::PhoneApp(v) = view(&s, &ui, "Maia", t(20)) else {
            panic!("phone view")
        };
        assert_eq!((v.from.as_str(), v.to.as_str()), ("e7", "→ e5"));
        assert!(v.board.arrow.is_some());
        ui.phone_disconnected(&mut s, t(30));
        assert!(!s.suspended());
        assert!(matches!(view(&s, &ui, "Maia", t(40)), View::Game(_)));
    }

    #[test]
    fn the_game_screen_names_the_opening() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 9);
        let (openings, _) = Openings::from_tsv("C20\tKing's Pawn Game\t1. e4 e5\n");
        ui.set_openings(openings);
        let t = Duration::from_millis;
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            t(0),
        );
        let mut board = Board::new();
        let pawn = board.remove_piece_at(Square::E2).expect("pawn");
        board.set_piece_at(Square::E4, pawn);
        let effects = s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(10));
        let Some(Effect::Search { id, position, .. }) = effects.first() else {
            panic!("search")
        };
        let reply = "e7e5"
            .parse::<UciMove>()
            .expect("uci")
            .to_move(position)
            .expect("legal");
        s.on_engine_move(*id, reply, t(20));
        let pawn = board.remove_piece_at(Square::E7).expect("pawn");
        board.set_piece_at(Square::E5, pawn);
        s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(9000));
        let View::Game(g) = view(&s, &ui, "Maia", t(9000)) else {
            panic!("game view")
        };
        assert_eq!(g.detail, "King's Pawn Game");
        assert_eq!(ui.opening(&s).map(|o| o.eco.as_str()), Some("C20"));
    }

    #[test]
    fn signs_in_to_lichess_from_the_new_game_screen() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 9);
        let t = Duration::ZERO;
        ui.set_lichess(LichessStatus::SignedOut);
        ui.apply(&mut s, Command::OpenNewGame, t);
        let View::NewGame(n) = view(&s, &ui, "Maia", t) else {
            panic!("new game")
        };
        assert_eq!(n.online, "Lichess");

        // Signed out, the screen starts a sign-in at once.
        let applied = ui.apply(&mut s, Command::OpenLichess, t);
        assert_eq!(applied.online, [OnlineRequest::SignIn]);
        ui.set_lichess(LichessStatus::Waiting {
            qr_text: "HTTP://192.168.1.20:8645/".into(),
            address: "http://192.168.1.20:8645/".into(),
        });
        let View::Lichess(l) = view(&s, &ui, "Maia", t) else {
            panic!("lichess")
        };
        let qr = l.qr.expect("a QR code");
        assert_eq!(
            qr.size, 25,
            "a version 2 code: big modules on a small screen"
        );
        assert_eq!(qr.dark.len(), 25 * 25);
        assert_eq!(l.address, "On a computer: 192.168.1.20:8645");
        assert_eq!(l.action, None);
        assert!(
            ui.apply(&mut s, Command::LichessAction, t)
                .online
                .is_empty()
        );

        // Leaving while waiting cancels; back on the New game screen.
        let applied = ui.apply(&mut s, Command::CloseLichess, t);
        assert_eq!(applied.online, [OnlineRequest::CancelSignIn]);
        assert!(matches!(view(&s, &ui, "Maia", t), View::NewGame(_)));

        // Signed in: no new sign-in; the button signs out.
        ui.set_lichess(LichessStatus::SignedIn {
            user: "Tester".into(),
        });
        assert!(ui.apply(&mut s, Command::OpenLichess, t).online.is_empty());
        let View::Lichess(l) = view(&s, &ui, "Maia", t) else {
            panic!("lichess")
        };
        assert_eq!(
            (l.status.as_str(), l.headline.as_str()),
            ("Signed in", "Tester")
        );
        assert_eq!(
            ui.apply(&mut s, Command::LichessAction, t).online,
            [OnlineRequest::SignOut]
        );
        assert!(ui.apply(&mut s, Command::CloseLichess, t).online.is_empty());
    }
}
