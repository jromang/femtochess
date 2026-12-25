//! What the screens show, computed from the play session.
//!
//! Front-ends (the touch GUI, the "Pico" front-end, the simulator) draw a [`View`] and send
//! [`Command`]s; they hold no game logic.

use std::time::Duration;

use femtochess_core::board::Orientation;
use femtochess_core::books::Books;
use femtochess_core::commands::Mode;
use femtochess_core::openings::Openings;
use femtochess_core::preferences::{
    AI_LEVELS, CADENCES, ColorChoice, ONLINE_TIMES, Opponent, Preferences, SoundLevel, Speak,
    TutorLevel, VINTAGE, vintage_levels,
};
use femtochess_core::session::{Effect, NOTE_DURATION, Session};
use femtochess_core::shakmaty::{
    Bitboard, Board, CastlingMode, Chess, Color, FromSetup, Move, PositionError, Setup, Square,
};
use femtochess_engines::Analysis;
use femtochess_lichess::board::{AiChallenge, ColorWish, Seek};
use femtochess_platform::{Capabilities, Part};

pub mod text;
pub mod tutor;

mod analysis;
mod board;
mod board_command;
mod books;
mod cadence;
mod card;
mod computers;
mod custom;
mod device;
mod gaia;
mod game;
mod games;
mod home;
mod more;
mod new_game;
mod online;
mod phone;
mod profiles;
mod puzzles;
mod rating;
mod repertoire;
#[cfg(feature = "samples")]
pub mod samples;
mod settings;
mod setup;
mod time;
mod training;
mod updates;
mod view;
mod vintage;
mod voice;
mod wifi;

pub use analysis::{AnalysisLine, AnalysisView, eval_text, white_share};
pub use board::{BoardView, CorrectionLine, Mark, PieceView, SquareView, figurine};
pub use books::BooksView;
pub use cadence::{ClockTile, ClockView};
pub use custom::CustomView;
pub use femtochess_core::zones::Region;
pub use femtochess_i18n::Language;
pub use femtochess_lichess::service::{
    Account, Event as LichessEvent, Failure, Request as OnlineRequest,
};
pub use femtochess_remote::service::{
    Computer, Event as ComputerEvent, NotPaired, Pairing as ComputerPairing,
    Request as ComputerRequest,
};
pub use femtochess_update::{
    Available, Failure as UpdateFailure, Request as UpdateRequest, State as UpdateState,
};
pub use femtochess_wifi::service::{Request as WifiRequest, State as WifiState};
pub use gaia::SharedTree;
pub use game::{
    EngineMoveView, FixView, GameView, InterruptedView, MORE, MenuIcon, MenuRow, PlayerLine,
    format_clock,
};
pub use games::{Entry, GamesNews, GamesRequest, GamesTab, GamesView, ReplayView, Tone};
pub use home::{HomeTile, HomeView, SetUpView};
pub use new_game::NewGameView;
pub use online::{AiView, ChallengeView, LichessView, LobbyView, OnlineTags, SeekingView, Tile};
pub use phone::PhoneView;
pub use profiles::{MAX_PROFILES, PlayingProfile};
pub use puzzles::SharedPuzzles;
pub use rating::{PlayerRating, RatingSource, RatingView, Told, WhoView, lichess_pool};
pub use repertoire::{Opened, RepertoireNews, RepertoireRequest, RepertoireTab};
pub use settings::{CardVoice, SettingsRow, SettingsView, SoundView};
pub use setup::SetupView;
pub use time::{Light, RestView, SetTimeView, StatusBar, TimeField, TimeZoneView};
pub use training::{TrainingChoice, TrainingView};
pub use tutor::TutorView;
pub use updates::{UpdateRow, UpdatesView, installing_view};
pub use view::{Action, Choice, Qr, View, view};
pub use vintage::{
    RowSide, VintageItem, VintageModule, VintageRow, VintageScreen, VintageTab, VintageView,
};
pub use voice::{HeardLine, HeardMark, VoiceTouch, VoiceView};
pub use wifi::WifiView;

use home::HomeAt;
use online::{LichessScreen, OnlineGame};
use settings::SettingsScreen;
use setup::{CASTLING, SetupDraft};

/// What the player asks for from the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Undo,
    /// Takes up the game a power cut interrupted, whatever the board shows.
    ResumeInterrupted,
    /// Leaves the game a power cut interrupted.
    ForgetInterrupted,
    /// Opens the New game screen with the last choices.
    OpenNewGame,
    /// Leaves the New game screen without starting.
    CloseNewGame,
    Opponent(Opponent),
    Weaker,
    Stronger,
    /// An Elo picked on the slider (rounded to 50).
    SetElo(u32),
    /// The vintage machines' picker, from New game's machine card.
    OpenVintagePicker,
    /// Back in the picker: from a program's versions, from a maker's programs, else to New game.
    CloseVintagePicker,
    VintageTab(VintageTab),
    /// The picker's Strength tab: the machines near an Elo a step weaker or stronger.
    VintageWeaker,
    VintageStronger,
    /// Cycle through installed cartridges for the selected machine, including the empty slot.
    NextVintageModule,
    /// The vintage opponent: a program of [`femtochess_core::vintage::PROGRAMS`], by its place.
    PickVintage(usize),
    /// A program's versions on the card: its family's parent, by its place in `PROGRAMS`.
    OpenVintageVersions(usize),
    /// A maker's programs: the maker's place in the picker's Maker tab.
    OpenVintageMaker(usize),
    /// Stars a program of `PROGRAMS`, or takes its star away: the Recent tab keeps the starred.
    ToggleFavourite(usize),
    Color(ColorChoice),
    /// The clock screen, from the New game screen.
    OpenClock,
    CloseClock,
    /// A mode of the clock screen: game, tournament, per move, depth, nodes.
    ClockMode(usize),
    /// A value of the clock screen's mode.
    PickClock(usize),
    /// The player's own time control of the mode shown.
    OpenCustom,
    CloseCustom,
    /// The field that − and + change.
    CustomField(usize),
    /// A time a move on average, or never overrun.
    CustomAverage(bool),
    CustomDown,
    CustomUp,
    /// Kept, and chosen for the new game.
    UseCustom,
    /// Maia takes a human's time, or answers at once.
    ToggleHumanTime,
    /// The vintage machines' next speed: live, real time, as fast as possible.
    NextVintageSpeed,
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
    /// Opens Lichess: the lobby, or (signed out) a sign-in at once.
    OpenLichess,
    /// Back from a Lichess screen.
    CloseLichess,
    /// The account's screen, from the lobby.
    OpenLichessAccount,
    /// The account screen's button: sign out, or sign in again.
    LichessAction,
    /// A quick pairing of the lobby, by its number.
    Seek(usize),
    CancelSeek,
    /// Casual or rated games.
    ToggleRated,
    OpenAi,
    AiLevel(u8),
    AiColor(ColorChoice),
    NextAiTime,
    StartAi,
    /// An online game: offer or accept a draw.
    OfferDraw,
    /// An online game: the first tap asks to confirm, the second resigns.
    Resign,
    /// An online game, before both sides moved.
    Abort,
    /// An online game: the opponent has been gone long enough.
    ClaimVictory,
    /// The challenge on screen.
    AcceptChallenge,
    DeclineChallenge,
    /// The settings, from the New game screen.
    OpenSettings,
    OpenProfiles,
    PickProfile(usize),
    SaveProfile,
    /// Back from a settings screen.
    CloseSettings,
    /// The languages of the screens.
    OpenLanguages,
    /// The screens' language; the voice follows it.
    SetLanguage(Language),
    OpenSoundSettings,
    SetSound(SoundLevel),
    /// The card's voices of the screens' language.
    OpenVoices,
    /// The voice: the language's voice at this place on its page, or none.
    SetVoice(Option<usize>),
    SetSpeak(Speak),
    /// The opening book screen, on the chosen book's page.
    OpenBooks,
    BooksPage(usize),
    /// A book of the page shown.
    PickBook(usize),
    /// The Wi-Fi screen.
    OpenWifi,
    OpenWeb,
    ToggleWeb,
    WebLevel(u8, &'static str),
    /// The computers of the network, for their engines.
    OpenComputers,
    /// Their engine: none, the board's own; else the computer found in that place, paired with
    /// first if need be.
    UseComputer(Option<usize>),
    CancelPairing,
    FindComputers,
    /// Open the board's own network for a phone.
    WifiSetup,
    WifiCancel,
    /// Forget the network the board is on.
    WifiForget,
    /// Says a sample move with the voice chosen.
    TryVoice,
    /// Gaia's move for the player, on their turn.
    Hint,
    /// The opponent plays at once, with what it found so far.
    MoveNow,
    /// The game's other actions, in a menu.
    OpenMore,
    CloseMore,
    /// The opponent takes the player's side, and plays.
    SwitchSides,
    /// The player takes their side back, the opponent's move not being on the board yet.
    SwitchBack,
    /// Against the engine, or Gaia watching.
    SetMode(Mode),
    /// The settings' row: the next mode.
    NextMode,
    /// The player's rating, from the settings.
    OpenRating,
    /// Set by hand, or automatic: their Lichess rating, else by their games.
    RatingByHand(bool),
    RatingDown,
    RatingUp,
    /// Maia's level follows the player's rating, or is as set.
    MaiaFollows(bool),
    /// Forgets the estimate; asked for twice.
    StartRatingOver,
    /// Someone else plays, whose games do not count; or the player again.
    ToggleGuest,
    /// The game just over: who played it is asked.
    AskWho,
    CloseWho,
    /// It was a guest, or the player.
    WhoPlayed(bool),
    /// Observing: Gaia's analysis, on request.
    ShowAnalysis,
    CloseAnalysis,
    /// Settings › Date and time.
    OpenDateTime,
    /// The time zones, on the chosen zone's region.
    OpenTimeZones,
    TimeZoneRegion(Region),
    /// The zone of `femtochess_core::zones::ZONES` at this place.
    PickTimeZone(usize),
    NextTimeFormat,
    NextClockAtRest,
    NextScreenOff,
    ToggleTimeInBar,
    /// Sets the time by hand: from Date and time, or from the clock at rest.
    OpenSetTime,
    /// The field of the time set by hand that − and + change.
    TimeField(TimeField),
    TimeDown,
    TimeUp,
    /// The time set by hand, kept.
    SaveTime,
    /// A touch on the clock at rest: it only wakes the screen.
    Wake,
    /// Back to Home (#176): from the set-up screen, from a game no longer in progress (none
    /// played yet, or over), from Gaia's analysis.
    Home,
    /// Home's "or set up the pieces": the set-up screen.
    SetUpPieces,
    /// Home's Analyse: Gaia watches the board's position, for once: the mode goes back to the
    /// preferences' on Home (the board's white queen on c5 and the settings' Mode row choose the
    /// analysis mode for good).
    Analyse,
    /// Settings › Tutor: its levels.
    OpenTutor,
    SetTutor(TutorLevel),
    /// The tutor's screen: the move stays as it is (its Take back is [`Command::Undo`]).
    KeepMove,
    /// Settings › Updates (#58).
    OpenUpdates,
    /// Settings › Lend your voice (#104); its blue button restarts the board in the recorder,
    /// whose touches are the others.
    OpenVoiceRecorder,
    Voice(VoiceTouch),
    /// Looks for a release, now.
    CheckUpdates,
    /// An item a release offers, by its place among them: taken, or left.
    ToggleOffer(usize),
    /// Downloads what the release brings, with the items taken.
    DownloadUpdate,
    CancelUpdate,
    /// Downloaded: the board restarts to install the firmware, or to use the card's new files.
    RestartToUpdate,
    /// The recorded games of the card (#91).
    OpenGames,
    /// Back, from any of their screens; from the board to the screen.
    CloseGames,
    GamesTab(GamesTab),
    /// The next rows of the list.
    MoreGames,
    /// A row of the list, by its place.
    PickGame(usize),
    /// The previous move of the game on the screen, and the next one.
    StepBack,
    StepForward,
    /// The game on the screen replayed on the board, from the position shown.
    ReplayOnBoard,
    /// Gaia analyses the position shown.
    AnalyseFromHere,
    /// The player goes on with the game replayed on the board, against their opponent.
    TakeOver,
    /// The puzzles (#100).
    OpenPuzzles,
    /// Back, from any of their screens.
    ClosePuzzles,
    OpenThemes,
    /// A theme, by its place in the card's; none for all.
    PickTheme(Option<usize>),
    /// Easier, the player's level, harder.
    PuzzleLevel(usize),
    /// Few pieces on the board only.
    PuzzleFew(bool),
    /// The first puzzle, the next one, or another in its place.
    NextPuzzle,
    PuzzleHint,
    PuzzleSolution,
    AnalysePuzzle,
    /// The openings (#101).
    OpenOpenings,
    /// Back, from any of their screens.
    CloseOpenings,
    /// The list of repertoires.
    ChooseRepertoire,
    RepertoireTab(RepertoireTab),
    /// A row of the list, by its place in the card's.
    PickRepertoire(usize),
    /// The side the player trains.
    OpeningSide(Color),
    /// The player's moves are shown, not asked for.
    OpeningShown(bool),
    /// The first line, or the next one.
    NextLine,
    OpeningHint,
    /// The move to find, shown.
    OpeningMove,
    /// The game goes on from the line's end, against the player's opponent.
    PlayOn,
}

/// What a command changed, beyond the session's effects.
#[derive(Debug, Default)]
pub struct Applied {
    pub effects: Vec<Effect>,
    /// The preferences changed: save them and apply them (engine level, sounds).
    pub preferences_changed: bool,
    /// For the network side.
    pub online: Vec<OnlineRequest>,
    /// For the Wi-Fi.
    pub wifi: Vec<WifiRequest>,
    /// For the computers of the network.
    pub computers: Vec<ComputerRequest>,
    /// Say a sample move with the voice.
    pub try_voice: bool,
    /// The board asked to be switched off or restarted.
    pub power: Option<Power>,
    /// The next start is the voice recorder's (with `power`: a restart).
    pub voice_recorder: bool,
    /// The time set by hand, for the wall clock: seconds since 1970, UTC.
    pub set_clock: Option<u64>,
    /// For the updates' service.
    pub update: Vec<UpdateRequest>,
    /// The player said yes to the firmware downloaded: install it, then restart.
    pub install: bool,
    /// For the card: its answer goes to [`Ui::on_games`].
    pub games: Option<GamesRequest>,
    /// The player's progress in the puzzles changed: keep it ([`Ui::puzzle_progress`]).
    pub puzzles_changed: bool,
    /// For the card: its answer goes to [`Ui::on_repertoire`].
    pub repertoire: Option<RepertoireRequest>,
    /// The player's progress in their openings changed: keep it ([`Ui::repertoires`]).
    pub repertoires_changed: bool,
    /// The player's rating by their games changed: keep it ([`Ui::estimate`]).
    pub estimate_changed: bool,
    /// Who played the game over changed: save it again.
    pub save_again: bool,
}

/// What the set-up screen says of the link to the e-board (the host's news of it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LinkStatus {
    /// Nothing to say.
    #[default]
    Quiet,
    /// Waiting for a board on the device's USB-A port, and over Bluetooth if it has it.
    WaitingOnDevice { bluetooth: bool },
    /// Waiting for a board on a serial port of the PC: its path (the simulator).
    WaitingOn(String),
    /// A board answered: its name, as it gives it.
    Connected(String),
    /// The link was lost, and why.
    Lost(femtochess_core::reader::Lost),
}

/// The language of the screens that `prefs` choose (English for a code the device does not
/// know).
pub fn language_of(prefs: &Preferences) -> Language {
    Language::from_code(&prefs.language).unwrap_or_default()
}

/// What the board asks of its power.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Off,
    Restart,
}

/// The screens' own state: the player's preferences and the New game screen while it is open.
#[derive(Clone, Debug)]
pub struct Ui {
    prefs: Preferences,
    draft: Option<Preferences>,
    profiles: Vec<PlayingProfile>,
    profile_error: bool,
    setup: Option<SetupDraft>,
    /// A phone app uses the board: the squares it asks to light.
    phone: Option<Vec<Square>>,
    openings: Openings,
    lichess: Account,
    lichess_screen: Option<LichessScreen>,
    /// A seek is open.
    seeking: bool,
    /// A game against the AI was asked for.
    starting: bool,
    /// What is sought: "15+10 · Casual".
    seek_label: String,
    /// The last thing that went wrong with Lichess.
    problem: Option<Failure>,
    /// The game followed on Lichess.
    online: Option<OnlineGame>,
    /// Resign was tapped once.
    confirm_resign: bool,
    /// The AI game's clock, among the quick pairings' ones.
    ai_time: usize,
    /// Challenges sent to the account, oldest first.
    challenges: Vec<femtochess_lichess::board::Challenge>,
    /// The game's connection dropped; reconnecting.
    connection_lost: bool,
    settings: Option<SettingsScreen>,
    /// The clock screen is open, on this mode.
    clock_mode: Option<usize>,
    /// The player's own time control being set, over the clock screen.
    custom: Option<custom::Custom>,
    /// The voices on the card, by their packs' names.
    voices: Vec<CardVoice>,
    /// The engines' opening books on the card.
    books: Books,
    /// The historical programs offered (names of [`VINTAGE`]).
    vintages: Vec<String>,
    vintage_modules: Vec<VintageModule>,
    /// The vintage machines' picker is open, over the New game screen.
    vintage_picker: Option<vintage::Picker>,
    /// Short news of the screens' own (a book chosen on the board, a release found), and until
    /// when.
    notice: Option<(String, Duration)>,
    /// Where the board stands with Wi-Fi.
    ethernet: Option<std::net::Ipv4Addr>,
    has_radio: bool,
    wifi: WifiState,
    web: Option<WifiView>,
    available: Vec<Opponent>,
    rng: u64,
    /// Gaia's latest news, with the id of its analysis.
    analysis: Option<(u64, Analysis)>,
    /// The hint, with the id it was asked with, and its move.
    hint: Option<(u64, String, Move)>,
    /// Observing: the analysis asked for is on screen.
    show_analysis: bool,
    /// Lichess's help to the analysis, with the id of the position it is for.
    lichess_help: Option<(u64, femtochess_lichess::analysis::Help)>,
    /// The signed-in account's ratings, by pool.
    lichess_ratings: femtochess_lichess::Ratings,
    /// The card's opening tree, and what it holds.
    tree: Option<(SharedTree, femtochess_otree::Header)>,
    /// The computers of the network heard last.
    computers: Vec<Computer>,
    /// A pairing under way: the computer, and its code once known.
    pairing: Option<(String, Option<String>)>,
    /// Why the last pairing failed.
    pairing_problem: Option<NotPaired>,
    /// What the tree knows of the position analysed, with the analysis' id.
    tree_moves: Option<(u64, Vec<femtochess_otree::TreeMove>)>,
    /// What the device has: what needs a part it lacks is greyed or hidden.
    capabilities: Capabilities,
    /// The wall clock's time, the time set by hand, and the clock at rest.
    time: time::TimeState,
    /// Home is the root (#176), over the session's game as it was then; none: the game is.
    home: Option<HomeAt>,
    /// The set-up screen is open over Home.
    set_up: bool,
    /// The board has been read once: its first reading leaves Home where it is.
    board_read: bool,
    /// Gaia analyses for Home's Analyse: the preferences keep their mode, which the session
    /// takes again on Home.
    analysing_once: bool,
    /// The tutor's verdicts on the game's moves, and its screen.
    tutor: tutor::Tutor,
    /// Maia's weights are there: the human-like opponent is Maia (the provisional engine
    /// otherwise).
    maia: bool,
    /// The firmware's version and its updates.
    updates: updates::Updates,
    /// The recorded games' screens, while they are open.
    games: Option<games::Library>,
    /// The card's puzzles, the player's progress, and their screens while they are open.
    puzzles: Option<SharedPuzzles>,
    progress: Option<femtochess_core::puzzle::Progress>,
    room: Option<puzzles::Room>,
    /// The player's progress in their openings, and their screens while they are open.
    repertoires: femtochess_core::repertoire::Progress,
    study: Option<repertoire::Study>,
    /// The game's menu is open, over the game as it is then.
    more: Option<HomeAt>,
    /// The player's rating by their games, and the last game over.
    estimate: femtochess_core::estimate::Estimate,
    over: Option<rating::Over>,
    /// Someone else plays.
    guest: bool,
    /// "Start over" was tapped once.
    sure: bool,
    /// The last game whose Maia took the player's level.
    followed: Option<u64>,
}

impl Ui {
    /// `available`: the opponents this board can offer now.
    pub fn new(prefs: Preferences, available: Vec<Opponent>, seed: u64) -> Ui {
        Ui {
            prefs,
            draft: None,
            profiles: Vec::new(),
            profile_error: false,
            setup: None,
            phone: None,
            openings: Openings::default(),
            lichess: Account::default(),
            lichess_screen: None,
            seeking: false,
            starting: false,
            seek_label: String::new(),
            problem: None,
            online: None,
            confirm_resign: false,
            ai_time: 2,
            challenges: Vec::new(),
            connection_lost: false,
            settings: None,
            clock_mode: None,
            custom: None,
            voices: Vec::new(),
            books: Books::default(),
            vintages: VINTAGE[..2]
                .iter()
                .map(std::string::ToString::to_string)
                .collect(),
            vintage_modules: Vec::new(),
            vintage_picker: None,
            notice: None,
            ethernet: None,
            has_radio: true,
            wifi: WifiState::default(),
            web: None,
            available,
            rng: seed | 1,
            analysis: None,
            hint: None,
            show_analysis: false,
            lichess_help: None,
            lichess_ratings: femtochess_lichess::Ratings::default(),
            tree: None,
            tree_moves: None,
            computers: Vec::new(),
            pairing: None,
            pairing_problem: None,
            capabilities: device::everything(),
            time: time::TimeState::default(),
            // At start, before any game.
            home: Some(HomeAt::default()),
            set_up: false,
            board_read: false,
            analysing_once: false,
            tutor: tutor::Tutor::default(),
            maia: true,
            updates: updates::Updates::default(),
            games: None,
            puzzles: None,
            progress: None,
            room: None,
            repertoires: femtochess_core::repertoire::Progress::default(),
            study: None,
            more: None,
            estimate: femtochess_core::estimate::Estimate::default(),
            over: None,
            guest: false,
            sure: false,
            followed: None,
        }
    }

    /// The language of the screens, from the preferences (English for a code the device does
    /// not know).
    pub fn language(&self) -> Language {
        language_of(&self.prefs)
    }

    /// Why what needs `part` cannot be done on this device: none when it can.
    pub(crate) fn missing(&self, part: Part) -> Option<String> {
        device::missing(self.language(), &self.capabilities, part)
    }

    pub fn show_web_game(&mut self) {
        self.setup = None;
        self.home = None;
        self.settings = None;
        self.games = None;
        self.draft = None;
        self.set_up = false;
    }

    /// The latest notice, while it is fresh.
    pub fn notice(&self, now: Duration) -> Option<&str> {
        self.notice
            .as_ref()
            .filter(|(_, until)| now < *until)
            .map(|(text, _)| text.as_str())
    }

    /// Progress and game preferences may only change between activities.
    pub fn can_restore(&self, session: &Session) -> bool {
        !self.game_in_progress(session)
            && self.update_idle()
            && !self.phone_mode()
            && self.draft.is_none()
            && self.room.is_none()
            && self.study.is_none()
            && self.setup.is_none()
            && self.custom.is_none()
    }

    pub fn restore_preferences(&mut self, prefs: Preferences) {
        self.prefs = prefs;
    }

    pub fn restore_puzzles(&mut self, progress: femtochess_core::puzzle::Progress) {
        if self.puzzles.is_some() {
            self.progress = Some(progress);
        }
    }

    pub fn restore_openings(&mut self, progress: femtochess_core::repertoire::Progress) {
        self.repertoires = progress;
    }

    pub fn restore_rating(&mut self, rating: femtochess_core::estimate::Estimate) {
        self.estimate = rating;
    }

    pub fn preferences(&self) -> &Preferences {
        &self.prefs
    }

    /// Applies a command to the screens and the session; one that needs a part the device lacks
    /// does nothing (its entry is greyed).
    #[expect(clippy::too_many_lines, reason = "to be split by #287")]
    pub fn apply(&mut self, session: &mut Session, command: Command, now: Duration) -> Applied {
        let lang = self.language();
        let mut applied = Applied::default();
        if device::needs(command).is_some_and(|part| self.missing(part).is_some()) {
            return applied;
        }
        // Any command closes the game's menu.
        self.more = None;
        self.ask_who(false);
        let sure = std::mem::take(&mut self.sure);
        let own = self.own_rating().map(|own| own.0);
        let confirming_resign = std::mem::take(&mut self.confirm_resign);
        let offered = self.offered();
        let (moves_now, switches_sides) = (self.moves_now(), self.switches_sides());
        match (command, self.draft.as_mut()) {
            (Command::Undo | Command::SwitchBack, _) if session.can_switch_back() => {
                applied.effects = session.switch_back(now);
            }
            (Command::Undo, _) => applied.effects = session.undo(now),
            (Command::OpenMore, _) => self.more = Some(HomeAt::of(session)),
            (Command::MoveNow, _) if moves_now => applied.effects = session.move_now(),
            (Command::SwitchSides, _) if switches_sides => {
                applied.effects = session.switch_sides(now);
                self.home = None;
            }
            (Command::ResumeInterrupted, _) => {
                applied.effects = session.resume_interrupted(now);
                self.home = None;
            }
            // Home, after the offer.
            (Command::ForgetInterrupted, _) if session.interrupted_offer().is_some() => {
                applied.effects = session.forget_interrupted(now);
                self.enter_home(session);
            }
            (Command::OpenNewGame, _) => {
                let mut draft = self.prefs.clone();
                draft.opponent = self.plays();
                draft.elo = self.next_level();
                // Home's Play: a game against the opponent, not one that Gaia watches.
                if self.at_home(session) && draft.mode.watching() {
                    draft.mode = Mode::Normal;
                }
                self.draft = Some(draft);
                // On its own screen, whatever was open over it before.
                self.clock_mode = None;
                self.custom = None;
                self.vintage_picker = None;
            }
            (Command::CloseNewGame, _) => {
                self.draft = None;
                self.clock_mode = None;
                self.custom = None;
                self.vintage_picker = None;
            }
            (Command::Opponent(o), Some(d)) if offered.contains(&o) => d.opponent = o,
            (Command::NextVintageModule, Some(d)) if d.opponent == Opponent::Vintage => {
                let mut options = self.vintage_modules.iter().filter(|m| m.host == d.vintage);
                let mut after = options.clone();
                let next = if after.any(|m| m.selected(&d.vintage_module)) {
                    after.next()
                } else {
                    options.next()
                };
                d.vintage_module = next.map_or("none", |m| m.set).into();
            }
            // The vintage opponent's level, else Maia's Elo.
            (Command::WebLevel(level, module), Some(d))
                if level > 0 && usize::from(level) <= vintage_levels(&d.vintage).len().max(1) =>
            {
                d.vintage_module = module.to_string();
                d.vintage_level = level;
            }
            (Command::Weaker, Some(d)) if d.opponent == Opponent::Vintage => {
                d.vintage_level = d.vintage_level.saturating_sub(1).max(1);
            }
            (Command::Stronger, Some(d)) if d.opponent == Opponent::Vintage => {
                let count = vintage_levels(&d.vintage).len() as u8;
                d.vintage_level = (d.vintage_level + 1).min(count.max(1));
            }
            // Gaia plays at full strength: nothing to change.
            (Command::Weaker | Command::Stronger, Some(d)) if d.opponent == Opponent::Strong => {}
            (Command::Weaker, Some(d)) => rating::step(d, own, false),
            (Command::Stronger, Some(d)) => rating::step(d, own, true),
            (Command::SetElo(elo), Some(d)) => rating::slide(d, own, elo),
            (Command::Color(c), Some(d)) => d.color = c,
            (Command::OpenVintagePicker, Some(d)) if d.opponent == Opponent::Vintage => {
                self.vintage_picker = Some(vintage::Picker::open(d, &self.vintages));
            }
            (Command::CloseVintagePicker, _) => {
                if let Some(picker) = self.vintage_picker.as_mut()
                    && !picker.back()
                {
                    self.vintage_picker = None;
                }
            }
            (Command::VintageTab(tab), Some(d)) => {
                if let Some(picker) = self.vintage_picker.as_mut() {
                    picker.tab(tab, d, &self.vintages);
                }
            }
            (Command::VintageWeaker | Command::VintageStronger, _) => {
                if let Some(picker) = self.vintage_picker.as_mut() {
                    picker.step(command == Command::VintageStronger);
                }
            }
            (Command::OpenVintageMaker(maker), _) => {
                if let Some(picker) = self.vintage_picker.as_mut() {
                    picker.open_maker(maker);
                }
            }
            (Command::OpenVintageVersions(parent), _) => {
                if let Some(picker) = self.vintage_picker.as_mut() {
                    picker.open_versions(parent, &self.vintages);
                }
            }
            // Those without their ROM too: New game says how to add it.
            (Command::PickVintage(i), Some(d)) if self.vintage_picker.is_some() => {
                let recent = self.prefs.vintage_recent.clone();
                if vintage::choose(d, &mut self.prefs, i, &self.vintages) {
                    self.vintage_picker = None;
                }
                applied.preferences_changed = self.prefs.vintage_recent != recent;
            }
            // Kept at once, whether the game starts or not.
            (Command::ToggleFavourite(i), draft) => {
                if let Some(program) = femtochess_core::vintage::PROGRAMS.get(i) {
                    self.prefs.toggle_favourite(program.set);
                    if let Some(d) = draft {
                        d.vintage_favourites
                            .clone_from(&self.prefs.vintage_favourites);
                    }
                    applied.preferences_changed = true;
                }
            }
            (Command::OpenClock, Some(d)) => {
                self.clock_mode = Some(d.cadence.mode());
                self.custom = None;
            }
            (Command::CloseClock, _) => self.clock_mode = None,
            (Command::ClockMode(mode), Some(_)) if mode < CADENCES.len() => {
                self.clock_mode = Some(mode);
            }
            (Command::OpenCustom, _) => self.open_custom(),
            (Command::CloseCustom, _) => self.custom = None,
            (
                Command::CustomField(_)
                | Command::CustomAverage(_)
                | Command::CustomDown
                | Command::CustomUp,
                _,
            ) => {
                if let Some(custom) = self.custom.as_mut() {
                    match command {
                        Command::CustomField(field) => custom.pick(field),
                        Command::CustomAverage(average) => custom.average(average),
                        _ => custom.step(command == Command::CustomUp),
                    }
                }
            }
            (Command::UseCustom, _) => applied.preferences_changed = self.use_custom(),
            (Command::PickClock(i), Some(d)) => {
                if let Some(&cadence) = self
                    .clock_mode
                    .and_then(|mode| CADENCES.get(mode))
                    .and_then(|values| values.get(i))
                {
                    d.cadence = cadence;
                    self.clock_mode = None;
                }
            }
            (Command::Hint, _) => {
                if self.offers(Opponent::Strong) {
                    applied.effects = session.hint();
                }
            }
            (Command::SetMode(mode), _) => {
                let (notice, effects) = self.choose_mode(session, mode, now);
                self.notice = Some((notice, now + NOTE_DURATION));
                applied.preferences_changed = true;
                applied.effects = effects;
            }
            (Command::NextMode, _) => {
                let modes = self.modes();
                let at = modes.iter().position(|&m| m == self.prefs.mode);
                let next = modes[at.map_or(0, |i| (i + 1) % modes.len())];
                let (_, effects) = self.choose_mode(session, next, now);
                applied.preferences_changed = true;
                applied.effects = effects;
            }
            (
                Command::OpenRating
                | Command::RatingByHand(_)
                | Command::RatingDown
                | Command::RatingUp
                | Command::MaiaFollows(_)
                | Command::StartRatingOver,
                _,
            ) => {
                (applied.preferences_changed, applied.estimate_changed) =
                    self.rating_command(command, sure);
            }
            (Command::ToggleGuest, _) => {
                self.guest = !self.guest;
                // Maia's opponent rating changes.
                applied.preferences_changed = true;
            }
            (Command::AskWho, _) => self.ask_who(true),
            (Command::WhoPlayed(guest), _) => {
                applied.estimate_changed = self.who_played(guest);
                applied.save_again = applied.estimate_changed;
            }
            (Command::ShowAnalysis, _) => self.show_analysis = session.watching(),
            (Command::CloseAnalysis, _) => self.show_analysis = false,
            (Command::ToggleHumanTime, _) => {
                self.prefs.human_time = !self.prefs.human_time;
                applied.preferences_changed = true;
            }
            (Command::NextVintageSpeed, _) => {
                self.prefs.vintage_speed = self.prefs.vintage_speed.next();
                applied.preferences_changed = true;
            }
            (Command::OpenSetup, _) => applied.effects = self.open_setup(session, now),
            (Command::CloseSetup, _) => {
                self.setup = None;
                applied.effects = session.resume(now);
                // Back on Home from the setup Analyse opened: the mode as it was.
                if self.at_home(session) {
                    let effects = self.end_analysing_once(session, now);
                    applied.effects.extend(effects);
                }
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
                    if !session.logical_board() {
                        setup.castling = [None; 4];
                    }
                    setup.error = None;
                }
            }
            (Command::OpenLichess, _) => {
                self.problem = None;
                match self.lichess {
                    Account::SignedIn { .. } => {
                        self.lichess_screen = Some(LichessScreen::Lobby);
                        applied.online.push(OnlineRequest::Listen(true));
                    }
                    Account::SignedOut | Account::Failed(_) => {
                        self.lichess_screen = Some(LichessScreen::Account);
                        applied.online.push(OnlineRequest::SignIn(lang));
                    }
                    Account::Checking | Account::Waiting { .. } => {
                        self.lichess_screen = Some(LichessScreen::Account);
                    }
                }
            }
            (Command::CloseLichess, _) => match self.lichess_screen {
                Some(LichessScreen::Ai) => self.lichess_screen = Some(LichessScreen::Lobby),
                Some(_) => {
                    if self.seeking {
                        applied.online.push(OnlineRequest::CancelSeek);
                        self.seeking = false;
                    }
                    if let Account::Waiting { .. } = self.lichess {
                        applied.online.push(OnlineRequest::CancelSignIn);
                    }
                    if self.online_in_progress(session).is_none() {
                        applied.online.push(OnlineRequest::Listen(false));
                    }
                    self.lichess_screen = None;
                }
                None => {}
            },
            (Command::OpenLichessAccount, _) => {
                self.lichess_screen = Some(LichessScreen::Account);
            }
            (Command::LichessAction, _) => match self.lichess {
                Account::SignedIn { .. } => applied.online.push(OnlineRequest::SignOut),
                Account::SignedOut | Account::Failed(_) => {
                    applied.online.push(OnlineRequest::SignIn(lang));
                }
                Account::Checking | Account::Waiting { .. } => {}
            },
            (Command::Seek(i), _) => {
                if let Some(&tc) = ONLINE_TIMES.get(i)
                    && self.signed_in()
                    && !self.seeking
                    && !self.starting
                    && self.online_in_progress(session).is_none()
                {
                    let rated = self.prefs.online_rated;
                    applied.online.push(OnlineRequest::Seek(Seek {
                        minutes: (tc.base.as_secs() / 60) as u32,
                        increment: tc.increment.as_secs() as u32,
                        rated,
                    }));
                    self.seeking = true;
                    self.problem = None;
                    self.seek_label = text::online_caption(lang, rated, tc);
                }
            }
            (Command::CancelSeek, _) => {
                if self.seeking {
                    applied.online.push(OnlineRequest::CancelSeek);
                }
                self.seeking = false;
            }
            (Command::ToggleRated, _) => {
                self.prefs.online_rated = !self.prefs.online_rated;
                applied.preferences_changed = true;
            }
            (Command::OpenAi, _) => self.lichess_screen = Some(LichessScreen::Ai),
            (Command::AiLevel(level), _) if AI_LEVELS.contains(&level) => {
                self.prefs.ai_level = level;
                applied.preferences_changed = true;
            }
            (Command::AiColor(color), _) => {
                self.prefs.color = color;
                applied.preferences_changed = true;
            }
            (Command::NextAiTime, _) => self.ai_time = (self.ai_time + 1) % ONLINE_TIMES.len(),
            (Command::StartAi, _) => {
                if self.signed_in() && !self.starting && self.online_in_progress(session).is_none()
                {
                    let tc = self.ai_time();
                    applied.online.push(OnlineRequest::ChallengeAi(AiChallenge {
                        level: self.prefs.ai_level,
                        minutes: (tc.base.as_secs() / 60) as u32,
                        increment: tc.increment.as_secs() as u32,
                        color: match self.prefs.color {
                            ColorChoice::White => ColorWish::White,
                            ColorChoice::Black => ColorWish::Black,
                            ColorChoice::Random => ColorWish::Random,
                        },
                    }));
                    self.starting = true;
                    self.problem = None;
                    self.seek_label = format!(
                        "{} · {}",
                        text::ai_name(lang, self.prefs.ai_level),
                        tc.label()
                    );
                    self.lichess_screen = Some(LichessScreen::Lobby);
                }
            }
            (Command::OfferDraw, _) => {
                if let Some(game) = self.online_in_progress(session) {
                    applied.online.push(OnlineRequest::Draw {
                        game: game.id.clone(),
                        accept: true,
                    });
                }
            }
            (Command::Resign, _) => {
                if let Some(game) = self.online_in_progress(session) {
                    if confirming_resign {
                        applied.online.push(OnlineRequest::Resign(game.id.clone()));
                    } else {
                        self.confirm_resign = true;
                    }
                }
            }
            (Command::Abort, _) => {
                if let Some(game) = self.online_in_progress(session) {
                    applied.online.push(OnlineRequest::Abort(game.id.clone()));
                }
            }
            (Command::ClaimVictory, _) => {
                if let Some(game) = self.online_in_progress(session) {
                    applied
                        .online
                        .push(OnlineRequest::ClaimVictory(game.id.clone()));
                }
            }
            (Command::AcceptChallenge, _) => {
                if !self.challenges.is_empty() && self.online_in_progress(session).is_none() {
                    let challenge = self.challenges.remove(0);
                    self.starting = true;
                    self.problem = None;
                    self.seek_label = format!(
                        "{} · {}",
                        challenge.challenger.name,
                        online::challenge_clock(&challenge)
                    );
                    applied
                        .online
                        .push(OnlineRequest::AcceptChallenge(challenge.id));
                }
            }
            (Command::OpenProfiles, _) if self.capabilities.card => {
                self.profile_error = false;
                self.settings = Some(SettingsScreen::Profiles);
            }
            (Command::PickProfile(i), _)
                if self.settings == Some(SettingsScreen::Profiles)
                    && !session.remote()
                    && self.phone.is_none() =>
            {
                if let Some(p) = self.profiles.get(i).cloned() {
                    self.preview_profile(&p);
                }
            }
            (Command::OpenSettings, _) => self.settings = Some(SettingsScreen::List),
            (Command::CloseSettings, _) => {
                if self.settings == Some(SettingsScreen::Wifi)
                    && matches!(self.wifi, WifiState::SettingUp(_))
                {
                    applied.wifi.push(WifiRequest::Cancel);
                }
                if self.settings == Some(SettingsScreen::Computers) && self.pairing.take().is_some()
                {
                    applied.computers.push(ComputerRequest::CancelPairing);
                }
                self.settings = match self.settings {
                    Some(
                        SettingsScreen::Languages
                        | SettingsScreen::Profiles
                        | SettingsScreen::Tutor
                        | SettingsScreen::Rating
                        | SettingsScreen::Voices
                        | SettingsScreen::Sound
                        | SettingsScreen::Books(_)
                        | SettingsScreen::Web
                        | SettingsScreen::Wifi
                        | SettingsScreen::Computers
                        | SettingsScreen::DateTime
                        | SettingsScreen::Voice
                        | SettingsScreen::Updates,
                    ) => Some(SettingsScreen::List),
                    Some(SettingsScreen::TimeZones(_)) => Some(SettingsScreen::DateTime),
                    // Where it was opened from.
                    Some(SettingsScreen::SetTime) => {
                        self.close_set_time();
                        self.settings
                    }
                    _ => None,
                }
            }
            (Command::OpenDateTime, _) => self.settings = Some(SettingsScreen::DateTime),
            (Command::OpenTimeZones, _) => {
                self.settings = Some(SettingsScreen::TimeZones(self.zone().region));
            }
            (Command::TimeZoneRegion(region), _) => {
                if let Some(SettingsScreen::TimeZones(_)) = self.settings {
                    self.settings = Some(SettingsScreen::TimeZones(region));
                }
            }
            (Command::PickTimeZone(i), _) => applied.preferences_changed = self.pick_zone(i),
            (Command::NextTimeFormat, _) => {
                self.prefs.time_format = self.prefs.time_format.next();
                applied.preferences_changed = true;
            }
            (Command::NextClockAtRest, _) => {
                self.prefs.next_clock_at_rest();
                applied.preferences_changed = true;
            }
            (Command::NextScreenOff, _) => {
                self.prefs.next_screen_off();
                applied.preferences_changed = true;
            }
            (Command::ToggleTimeInBar, _) => {
                self.prefs.time_in_bar = !self.prefs.time_in_bar;
                applied.preferences_changed = true;
            }
            (Command::OpenSetTime, _) => self.open_set_time(),
            (Command::TimeField(field), _) => self.time_field(field),
            (Command::TimeDown, _) => self.time_step(false),
            (Command::TimeUp, _) => self.time_step(true),
            (Command::SaveTime, _) => applied.set_clock = self.save_time(),
            // The host wakes the screen ([`Ui::activity`]): nothing else.
            (Command::Wake, _) => {}
            (Command::Home, _) => {
                applied.effects = self.end_analysing_once(session, now);
                if !self.game_in_progress(session) {
                    self.enter_home(session);
                }
            }
            (Command::SetUpPieces, _) => self.set_up = self.at_home(session),
            (Command::Analyse, _) => {
                if self.offers(Opponent::Strong) {
                    applied.effects = self.analyse(session, now);
                }
            }
            (Command::OpenWeb, _) => self.settings = Some(SettingsScreen::Web),
            (Command::OpenWifi, _) => self.settings = Some(SettingsScreen::Wifi),
            (Command::OpenComputers, _) => {
                self.settings = Some(SettingsScreen::Computers);
                self.pairing_problem = None;
                applied.computers.push(ComputerRequest::Find);
            }
            (Command::FindComputers, _) => applied.computers.push(ComputerRequest::Find),
            (Command::CancelPairing, _) => {
                self.pairing = None;
                applied.computers.push(ComputerRequest::CancelPairing);
            }
            (Command::UseComputer(None), _) => {
                self.prefs.computer = None;
                applied.preferences_changed = true;
            }
            (Command::UseComputer(Some(i)), _) if self.pairing.is_none() => {
                if let Some(c) = self.computers.get(i) {
                    if c.pairing == ComputerPairing::Paired {
                        self.prefs.computer = Some((c.id.clone(), c.name.clone()));
                        applied.preferences_changed = true;
                    } else {
                        self.pairing = Some((c.id.clone(), None));
                        self.pairing_problem = None;
                        applied.computers.push(ComputerRequest::Pair(c.id.clone()));
                    }
                }
            }
            (Command::WifiSetup, _) => applied.wifi.push(WifiRequest::Setup(lang)),
            (Command::WifiCancel, _) => applied.wifi.push(WifiRequest::Cancel),
            (Command::WifiForget, _) => {
                if let WifiState::Connected { ssid, .. } = &self.wifi {
                    applied.wifi.push(WifiRequest::Forget(ssid.clone()));
                }
            }
            (Command::OpenBooks, _) if !self.books.is_empty() => {
                self.settings = Some(SettingsScreen::Books(books::page_of(
                    &self.books,
                    &self.prefs,
                )));
            }
            (Command::BooksPage(page), _) if page < books::pages(&self.books) => {
                self.settings = Some(SettingsScreen::Books(page));
            }
            (Command::PickBook(i), _) => {
                if let Some(SettingsScreen::Books(page)) = self.settings
                    && let Some(book) = self.books.get(page * books::PER_PAGE + i)
                {
                    applied.preferences_changed =
                        self.prefs.book.as_deref() != Some(book.file.as_str());
                    self.prefs.book = Some(book.file.clone());
                    self.settings = Some(SettingsScreen::List);
                }
            }
            (Command::OpenLanguages, _) => self.settings = Some(SettingsScreen::Languages),
            (Command::SetLanguage(language), _) => {
                applied.preferences_changed = self.set_language(language);
                if self.settings == Some(SettingsScreen::Languages) {
                    self.settings = Some(SettingsScreen::List);
                }
            }
            (Command::OpenTutor, _) => self.settings = Some(SettingsScreen::Tutor),
            (Command::SetTutor(level), _) => {
                applied.preferences_changed = self.prefs.tutor != level;
                self.prefs.tutor = level;
                if self.settings == Some(SettingsScreen::Tutor) {
                    self.settings = Some(SettingsScreen::List);
                }
            }
            (Command::KeepMove, _) => self.keep_move(),
            (Command::OpenUpdates, _) => self.settings = Some(SettingsScreen::Updates),
            (Command::OpenVoiceRecorder, _) => {
                if self.voice_row().is_some_and(|row| row.enabled) {
                    self.settings = Some(SettingsScreen::Voice);
                }
            }
            (Command::Voice(touch), _) if self.settings == Some(SettingsScreen::Voice) => {
                match touch {
                    VoiceTouch::Back => self.settings = Some(SettingsScreen::List),
                    VoiceTouch::Main => {
                        applied.voice_recorder = true;
                        applied.power = Some(Power::Restart);
                    }
                    _ => {}
                }
            }
            (Command::CheckUpdates, _) => {
                if self.update_idle() && !self.game_in_progress(session) {
                    applied.update.push(UpdateRequest::Check);
                }
            }
            (Command::ToggleOffer(at), _) => self.toggle_offer(at),
            (Command::DownloadUpdate, _) => {
                if let Some(request) = self.download_update(session) {
                    applied.update.push(request);
                }
            }
            (Command::CancelUpdate, _) => {
                if matches!(self.updates.state, UpdateState::Downloading { .. }) {
                    applied.update.push(UpdateRequest::Cancel);
                }
            }
            (Command::RestartToUpdate, _) => {
                let ready = match self.updates.state {
                    _ if self.game_in_progress(session) => None,
                    UpdateState::Ready { firmware } => Some(firmware),
                    _ => None,
                };
                match ready {
                    Some(true) => {
                        self.updates.state = UpdateState::Installing;
                        applied.install = true;
                    }
                    Some(false) => {
                        applied.power = Some(Power::Restart);
                        self.notice = Some((text::restarting(lang), now + NOTE_DURATION));
                    }
                    None => {}
                }
            }
            (Command::OpenSoundSettings, _) => self.settings = Some(SettingsScreen::Sound),
            (Command::SetSound(level), _) => {
                applied.preferences_changed = self.prefs.sound != level;
                self.prefs.sound = level;
            }
            (Command::OpenVoices, _) => self.settings = Some(SettingsScreen::Voices),
            // A voice chosen says a move, to be heard; the page stays, for another.
            (Command::SetVoice(index), _) => {
                applied.preferences_changed =
                    settings::set_voice(&mut self.prefs, index, &self.voices);
                applied.try_voice = index.is_some() && self.prefs.voice.is_some();
            }
            (Command::SetSpeak(speak), _) => {
                applied.preferences_changed = self.prefs.speak != speak;
                self.prefs.speak = speak;
            }
            (Command::TryVoice, _) => applied.try_voice = self.prefs.voice.is_some(),
            (Command::DeclineChallenge, _) => {
                if !self.challenges.is_empty() {
                    let challenge = self.challenges.remove(0);
                    applied
                        .online
                        .push(OnlineRequest::DeclineChallenge(challenge.id));
                }
            }
            (
                Command::OpenGames
                | Command::CloseGames
                | Command::GamesTab(_)
                | Command::MoreGames
                | Command::PickGame(_)
                | Command::StepBack
                | Command::StepForward
                | Command::ReplayOnBoard
                | Command::AnalyseFromHere
                | Command::TakeOver,
                _,
            ) => (applied.effects, applied.games) = self.games_command(session, command, now),
            (
                Command::OpenPuzzles
                | Command::ClosePuzzles
                | Command::OpenThemes
                | Command::PickTheme(_)
                | Command::PuzzleLevel(_)
                | Command::PuzzleFew(_)
                | Command::NextPuzzle
                | Command::PuzzleHint
                | Command::PuzzleSolution
                | Command::AnalysePuzzle,
                _,
            ) => self.puzzle_command(session, command, now, &mut applied),
            (
                Command::OpenOpenings
                | Command::CloseOpenings
                | Command::ChooseRepertoire
                | Command::RepertoireTab(_)
                | Command::PickRepertoire(_)
                | Command::OpeningSide(_)
                | Command::OpeningShown(_)
                | Command::NextLine
                | Command::OpeningHint
                | Command::OpeningMove
                | Command::PlayOn,
                _,
            ) => self.opening_command(session, command, now, &mut applied),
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
                        self.home = None;
                        self.set_up = false;
                        applied.effects = session.new_game_from(position, orientation, now);
                    }
                    Err(e) => setup.error = Some(text::position_error(lang, e.kinds())),
                }
            }
            // Not without the program's ROM.
            (Command::Start, Some(d))
                if d.opponent == Opponent::Vintage && !self.vintages.contains(&d.vintage) => {}
            (Command::Start, Some(_)) => {
                self.vintage_picker = None;
                if let Some(mut draft) = self.draft.take() {
                    // The opponent the device cannot offer now stays chosen, the human-like one
                    // playing in its place.
                    if draft.opponent == self.plays() && !self.offers(self.prefs.opponent) {
                        draft.opponent = self.prefs.opponent;
                    }
                    if draft.opponent == Opponent::Vintage {
                        let vintage = draft.vintage.clone();
                        draft.chose_vintage(&vintage);
                    }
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
                    session.set_cadence(draft.game_cadence());
                    applied.preferences_changed = draft != self.prefs;
                    self.prefs = draft;
                    // The mode New game started with (from Home: a game against the opponent).
                    if session.mode() != self.prefs.mode {
                        self.show_analysis = false;
                        applied.effects = session.set_mode(self.prefs.mode, now);
                    }
                    self.analysing_once = false;
                    applied.effects.extend(session.new_game(human, now));
                    // Its level is the one New game showed.
                    self.followed = Some(session.game_id());
                    self.home = None;
                    self.set_up = false;
                }
            }
            _ => {}
        }
        applied
    }
}
