//! The view of the session's state: which screen shows, and what it says.

use std::time::Duration;

use femtochess_core::session::{Phase, Session};

use crate::game::{engine_move_view, fix_view, game_view, interrupted_view};
use crate::navigation::{HomePage, Screen};
use crate::online::opponent_name;
use crate::phone::phone_view;
use crate::setup::setup_view;
use crate::{
    AiView, AnalysisView, BooksView, ChallengeView, ClockView, Command, CustomView, EngineMoveView,
    FixView, GameView, GamesView, HomeView, InterruptedView, LichessView, LobbyView, NewGameView,
    PhoneView, RatingView, ReplayView, RestView, SayingsView, SeekingView, SetTimeView, SetUpView,
    SettingsView, SetupView, SoundView, TimeZoneView, TrainingView, TutorView, Ui, UpdatesView,
    VintageView, VoiceView, WifiView,
};

/// The screen to show.
#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Panel(crate::PanelView),
    /// The root when no game is in progress (#176).
    Home(HomeView),
    /// Home's "or set up the pieces": waiting for the starting position.
    SetUp(SetUpView),
    Lichess(LichessView),
    Lobby(LobbyView),
    Ai(AiView),
    Seeking(SeekingView),
    Challenge(ChallengeView),
    Settings(SettingsView),
    ProfileName(crate::ProfileNameView),
    Sound(SoundView),
    Books(BooksView),
    Wifi(WifiView),
    Clock(ClockView),
    /// The player's own time control.
    Custom(CustomView),
    /// The vintage machines' picker, from the New game screen.
    Vintage(VintageView),
    PhoneApp(PhoneView),
    /// Gaia's analysis: in analysis mode, or asked for while it observes.
    Analysis(AnalysisView),
    /// The tutor's verdict on a `?` or `??` (#90).
    Tutor(TutorView),
    NewGame(NewGameView),
    Setup(SetupView),
    /// A game a power cut interrupted, offered when the board is switched on again.
    Interrupted(InterruptedView),
    /// The clock at rest, out of a game.
    Rest(RestView),
    /// The time zones, by region.
    TimeZones(TimeZoneView),
    /// The time set by hand.
    SetTime(SetTimeView),
    /// Settings › Your rating.
    Rating(RatingView),
    /// Settings › Voice commands › What to say.
    Sayings(SayingsView),
    /// Lend your voice: its entry, and the recorder's screens.
    Voice(Box<VoiceView>),
    /// Settings › Updates.
    Updates(UpdatesView),
    Game(GameView),
    EngineMove(EngineMoveView),
    FixBoard(FixView),
    /// The recorded games' lists.
    Games(GamesView),
    /// A recorded game, on the screen or on the board.
    /// Or a puzzle, or an opening's line.
    Replay(Box<ReplayView>),
    /// What puzzles to train, or what openings.
    Training(TrainingView),
}

/// One option of a choice (a segmented control).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub selected: bool,
    pub enabled: bool,
}

/// A button and what it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub label: String,
    pub command: Command,
}

impl Action {
    pub(crate) fn new(label: impl Into<String>, command: Command) -> Action {
        Action {
            label: label.into(),
            command,
        }
    }
}

/// A QR code: `size` × `size` modules, row by row, without the quiet zone around it.
#[derive(Clone, PartialEq, Eq)]
pub struct Qr {
    pub size: usize,
    pub dark: Vec<bool>,
}

/// The code drawn, a line a row.
impl std::fmt::Debug for Qr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let row = |row: &[bool]| -> String {
            row.iter()
                .map(|&dark| if dark { '#' } else { '.' })
                .collect()
        };
        f.debug_list()
            .entries(self.dark.chunks(self.size.max(1)).map(row))
            .finish()
    }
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

/// The view for the session's state at `now`; `opponent` is the engine's name.
pub fn view(session: &Session, ui: &Ui, opponent: &str, now: Duration) -> View {
    if let Some(view) = ui.sharing_view(session) {
        return View::Lichess(view);
    }
    if let Some(view) = ui.connection_view(session, now) {
        return View::Wifi(view);
    }
    let open = match ui.screen(session) {
        Screen::Phone(lights) => Some(View::PhoneApp(phone_view(ui.language(), session, lights))),
        Screen::Rest => Some(View::Rest(ui.rest_view(session, opponent))),
        Screen::Lichess(page) => Some(ui.lichess_screen(page)),
        Screen::Settings(page) => Some(ui.settings_screen(page, session)),
        Screen::Replay => Some(View::Replay(Box::new(ui.replay_view(session)))),
        Screen::Puzzles(room) => ui.puzzles_screen(room, session),
        Screen::Openings(study) => Some(ui.openings_screen(study, session)),
        Screen::Games(library) => Some(ui.games_screen(library, session)),
        Screen::NewGame(new_game) => Some(ui.new_game_screen(new_game)),
        Screen::Setup(setup) => Some(View::Setup(setup_view(ui.language(), session, setup))),
        Screen::Root => None,
    };
    open.unwrap_or_else(|| root_view(session, ui, opponent, now))
}

/// What is under every screen: Home, or what the game asks for.
fn root_view(session: &Session, ui: &Ui, opponent: &str, now: Duration) -> View {
    let lang = ui.language();
    if let Some(kept) = session.interrupted_offer() {
        return View::Interrupted(interrupted_view(lang, kept));
    }
    // A game ready whose board is wrong gets its corrections, at Home too.
    if let Some(corrections) = session.corrections() {
        return View::FixBoard(fix_view(lang, session, corrections));
    }
    if ui.at_home(session) {
        return match ui.home_page() {
            HomePage::SetUp => View::SetUp(ui.set_up_view(session, now)),
            HomePage::Tiles => View::Home(ui.home_view(session, now)),
        };
    }
    if let Some(verdict) = ui.tutor_view(session) {
        return View::Tutor(verdict);
    }
    if let Some(analysis) = ui.analysis_screen(session) {
        return View::Analysis(analysis);
    }
    let online = ui.online_game(session);
    let theirs = online.map(|game| opponent_name(lang, game));
    let opponent = theirs.as_deref().unwrap_or(opponent);
    match session.phase() {
        Phase::EngineMoveToPlay(m) => {
            let online = online.is_some();
            View::EngineMove(engine_move_view(
                lang,
                session,
                m,
                opponent,
                online,
                now,
                ui.another_reply(session),
            ))
        }
        _ => View::Game(game_view(lang, session, ui, opponent, now)),
    }
}
