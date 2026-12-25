//! The view of the session's state: which screen shows, and what it says.

use std::time::Duration;

use femtochess_core::commands::Mode;
use femtochess_core::preferences::Opponent;
use femtochess_core::session::{Phase, Session};
use femtochess_platform::Part;

use crate::game::{engine_move_view, fix_view, game_view, interrupted_view, watch_actions};
use crate::new_game::new_game_view;
use crate::online::LichessScreen;
use crate::phone::phone_view;
use crate::settings::{self, SettingsScreen};
use crate::setup::setup_view;
use crate::{
    AiView, AnalysisView, BooksView, ChallengeView, ClockView, Command, CustomView, EngineMoveView,
    FixView, GameView, GamesView, HomeView, InterruptedView, LichessView, LobbyView, NewGameView,
    PhoneView, RatingView, ReplayView, RestView, SeekingView, SetTimeView, SetUpView, SettingsView,
    SetupView, SoundView, TimeZoneView, TrainingView, TutorView, Ui, UpdatesView, VintageView,
    VoiceView, WifiView, analysis, books, cadence, home, text, vintage, wifi,
};

/// The screen to show.
#[derive(Clone, Debug, PartialEq)]
pub enum View {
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
#[expect(clippy::too_many_lines, reason = "to be split by #287")]
pub fn view(session: &Session, ui: &Ui, opponent: &str, now: Duration) -> View {
    let lang = ui.language();
    if let Some(lights) = &ui.phone {
        return View::PhoneApp(phone_view(lang, session, lights));
    }
    if ui.resting() {
        return View::Rest(ui.rest_view(session, opponent));
    }
    match ui.lichess_screen {
        Some(LichessScreen::Account) => {
            return View::Lichess(crate::online::lichess_view(lang, &ui.lichess));
        }
        Some(LichessScreen::Lobby) if ui.seeking || ui.starting => {
            return View::Seeking(ui.seeking_view());
        }
        Some(LichessScreen::Lobby) if !ui.challenges.is_empty() => {
            return View::Challenge(ui.challenge_view());
        }
        Some(LichessScreen::Lobby) => return View::Lobby(ui.lobby_view()),
        Some(LichessScreen::Ai) => return View::Ai(ui.ai_view()),
        None => {}
    }
    match ui.settings {
        Some(SettingsScreen::List) => {
            return View::Settings(settings::list_view(ui));
        }
        Some(SettingsScreen::Profiles) => return View::Settings(ui.profiles_view()),
        Some(SettingsScreen::Languages) => return View::Settings(settings::languages_view(lang)),
        Some(SettingsScreen::Tutor) => {
            return View::Settings(settings::tutor_view(lang, &ui.prefs));
        }
        Some(SettingsScreen::Rating) => return View::Rating(ui.rating_view()),
        Some(SettingsScreen::Voice) => return View::Voice(Box::new(ui.voice_view())),
        Some(SettingsScreen::DateTime) => return View::Settings(ui.date_time_view()),
        Some(SettingsScreen::TimeZones(region)) => {
            return View::TimeZones(ui.time_zone_view(region));
        }
        Some(SettingsScreen::SetTime) => {
            if let Some(set) = ui.set_time_view() {
                return View::SetTime(set);
            }
        }
        Some(SettingsScreen::Web) => {
            return View::Wifi(
                ui.web
                    .clone()
                    .unwrap_or_else(|| wifi::web_view(lang, None, None, false)),
            );
        }
        Some(SettingsScreen::Wifi) => return View::Wifi(wifi::wifi_view(lang, ui)),
        Some(SettingsScreen::Computers) => return View::Settings(ui.computers_view()),
        Some(SettingsScreen::Books(page)) => {
            return View::Books(books::books_view(lang, &ui.books, &ui.prefs, page));
        }
        Some(SettingsScreen::Voices) => {
            return View::Settings(settings::voices_view(lang, &ui.prefs, &ui.voices));
        }
        Some(SettingsScreen::Sound) => return View::Sound(settings::sound_view(lang, &ui.prefs)),
        Some(SettingsScreen::Updates) => return View::Updates(ui.updates_view(session)),
        None => {}
    }
    if session.replaying() {
        return View::Replay(Box::new(ui.replay_view(session)));
    }
    if let Some(view) = ui
        .puzzles_view(session)
        .or_else(|| ui.openings_view(session))
        .or_else(|| ui.games_view(session))
    {
        return view;
    }
    if let (Some(draft), Some(mode)) = (&ui.draft, ui.clock_mode) {
        if let Some(custom) = ui.custom_view() {
            return View::Custom(custom);
        }
        let custom = &ui.prefs.custom_times;
        return View::Clock(cadence::clock_view(lang, mode, draft.cadence, custom));
    }
    if let (Some(draft), Some(picker)) = (&ui.draft, &ui.vintage_picker) {
        return View::Vintage(vintage::picker_view(lang, picker, draft, &ui.vintages));
    }
    if let Some(draft) = &ui.draft {
        let mut view = new_game_view(
            lang,
            draft,
            &ui.offered(),
            &ui.vintages,
            &ui.vintage_modules,
        );
        // No way to Lichess without the network.
        if ui.missing(Part::Wifi).is_some() {
            view.online = String::new();
        }
        if draft.opponent == Opponent::HumanLike {
            view.player = ui.beside_maia(lang, draft);
        }
        return View::NewGame(view);
    }
    if let Some(setup) = &ui.setup {
        return View::Setup(setup_view(lang, session, setup));
    }
    if let Some(kept) = session.interrupted_offer() {
        return View::Interrupted(interrupted_view(lang, kept));
    }
    // No game in progress: Home, or the set-up screen over it; a game ready whose board is
    // wrong gets its corrections.
    if ui.at_home(session) && session.corrections().is_none() {
        if ui.set_up {
            return View::SetUp(ui.set_up_view(session, now));
        }
        return View::Home(ui.home_view(session, now));
    }
    if let Some(corrections) = session.corrections() {
        return View::FixBoard(fix_view(lang, session, corrections));
    }
    if let Some(verdict) = ui.tutor_view(session) {
        return View::Tutor(verdict);
    }
    if session.watching()
        && session.phase() == Phase::HumanToMove
        && (session.mode() == Mode::Analysis || ui.show_analysis)
    {
        let actions = if ui.show_analysis && session.mode() != Mode::Analysis {
            vec![Action::new(text::close(lang), Command::CloseAnalysis)]
        } else {
            let mut actions = watch_actions(lang, session.mode());
            // Gaia analysing is no game in progress: Home.
            if !ui.game_in_progress(session) {
                home::with_home(lang, &mut actions, session.game().ply_count() == 0);
            }
            actions
        };
        let position = session.game().current();
        let help = ui.current_help(session);
        // The tables on the card first, then Lichess's (6 and 7 pieces), then Gaia's search.
        let gaia = ui.current_analysis(session);
        let local_tables = gaia
            .and_then(|a| a.lines.first())
            .is_some_and(|l| matches!(l.score, Some(femtochess_engines::Score::Tablebase { .. })));
        let online_tables = help
            .and_then(|h| h.tablebase.as_ref())
            .and_then(|t| analysis::tablebase_analysis(position, t));
        let shown = if local_tables {
            gaia
        } else {
            online_tables.as_ref().or(gaia)
        };
        // What players do here: the card's opening tree, else Lichess's explorer or cloud.
        let rating = ui.player_rating().elo;
        let lichess = ui
            .current_tree(session)
            .and_then(|(moves, header)| {
                analysis::tree_section(lang, position, moves, header, rating)
            })
            .or_else(|| help.and_then(|h| analysis::lichess_section(lang, position, h, rating)));
        return View::Analysis(analysis::analysis_view(
            lang, position, shown, lichess, actions,
        ));
    }
    let online = ui.online_game(session);
    let opponent = online.map_or(opponent, |g| g.opponent());
    match session.phase() {
        Phase::EngineMoveToPlay(m) => View::EngineMove(engine_move_view(
            lang,
            session,
            m,
            opponent,
            online.is_some(),
            now,
        )),
        _ => View::Game(game_view(lang, session, ui, opponent, now)),
    }
}
