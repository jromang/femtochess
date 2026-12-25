//! What the screens show, computed from the play session.
//!
//! Front-ends (the touch GUI, the "Pico" front-end, the simulator) draw a [`View`] and send
//! [`Command`]s; they hold no game logic.

use std::time::Duration;

use femtochess_core::board::Orientation;
use femtochess_core::books::Books;
use femtochess_core::commands::{self, BoardCommand, Mode};
use femtochess_core::interrupted::Interrupted;
use femtochess_core::movedetect::Correction;
use femtochess_core::openings::{Opening, Openings};
use femtochess_core::preferences::{
    AI_LEVELS, ColorChoice, ELO_MAX, ELO_MIN, ONLINE_TIMES, Opponent, Preferences, SoundLevel,
    Speak, TutorLevel,
};
use femtochess_core::preferences::{CADENCES, VINTAGE, default_vintage_level, vintage_levels};
use femtochess_core::session::{Effect, NOTE_DURATION, Phase, Session};
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{
    Bitboard, Board, CastlingMode, Chess, Color, File, FromSetup, Move, Piece, Position,
    PositionError, Rank, Role, Setup, Square,
};
use femtochess_engines::Analysis;
use femtochess_lichess::board::{AiChallenge, ColorWish, Seek};
use femtochess_platform::{Capabilities, Part};

pub mod text;
pub use femtochess_i18n::Language;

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

pub use femtochess_lichess::service::{
    Account, Event as LichessEvent, Failure, Request as OnlineRequest,
};
pub use online::{AiView, ChallengeView, LobbyView, OnlineTags, SeekingView, Tile};

mod online;
use online::{LichessScreen, OnlineGame};

mod cadence;
pub use cadence::{ClockTile, ClockView};

mod custom;
pub use custom::CustomView;

mod books;
pub use books::BooksView;

mod wifi;
pub use femtochess_remote::service::{
    Computer, Event as ComputerEvent, NotPaired, Pairing as ComputerPairing,
    Request as ComputerRequest,
};
pub use femtochess_wifi::service::{Request as WifiRequest, State as WifiState};
pub use wifi::WifiView;

mod settings;
use settings::SettingsScreen;

mod device;

mod analysis;
pub use analysis::{AnalysisLine, AnalysisView, eval_text, white_share};
pub use settings::{CardVoice, SettingsRow, SettingsView, SoundView};

/// One compatible and verified cartridge for a vintage machine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VintageModule {
    pub host: &'static str,
    pub set: &'static str,
    pub name: &'static str,
    pub automatic: bool,
}

impl VintageModule {
    fn selected(&self, choice: &str) -> bool {
        choice == self.set || (choice == "auto" && self.automatic)
    }
}

mod profiles;
pub use profiles::{MAX_PROFILES, PlayingProfile};

mod vintage;
pub use vintage::{RowSide, VintageItem, VintageRow, VintageScreen, VintageTab, VintageView};

mod time;
pub use femtochess_core::zones::Region;
pub use time::{Light, RestView, SetTimeView, StatusBar, TimeField, TimeZoneView};

mod games;
pub use games::{Entry, GamesNews, GamesRequest, GamesTab, GamesView, ReplayView, Tone};

mod puzzles;
pub use puzzles::SharedPuzzles;

mod repertoire;
pub use repertoire::{Opened, RepertoireNews, RepertoireRequest, RepertoireTab};

mod training;
pub use training::{TrainingChoice, TrainingView};

mod more;
#[cfg(feature = "samples")]
pub mod samples;

mod rating;
pub use rating::{RatingView, Told, WhoView};

mod home;
use home::HomeAt;
pub use home::{HomeTile, HomeView};

pub mod tutor;
pub use tutor::TutorView;

mod updates;

mod voice;
pub use voice::{HeardLine, HeardMark, VoiceTouch, VoiceView};

pub use femtochess_update::{
    Available, Failure as UpdateFailure, Request as UpdateRequest, State as UpdateState,
};
pub use updates::{UpdateRow, UpdatesView, installing_view};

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

/// The card's opening tree, read a position at a time.
pub type SharedTree = std::sync::Arc<
    std::sync::Mutex<femtochess_otree::Tree<Box<dyn femtochess_platform::ReadSeek>>>,
>;

/// The player's rating: as they set it, from their Lichess account, by their games, else
/// Maia's level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerRating {
    pub elo: u32,
    pub source: RatingSource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RatingSource {
    /// Set in the settings.
    Set,
    /// The Lichess account's, in this pool.
    Lichess(String),
    /// By their games against Maia and the vintage machines; doubtful after a few.
    Games { provisional: bool },
    /// Unknown: Maia's level stands in.
    Maia,
}

/// Lichess's pool for a time control: from base + 40 × increment, as Lichess sorts its games;
/// per move, depth or nodes, rapid; a tournament control, classical.
pub fn lichess_pool(cadence: femtochess_core::clock::Cadence) -> &'static str {
    use femtochess_core::clock::Cadence;
    match cadence {
        Cadence::Game(tc) => match tc.base.as_secs() + 40 * tc.increment.as_secs() {
            0..180 => "bullet",
            180..480 => "blitz",
            480..1500 => "rapid",
            _ => "classical",
        },
        Cadence::Tournament { .. } => "classical",
        _ => "rapid",
    }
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

    /// What the device has (all until the host tells, then as the host says when it changes):
    /// what needs a part it lacks is greyed, with the reason, or hidden; the screens that need a
    /// part it no longer has close. The preferences are left as they are.
    pub fn set_capabilities(&mut self, capabilities: Capabilities) {
        self.capabilities = capabilities;
        if self.missing(Part::Wifi).is_some() {
            self.lichess_screen = None;
            self.seeking = false;
            self.starting = false;
            self.pairing = None;
            if matches!(
                self.settings,
                Some(SettingsScreen::Wifi | SettingsScreen::Web | SettingsScreen::Computers)
            ) {
                self.settings = Some(SettingsScreen::List);
            }
        }
        if self.missing(Part::AudioOut).is_some()
            && matches!(
                self.settings,
                Some(SettingsScreen::Sound | SettingsScreen::Voices)
            )
        {
            self.settings = Some(SettingsScreen::List);
        }
    }

    /// What the device has, as the screens show it.
    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    /// The language of the screens, from the preferences (English for a code the device does
    /// not know).
    pub fn language(&self) -> Language {
        language_of(&self.prefs)
    }

    /// Why what needs `part` cannot be done on this device: none when it can.
    fn missing(&self, part: Part) -> Option<String> {
        device::missing(self.language(), &self.capabilities, part)
    }

    /// The opening books on the card, as `books.ini` lists them.
    pub fn set_books(&mut self, books: Books) {
        self.books = books;
    }

    pub fn books(&self) -> &Books {
        &self.books
    }

    /// News from the Wi-Fi.
    pub fn on_wifi(&mut self, state: WifiState) {
        self.wifi = state;
    }

    pub fn on_ethernet(&mut self, ip: Option<std::net::Ipv4Addr>, has_radio: bool) {
        self.ethernet = ip;
        self.has_radio = has_radio;
    }

    pub fn online(&self) -> bool {
        self.ethernet.is_some() || matches!(self.wifi, WifiState::Connected { .. })
    }

    pub fn web_status(&mut self, url: Option<&str>, code: Option<&str>, error: bool) {
        if let Some(view) = &self.web
            && view.qr.is_none()
            && url == Some(view.text.as_str())
        {
            return;
        }
        self.web = Some(wifi::web_view(self.language(), url, code, error));
    }

    /// The network has an address but the local server failed to start.
    pub fn web_start_error(&mut self, ip: std::net::IpAddr, error: &std::io::Error) {
        let mut view = wifi::web_view(self.language(), None, None, true);
        view.text = error.to_string();
        view.detail = ip.to_string();
        self.web = Some(view);
    }

    pub fn show_web_game(&mut self) {
        self.setup = None;
        self.home = None;
        self.settings = None;
        self.games = None;
        self.draft = None;
        self.set_up = false;
    }

    pub fn installed_programs(&self) -> &[String] {
        &self.vintages
    }

    pub fn voice_index(&self) -> usize {
        settings::voices_in(&self.voices, self.language().code())
            .position(|v| Some(&v.pack) == self.prefs.voice.as_ref())
            .map_or(0, |i| i + 1)
    }
    pub fn update_summary(&self) -> String {
        updates::summary(self.language(), &self.updates)
    }

    pub fn voice_choices(&self) -> Vec<&str> {
        settings::voices_in(&self.voices, self.language().code())
            .map(|v| v.name.as_str())
            .collect()
    }

    pub fn engine_lines(&self, session: &Session) -> Vec<String> {
        self.current_analysis(session)
            .into_iter()
            .flat_map(|a| a.lines.iter())
            .take(5)
            .map(|line| {
                format!(
                    "{}  {}",
                    analysis::eval_text(line.score, session.game().current().turn()),
                    analysis::line_text(session.game().current(), &line.moves, 8)
                )
            })
            .collect()
    }

    pub fn wifi(&self) -> &WifiState {
        &self.wifi
    }

    /// The latest notice, while it is fresh.
    pub fn notice(&self, now: Duration) -> Option<&str> {
        self.notice
            .as_ref()
            .filter(|(_, until)| now < *until)
            .map(|(text, _)| text.as_str())
    }

    /// A setting asked on the board ([`Effect::Command`]), as PicoChess applies it: for the
    /// games to come, and for the game on the board if no move has been played yet (its clock and
    /// its engine start again).
    pub fn on_board_command(
        &mut self,
        session: &mut Session,
        command: BoardCommand,
        now: Duration,
    ) -> Applied {
        let lang = self.language();
        let mut applied = Applied::default();
        let before = self.prefs.clone();
        let home = self.at_home(session);
        let mut mode_effects = Vec::new();
        let notice = match command {
            BoardCommand::Book(index) => {
                let Some(book) = self.books.get(index) else {
                    return applied;
                };
                self.prefs.book = Some(book.file.clone());
                let maia = self.plays() == Opponent::HumanLike;
                text::book_chosen(lang, &book.name, maia)
            }
            BoardCommand::Level(index) => match self.plays() {
                Opponent::HumanLike => {
                    let count = ((ELO_MAX - ELO_MIN) / 100 + 1) as usize;
                    self.prefs.elo = ELO_MIN + 100 * commands::spread(index, count) as u32;
                    // Set by hand: it no longer follows the player.
                    self.prefs.maia_follows = None;
                    text::maia_level_chosen(lang, self.prefs.elo)
                }
                Opponent::Vintage => {
                    let levels = vintage_levels(&self.prefs.vintage);
                    if levels.is_empty() {
                        return applied;
                    }
                    let level = commands::spread(index, levels.len());
                    self.prefs.vintage_level = level as u8 + 1;
                    text::vintage_level(lang, level as u8 + 1, levels[level].pace)
                }
                Opponent::Strong => text::full_strength(lang),
            },
            BoardCommand::Engine(index) => {
                let Some((opponent, vintage)) = self.board_engines().into_iter().nth(index) else {
                    return applied;
                };
                self.prefs.opponent = opponent;
                if let Some(vintage) = vintage {
                    self.prefs.chose_vintage(&vintage);
                    if vintage != self.prefs.vintage {
                        self.prefs.vintage_level = default_vintage_level(&vintage);
                        self.prefs.vintage_module = "auto".into();
                        self.prefs.vintage = vintage;
                    }
                }
                text::engine_chosen(lang, &self.opponent_name(&self.prefs))
            }
            BoardCommand::Mode(mode) => {
                let (notice, effects) = self.choose_mode(session, mode, now);
                mode_effects = effects;
                notice
            }
            BoardCommand::Time(cadence) => {
                self.prefs.cadence = cadence;
                // A vintage program keeps its level's clocks.
                session.set_cadence(self.prefs.game_cadence());
                let (name, value) = cadence::summary(lang, cadence);
                text::setting_chosen(lang, &name, &value)
            }
            BoardCommand::PowerOff => {
                applied.power = Some(Power::Off);
                text::switching_off(lang)
            }
            BoardCommand::Restart => {
                applied.power = Some(Power::Restart);
                text::restarting(lang)
            }
        };
        self.notice = Some((notice, now + NOTE_DURATION));
        applied.preferences_changed = self.prefs != before;
        let plays = |p: &Preferences| {
            (
                p.opponent,
                p.vintage.clone(),
                p.vintage_level,
                p.vintage_module.clone(),
                p.elo,
                p.cadence,
            )
        };
        let unplayed = matches!(
            session.phase(),
            Phase::HumanToMove | Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        ) && !session.remote()
            && !session.replaying()
            && session.game().ply_count() == 0
            && session.game().positions()[0].board() == &Board::new();
        if unplayed && plays(&self.prefs) != plays(&before) {
            session.set_cadence(self.prefs.game_cadence());
            applied.effects = session.new_game(session.human(), now);
        }
        applied.effects.splice(0..0, mode_effects);
        if home {
            self.after_board_command(session, command);
        }
        applied
    }

    /// The modes this board offers: against the engine always; with Gaia's network, Gaia
    /// thinking on the player's time (when it is the opponent) and Gaia watching.
    fn modes(&self) -> Vec<Mode> {
        let mut modes = vec![Mode::Normal];
        if self.offers(Opponent::Strong) {
            modes.extend([
                Mode::Brain,
                Mode::Analysis,
                Mode::Kibitz,
                Mode::Observe,
                Mode::Ponder,
            ]);
        }
        modes
    }

    /// Changes the mode, for the game on the board too: its notice and the session's effects.
    fn choose_mode(
        &mut self,
        session: &mut Session,
        mode: Mode,
        now: Duration,
    ) -> (String, Vec<Effect>) {
        let lang = self.language();
        if !self.modes().contains(&mode) {
            let notice = if mode.watching() {
                text::needs_gaia(lang, mode)
            } else {
                text::mode_unavailable(lang, mode)
            };
            return (notice, Vec::new());
        }
        self.prefs.mode = mode;
        self.show_analysis = false;
        // Chosen for good: no longer Home's analysis for once.
        self.analysing_once = false;
        (text::mode_chosen(lang, mode), session.set_mode(mode, now))
    }

    /// Gaia's news of the analysis `id`: kept while it is the session's; in Observe, the
    /// tutor's lines of the position too.
    pub fn on_analysis(&mut self, session: &Session, id: u64, analysis: Analysis) {
        if session.analysis_id() == Some(id) {
            if session.mode() == Mode::Observe && self.tutor_on(session) {
                let game = session.game();
                self.on_tutor_lines(
                    game.ply_count(),
                    game.current(),
                    analysis.clone(),
                    tutor::Lines::Many,
                );
            }
            self.analysis = Some((id, analysis));
        }
    }

    /// The account's ratings, once signed in.
    pub(crate) fn on_lichess_ratings(&mut self, ratings: femtochess_lichess::Ratings) {
        self.lichess_ratings = ratings;
    }

    /// The computers of the network, as a list of the settings: the pairing under way, the
    /// board alone, each computer heard, and a new search.
    fn computers_view(&self) -> settings::SettingsView {
        let lang = self.language();
        let chosen = self.prefs.computer.as_ref().map(|c| c.0.as_str());
        let mut rows = Vec::new();
        if let Some((id, code)) = &self.pairing {
            let name = self
                .computers
                .iter()
                .find(|c| c.id == *id)
                .map_or("", |c| c.name.as_str());
            rows.push(settings::SettingsRow {
                label: code.as_deref().map_or_else(
                    || text::pairing(lang),
                    |code| text::pairing_code(lang, code),
                ),
                value: text::accept_on(lang, name),
                hint: text::tap_to_cancel(lang),
                command: Command::CancelPairing,
                enabled: true,
            });
        }
        rows.push(settings::SettingsRow {
            label: text::board_only(lang),
            value: if chosen.is_none() {
                text::in_use(lang)
            } else {
                String::new()
            },
            hint: String::new(),
            command: Command::UseComputer(None),
            enabled: true,
        });
        for (i, c) in self.computers.iter().enumerate() {
            let state = match c.pairing {
                ComputerPairing::Paired if chosen == Some(c.id.as_str()) => text::in_use(lang),
                ComputerPairing::Paired => text::paired(lang),
                ComputerPairing::Outdated => text::tap_to_pair_again(lang),
                ComputerPairing::None => text::tap_to_pair(lang),
            };
            rows.push(settings::SettingsRow {
                label: c.name.clone(),
                value: format!("{state} · {}", c.engine),
                hint: String::new(),
                command: Command::UseComputer(Some(i)),
                enabled: true,
            });
        }
        if let Some((id, name)) = &self.prefs.computer
            && !self.computers.iter().any(|c| c.id == *id)
        {
            rows.push(settings::SettingsRow {
                label: name.clone(),
                value: text::in_use_not_found(lang),
                hint: String::new(),
                command: Command::FindComputers,
                enabled: true,
            });
        }
        rows.push(settings::SettingsRow {
            label: text::search_again(lang),
            value: match (&self.pairing_problem, self.computers.is_empty()) {
                (Some(why), _) => text::not_paired(lang, why),
                (None, true) => text::no_computer(lang),
                (None, false) => String::new(),
            },
            hint: String::new(),
            command: Command::FindComputers,
            enabled: true,
        });
        settings::SettingsView {
            title: text::computer_engine(lang),
            rows,
        }
    }

    /// Whether `opponent` can be chosen: those the board has, and Gaia's place when a computer
    /// of the network serves an engine (with the network).
    fn offers(&self, opponent: Opponent) -> bool {
        self.available.contains(&opponent)
            || (opponent == Opponent::Strong
                && self.prefs.computer.is_some()
                && self.missing(Part::Wifi).is_none())
    }

    /// The opponent that plays: the preferences', or the human-like one in place of the strong
    /// one the device cannot offer now (the preferences keep it).
    fn plays(&self) -> Opponent {
        if self.offers(self.prefs.opponent) {
            self.prefs.opponent
        } else {
            Opponent::HumanLike
        }
    }

    pub fn offered(&self) -> Vec<Opponent> {
        [Opponent::HumanLike, Opponent::Strong, Opponent::Vintage]
            .into_iter()
            .filter(|&o| self.offers(o))
            .collect()
    }

    /// News of the computers of the network.
    pub fn on_computers(&mut self, event: ComputerEvent) -> Applied {
        let mut applied = Applied::default();
        match event {
            ComputerEvent::Found(computers) => self.computers = computers,
            ComputerEvent::Code { id, code } => {
                if self.pairing.as_ref().is_some_and(|(p, _)| *p == id) {
                    self.pairing = Some((id, Some(code)));
                }
            }
            ComputerEvent::Paired(id) => {
                self.pairing = None;
                self.pairing_problem = None;
                if let Some(c) = self.computers.iter_mut().find(|c| c.id == id) {
                    c.pairing = ComputerPairing::Paired;
                    self.prefs.computer = Some((c.id.clone(), c.name.clone()));
                    applied.preferences_changed = true;
                }
            }
            ComputerEvent::NotPaired { why, .. } => {
                self.pairing = None;
                self.pairing_problem = (why != NotPaired::Cancelled).then_some(why);
            }
        }
        applied
    }

    /// A handle for read-only position lookups off the screen thread.
    pub fn opening_tree(&self) -> Option<SharedTree> {
        self.tree.as_ref().map(|(tree, _)| tree.clone())
    }

    /// The card's opening tree, for the analysis.
    pub fn set_tree(
        &mut self,
        tree: femtochess_otree::Tree<Box<dyn femtochess_platform::ReadSeek>>,
    ) {
        let header = tree.header().clone();
        self.tree = Some((std::sync::Arc::new(std::sync::Mutex::new(tree)), header));
    }

    /// Gaia analyses a new position (`id`): what the card's opening tree knows of it, and what
    /// to ask Lichess (never online: the session asks no analysis there; nothing without the
    /// network). Lichess's explorer is not asked about a position the tree knows.
    pub fn on_analyze(&mut self, session: &Session, id: u64) -> Option<OnlineRequest> {
        if session.analysis_id() != Some(id) || !session.watching() {
            return None;
        }
        let position = session.game().current();
        let known = self
            .tree
            .as_ref()
            .and_then(|(tree, _)| tree.lock().ok()?.moves(position).ok())
            .unwrap_or_default();
        let mut ask = analysis::ask(position, self.signed_in(), self.player_rating().elo);
        if !known.is_empty() {
            ask.explorer = None;
        }
        self.tree_moves = Some((id, known));
        self.missing(Part::Wifi)
            .is_none()
            .then_some(OnlineRequest::Analyse { id, ask })
    }

    /// What the opening tree knows of the position on the board, with what the tree holds.
    fn current_tree(
        &self,
        session: &Session,
    ) -> Option<(&[femtochess_otree::TreeMove], &femtochess_otree::Header)> {
        let (id, moves) = self.tree_moves.as_ref()?;
        let (_, header) = self.tree.as_ref()?;
        (session.analysis_id() == Some(*id) && !moves.is_empty())
            .then_some((moves.as_slice(), header))
    }

    /// Lichess's help to the analysis `id`: kept while it is the session's.
    pub(crate) fn on_lichess_help(
        &mut self,
        session: &Session,
        id: u64,
        help: femtochess_lichess::analysis::Help,
    ) {
        if session.analysis_id() == Some(id) {
            self.lichess_help = Some((id, help));
        }
    }

    /// Lichess's help, if it is of the position on the board.
    fn current_help(&self, session: &Session) -> Option<&femtochess_lichess::analysis::Help> {
        self.lichess_help
            .as_ref()
            .filter(|(id, _)| session.analysis_id() == Some(*id))
            .map(|(_, h)| h)
    }

    /// The hint asked with `id`: kept while it is the session's.
    pub fn on_hint(&mut self, session: &Session, id: u64, best: Move) {
        let position = session.game().current();
        if session.hint_id() == Some(id) && position.is_legal(best) {
            let san = SanPlus::from_move(position.clone(), best).to_string();
            self.hint = Some((id, figurine(&san, position.turn()), best));
        }
    }

    /// Gaia's latest news, if they are of the position on the board.
    fn current_analysis(&self, session: &Session) -> Option<&Analysis> {
        self.analysis
            .as_ref()
            .filter(|(id, _)| session.analysis_id() == Some(*id))
            .map(|(_, a)| a)
    }

    /// The hint, while it is of the position on the board.
    fn current_hint(&self, session: &Session) -> Option<&str> {
        self.hint
            .as_ref()
            .filter(|(id, ..)| session.hint_id() == Some(*id))
            .map(|(_, h, _)| h.as_str())
    }

    /// The hint's move, while it is of the position on the board (for the board's lights).
    pub fn hint_move(&self, session: &Session) -> Option<Move> {
        self.hint
            .as_ref()
            .filter(|(id, ..)| session.hint_id() == Some(*id))
            .map(|&(_, _, m)| m)
    }

    /// The engines the board picks from, black queen on a6 … h6: Maia, Gaia, then the historical
    /// programs this board can play, as far as each is there.
    fn board_engines(&self) -> Vec<(Opponent, Option<String>)> {
        let mut engines = Vec::new();
        for opponent in [Opponent::HumanLike, Opponent::Strong] {
            if self.offers(opponent) {
                engines.push((opponent, None));
            }
        }
        if self.offers(Opponent::Vintage) {
            for name in VINTAGE
                .iter()
                .filter(|v| self.vintages.iter().any(|w| w == *v))
            {
                engines.push((Opponent::Vintage, Some(name.to_string())));
            }
        }
        engines
    }

    /// "Maia 1500", "Gaia", "MicroChess 1976".
    fn opponent_name(&self, prefs: &Preferences) -> String {
        match prefs.opponent {
            Opponent::HumanLike => text::maia(prefs.elo),
            Opponent::Strong => text::GAIA.to_string(),
            Opponent::Vintage => text::vintage_name(&prefs.vintage).to_string(),
        }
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

    /// The opening names to show (empty: none).
    pub fn set_openings(&mut self, openings: Openings) {
        self.openings = openings;
    }

    /// The opening names.
    pub fn openings(&self) -> &Openings {
        &self.openings
    }

    /// The screens' language: every screen is in it at once, and the voice follows it (that
    /// language's voice, or none when the card has none). Whether the preferences changed.
    pub fn set_language(&mut self, language: Language) -> bool {
        let code = language.code();
        let voice = settings::follow_language(&mut self.prefs, language, &self.voices);
        let changed = voice || self.prefs.language != code;
        self.prefs.language = code.to_string();
        changed
    }

    /// The voices on the card, by their packs' names: the settings offer the language's.
    pub fn set_voices(&mut self, voices: Vec<CardVoice>) {
        self.voices = voices;
    }

    /// The historical programs this board can play: Turochamp and MicroChess, and the machines
    /// whose ROMs are on the card. The picker lists only these, but on a maker's list, where the
    /// others follow, greyed; chosen, New game says how to add their ROM.
    pub fn set_vintages(&mut self, vintages: Vec<String>) {
        self.vintages = vintages;
    }

    /// The installed, verified cartridges for the installed machines.
    pub fn set_vintage_modules(&mut self, modules: Vec<VintageModule>) {
        self.vintage_modules = modules;
    }

    /// The name of the game's opening, if it has one.
    pub fn opening(&self, session: &Session) -> Option<&Opening> {
        self.openings.of_game(session.game().positions())
    }

    pub fn lichess(&self) -> &Account {
        &self.lichess
    }

    /// A phone app connected: the local game is suspended while the app uses the board.
    pub fn phone_connected(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        self.draft = None;
        self.vintage_picker = None;
        self.setup = None;
        self.room = None;
        self.study = None;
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

    /// The squares a phone app asks to light, while one uses the board.
    pub fn lit_by_phone(&self) -> Option<&[Square]> {
        self.phone.as_deref()
    }

    /// Opens the position setup screen, the board read as it stands: the game is suspended.
    fn open_setup(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        self.setup = Some(SetupDraft {
            orientation: session.orientation(),
            turn: Color::White,
            castling: [None; 4],
            error: None,
        });
        session.suspend(now)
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

fn clamp_elo(elo: u32) -> u32 {
    elo.clamp(ELO_MIN, ELO_MAX)
}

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

/// The New game screen.
#[derive(Clone, Debug, PartialEq)]
pub struct NewGameView {
    pub title: String,
    pub opponents: Vec<Choice>,
    pub elo: String,
    pub elo_unit: String,
    /// Position of the Elo on the slider, 0 to 1.
    pub elo_fraction: f32,
    /// Gaia, in place of the Elo: its name and what it is; empty for the others.
    pub program: String,
    pub program_detail: String,
    /// The vintage opponent's program, in place of the Elo and of the clock (its level is its
    /// clock): a card that opens the picker.
    pub machine: Option<Box<VintageRow>>,
    /// Its level ("Level 3") and pace ("30 s a move"), changed with − and +; empty for a program
    /// without levels.
    pub program_level: String,
    pub program_pace: String,
    pub program_module: String,
    /// In place of the level: what a program without levels is, or how to add a missing ROM.
    pub program_note: String,
    /// The program's ROM is not on the card: greyed, and no game.
    pub program_missing: bool,
    pub colors: Vec<Choice>,
    pub clock_label: String,
    pub time_control: String,
    pub start: String,
    pub can_start: bool,
    /// The way to the Lichess screen.
    pub online: String,
    /// Against Maia, the player's rating when it is not Maia's level: "you 1720".
    pub player: String,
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

/// The set-up screen, from Home: how to set up the pieces, its title bar's Back to Home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetUpView {
    pub title: String,
    pub hint: String,
    /// The button that opens the position setup.
    pub button: String,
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
    /// The buttons.
    pub actions: Vec<Action>,
    /// The first button is "move now", in blue.
    pub hurry: bool,
    /// The menu's rows, while it is open.
    pub menu: Vec<MenuRow>,
    /// The game over: what it did to the player's rating.
    pub rating: Option<Told>,
    /// Who played it, being asked.
    pub who: Option<WhoView>,
}

/// The label of the button that opens the game's menu: three dots, drawn.
pub const MORE: &str = "…";

/// A row of the game's menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuRow {
    pub icon: MenuIcon,
    pub label: String,
    pub detail: String,
    pub command: Command,
    /// It turns something on and off: whether it is on.
    pub on: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuIcon {
    Switch,
    SetUp,
    Guest,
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

/// The engine's move, to be played on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineMoveView {
    pub title: String,
    pub status: String,
    pub san: String,
    pub from_to: String,
    pub spoken: String,
    pub board: BoardView,
    /// The side the player has now, when they just switched.
    pub news: String,
    /// Take back the player's move, or their change of sides; not online.
    pub undo: Option<Action>,
}

/// A game a power cut interrupted: its position to set up, and the choice.
#[derive(Clone, Debug, PartialEq)]
pub struct InterruptedView {
    pub title: String,
    /// Its move and the player's side.
    pub detail: String,
    pub hint: String,
    /// The game's position (the engine's move still to be made as an arrow).
    pub board: BoardView,
    /// Resume, New game.
    pub actions: Vec<Action>,
}

/// The board does not match the game.
#[derive(Clone, Debug, PartialEq)]
pub struct FixView {
    pub title: String,
    pub status: String,
    pub corrections: Vec<CorrectionLine>,
    pub board: BoardView,
    /// Under the board: the other way out, taking moves back.
    pub hint: String,
}

/// One change to make on the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorrectionLine {
    pub verb: String,
    pub target: String,
}

/// A board drawn from the player's side: `squares` holds 64 squares, top-left first.
#[derive(Clone, PartialEq)]
pub struct BoardView {
    pub squares: Vec<SquareView>,
    /// From and to, in square units from the top-left corner (centres at .5).
    pub arrow: Option<((f32, f32), (f32, f32))>,
}

/// The board drawn, a line a row, a missing piece between brackets; then what is marked.
impl std::fmt::Debug for BoardView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let square = |square: &SquareView| match square.piece {
            Some(piece) if piece.ghost => format!("({})", piece.outline.unwrap_or(piece.solid)),
            Some(piece) => format!(" {} ", piece.outline.unwrap_or(piece.solid)),
            None => if square.dark { " : " } else { " . " }.into(),
        };
        let rows: Vec<String> = self
            .squares
            .chunks(8)
            .map(|row| row.iter().map(square).collect())
            .collect();
        let marked: Vec<_> = self
            .squares
            .iter()
            .filter(|square| square.mark != Mark::default())
            .map(|square| (square.col, square.row, square.mark))
            .collect();
        f.debug_struct("BoardView")
            .field("rows", &rows)
            .field("marked", &format_args!("{marked:?}"))
            .field("arrow", &format_args!("{:?}", self.arrow))
            .finish()
    }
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
        Some(LichessScreen::Account) => return View::Lichess(lichess_view(lang, &ui.lichess)),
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

/// The buttons while Gaia watches: observing, its analysis on request; back to playing.
fn watch_actions(lang: Language, mode: Mode) -> Vec<Action> {
    let mut actions = vec![
        Action::new(text::undo(lang), Command::Undo),
        Action::new(text::new_game(lang), Command::OpenNewGame),
        Action::new(text::play(lang), Command::SetMode(Mode::Normal)),
    ];
    if mode == Mode::Observe {
        actions.insert(0, Action::new(text::analysis(lang), Command::ShowAnalysis));
        actions.remove(2);
    }
    actions
}

fn phone_view(lang: Language, session: &Session, lights: &[Square]) -> PhoneView {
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
        title: text::phone_app(lang),
        status: text::phone_app_connected(lang),
        board: board_view(&board, facing, &marks, &[], arrow),
        asks: if lights.is_empty() {
            String::new()
        } else {
            text::app_asks(lang)
        },
        from: lights.first().map(Square::to_string).unwrap_or_default(),
        to: lights.get(1).map(|s| format!("→ {s}")).unwrap_or_default(),
        hint: if lights.is_empty() {
            text::phone_hint(lang)
        } else {
            text::phone_lights(lang)
        },
    }
}

fn setup_view(lang: Language, session: &Session, setup: &SetupDraft) -> SetupView {
    let board = session
        .board_seen(setup.orientation)
        .unwrap_or_else(Board::empty);
    let facing = match setup.orientation {
        Orientation::WhiteBottom => Color::White,
        Orientation::BlackBottom => Color::Black,
    };
    let rights = setup.castling(&board);
    let choice = |label: String, selected: bool| Choice {
        label,
        selected,
        enabled: true,
    };
    SetupView {
        title: text::set_up_position(lang),
        turn_label: text::to_move_label(lang),
        turns: vec![
            choice(text::white(lang), setup.turn == Color::White),
            choice(text::black(lang), setup.turn == Color::Black),
        ],
        castling_label: text::castling(lang),
        castling: vec![
            choice("O-O".into(), rights[0]),
            choice("O-O-O".into(), rights[1]),
            choice("O-O".into(), rights[2]),
            choice("O-O-O".into(), rights[3]),
        ],
        flip: text::flip(lang),
        start: text::start(lang),
        message: setup
            .error
            .clone()
            .unwrap_or_else(|| text::setup_hint(lang)),
        error: setup.error.is_some(),
        board: board_view(&board, facing, &[], &[], None),
    }
}

fn new_game_view(
    lang: Language,
    draft: &Preferences,
    available: &[Opponent],
    vintages: &[String],
    modules: &[VintageModule],
) -> NewGameView {
    let vintage = draft.opponent == Opponent::Vintage;
    let missing = vintage && !vintages.contains(&draft.vintage);
    let level = vintage
        .then(|| vintage::level(lang, draft))
        .flatten()
        .filter(|_| !missing);
    let opponents = [
        (Opponent::HumanLike, text::human_like(lang)),
        (Opponent::Strong, text::strong(lang)),
        (Opponent::Vintage, text::vintage(lang)),
    ];
    let colors = [
        (ColorChoice::White, text::white(lang)),
        (ColorChoice::Random, text::random(lang)),
        (ColorChoice::Black, text::black(lang)),
    ];
    NewGameView {
        title: text::new_game_title(lang),
        opponents: opponents
            .into_iter()
            .map(|(o, label)| Choice {
                label,
                selected: draft.opponent == o,
                enabled: available.contains(&o),
            })
            .collect(),
        elo: draft.elo.to_string(),
        elo_unit: text::elo(lang),
        elo_fraction: (draft.elo - ELO_MIN) as f32 / (ELO_MAX - ELO_MIN) as f32,
        program: if draft.opponent == Opponent::Strong {
            text::GAIA.to_string()
        } else {
            String::new()
        },
        program_detail: if draft.opponent == Opponent::Strong {
            text::gaia_about(lang)
        } else {
            String::new()
        },
        machine: vintage.then(|| Box::new(vintage::card(draft, vintages))),
        program_level: level.clone().map(|l| l.0).unwrap_or_default(),
        program_pace: level.map(|l| l.1).unwrap_or_default(),
        program_module: if vintage && !missing && modules.iter().any(|m| m.host == draft.vintage) {
            if let Some(m) = modules
                .iter()
                .find(|m| m.host == draft.vintage && m.selected(&draft.vintage_module))
            {
                text::vintage_module(lang, m.name)
            } else {
                text::vintage_no_module(lang)
            }
        } else {
            String::new()
        },
        program_note: if missing {
            text::rom_missing(lang)
        } else if vintage && vintage_levels(&draft.vintage).is_empty() {
            text::vintage_about(lang, &draft.vintage)
        } else {
            String::new()
        },
        colors: colors
            .into_iter()
            .map(|(c, label)| Choice {
                label,
                selected: draft.color == c,
                enabled: true,
            })
            .collect(),
        clock_label: cadence::summary(lang, draft.cadence).0,
        time_control: cadence::summary(lang, draft.cadence).1,
        start: text::start(lang),
        can_start: !missing,
        program_missing: missing,
        online: text::LICHESS.to_string(),
        player: String::new(),
    }
}

fn lichess_view(lang: Language, status: &Account) -> LichessView {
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
        Account::Checking => view.headline = text::checking(lang),
        Account::SignedOut => {
            view.headline = text::not_signed_in(lang);
            view.action = Some(text::sign_in(lang));
        }
        Account::Waiting { qr_text, address } => {
            view.qr = Qr::new(qr_text);
            view.headline = text::scan(lang);
            view.text = text::scan_hint(lang);
            view.address = text::or_open(lang, address);
        }
        Account::SignedIn { user } => {
            view.status = text::signed_in(lang);
            view.headline.clone_from(user);
            view.text = text::ready_online(lang);
            view.action = Some(text::sign_out(lang));
        }
        Account::Failed(why) => {
            view.headline = text::cannot_sign_in(lang);
            view.text = text::failure(lang, why);
            view.action = Some(text::try_again(lang));
        }
    }
    view
}

#[expect(clippy::too_many_lines, reason = "to be split by #287")]
fn game_view(
    lang: Language,
    session: &Session,
    ui: &Ui,
    opponent: &str,
    now: Duration,
) -> GameView {
    let human = session.human();
    let clock = session.clock();
    let game = session.game();
    let watched = ui.current_analysis(session);
    let ponder_best = (session.mode() == Mode::Ponder && session.watching())
        .then(|| watched.and_then(|a| analysis::best(lang, game.current(), a)))
        .flatten();
    let (caption, headline) = match (game.last_san(), game.last_move_number()) {
        _ if ponder_best.is_some() => (
            text::best_move(lang),
            ponder_best.clone().map(|(san, _)| san).unwrap_or_default(),
        ),
        (Some(san), Some(number)) => {
            let mover = !game.current().turn();
            let caption = if mover == human {
                text::you_played(lang, number)
            } else {
                text::played(lang, opponent, number)
            };
            (caption, figurine(&san.to_string(), mover))
        }
        _ => {
            let colour = match human {
                Color::White => text::you_play_white(lang),
                Color::Black => text::you_play_black(lang),
            };
            let pawn = figure(Piece {
                color: human,
                role: Role::Pawn,
            });
            (colour, pawn.to_string())
        }
    };
    let online = ui.online_game(session);
    let over = matches!(session.phase(), Phase::Over(_));
    let claimable = online.is_some_and(|g| g.claim_at.is_some_and(|at| now >= at)) && !over;
    let news = online.and_then(|g| {
        if ui.connection_lost && !over {
            Some(text::reconnecting(lang))
        } else if claimable {
            Some(text::claim_hint(lang))
        } else if let Some(problem) = ui.problem.as_ref().filter(|_| !over) {
            Some(text::failure(lang, problem))
        } else if g.opponent_offers_draw && !over {
            Some(text::draw_offered(lang))
        } else if g.opponent_gone && !over {
            Some(text::opponent_gone(lang))
        } else if ui.confirm_resign {
            Some(text::confirm_resign_hint(lang))
        } else {
            None
        }
    });
    let detail = match (session.phase(), news) {
        (Phase::Over(end), _) => text::game_end(lang, end, human),
        _ if session.board_lost() && session.remote() => text::board_lost_online(lang),
        _ if session.board_lost() => text::board_lost(lang),
        (_, Some(news)) => news,
        _ => match (ui.notice(now), session.note(now)) {
            (Some(notice), _) => notice.to_string(),
            (None, Some(note)) => text::note(lang, note),
            (None, None) if session.engine_lost() => text::engine_lost(lang, opponent),
            (None, None) if session.phase() == Phase::EngineThinking => {
                text::thinking(lang, opponent)
            }
            // Gaia kibitzing: its evaluation and depth.
            (None, None) if session.watching() && session.mode() != Mode::Observe => {
                match watched {
                    Some(a) if !a.lines.is_empty() => analysis::kibitz(lang, game.current(), a),
                    _ => analysis::engine_line(lang, None),
                }
            }
            (None, None) if ui.current_hint(session).is_some() => {
                text::hint_move(lang, ui.current_hint(session).unwrap_or_default())
            }
            (None, None) => ui
                .opening(session)
                .map(|o| o.name.clone())
                .unwrap_or_default(),
        },
    };
    let rating = |color: Color| {
        online
            .and_then(|g| g.rating(color))
            .map(|r| r.to_string())
            .unwrap_or_default()
    };
    let to_move = session.phase() == Phase::HumanToMove;
    // Against the engine, the player's side, which can change: theirs is not always the one in
    // front of them.
    let playing = online.is_none() && !session.watching() && !over;
    let side = match human {
        _ if !playing => rating(human),
        Color::White => text::white(lang),
        Color::Black => text::black(lang),
    };
    let you_detail = match (side, to_move) {
        (side, true) if side.is_empty() => text::to_move(lang),
        (side, true) => format!("{side} · {}", text::to_move(lang)),
        (side, false) => side,
    };
    let hurry = playing
        && session.phase() == Phase::EngineThinking
        && !session.engine_lost()
        && ui.moves_now();
    let mut actions = match online {
        Some(game) if !over => {
            let mut actions = vec![
                Action::new(
                    if game.opponent_offers_draw {
                        text::accept_draw(lang)
                    } else {
                        text::offer_draw(lang)
                    },
                    Command::OfferDraw,
                ),
                Action::new(
                    if ui.confirm_resign {
                        text::confirm_resign(lang)
                    } else {
                        text::resign(lang)
                    },
                    Command::Resign,
                ),
            ];
            if session.game().ply_count() < 2 {
                actions.push(Action::new(text::abort(lang), Command::Abort));
            }
            if claimable {
                actions.insert(
                    0,
                    Action::new(text::claim_victory(lang), Command::ClaimVictory),
                );
                actions.truncate(3);
            }
            actions
        }
        Some(_) => vec![
            Action::new(text::LICHESS, Command::OpenLichess),
            Action::new(text::new_game(lang), Command::OpenNewGame),
        ],
        None if session.watching() => watch_actions(lang, session.mode()),
        // A hint from Gaia, never online.
        None => {
            let mut actions = vec![
                Action::new(text::undo(lang), Command::Undo),
                Action::new(text::new_game(lang), Command::OpenNewGame),
                if over {
                    Action::new(text::set_up(lang), Command::OpenSetup)
                } else {
                    Action::new(MORE, Command::OpenMore)
                },
            ];
            if hurry {
                actions.insert(0, Action::new(text::move_now(lang), Command::MoveNow));
            } else if ui.offers(Opponent::Strong) && !over {
                actions.insert(0, Action::new(text::hint(lang), Command::Hint));
            }
            actions
        }
    };
    // No game in progress (none played yet, or over): the way Home.
    if !ui.game_in_progress(session) {
        home::with_home(lang, &mut actions, game.ply_count() == 0);
    }
    // Depth and nodes have no clocks.
    let shown = |color: Color| {
        if clock.timed() {
            format_clock(clock.remaining(color, now))
        } else {
            String::new()
        }
    };
    GameView {
        opponent: PlayerLine {
            name: opponent.to_string(),
            detail: rating(!human),
            clock: shown(!human),
            running: clock.running() == Some(!human),
        },
        you: PlayerLine {
            name: if online.is_none() && ui.guest_plays(session) {
                text::guest(lang)
            } else {
                text::you(lang)
            },
            detail: you_detail,
            clock: shown(human),
            running: clock.running() == Some(human),
        },
        caption,
        headline,
        detail,
        game_over: over,
        hurry: actions
            .first()
            .is_some_and(|a| a.command == Command::MoveNow),
        actions,
        menu: ui.menu(session, opponent),
        rating: ui.rating_told(session),
        who: ui.who_view(session),
    }
}

fn engine_move_view(
    lang: Language,
    session: &Session,
    m: Move,
    opponent: &str,
    online: bool,
    now: Duration,
) -> EngineMoveView {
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
        title: text::plays(lang, opponent),
        // Online, the player's clock runs from the opponent's move.
        status: if online {
            text::your_clock(
                lang,
                &format_clock(session.clock().remaining(session.human(), now)),
            )
        } else {
            text::clocks_paused(lang)
        },
        san: figurine(&SanPlus::from_move(current.clone(), m).to_string(), mover),
        from_to: format!(
            "{} → {}",
            uci.get(0..2).unwrap_or(""),
            uci.get(2..4).unwrap_or("")
        ),
        spoken: text::spoken(lang, current, m),
        board: board_view(current.board(), session.facing(), &marks, &[], arrow),
        news: if session.can_switch_back() {
            match session.human() {
                Color::White => text::now_white(lang),
                Color::Black => text::now_black(lang),
            }
        } else {
            String::new()
        },
        undo: (!online).then(|| {
            if session.can_switch_back() {
                Action::new(text::switch_back(lang), Command::SwitchBack)
            } else {
                Action::new(text::undo_my_move(lang), Command::Undo)
            }
        }),
    }
}

fn interrupted_view(lang: Language, kept: &Interrupted) -> InterruptedView {
    let position = kept.game.current();
    let arrow = kept.engine_move.and_then(|m| Some((m.from()?, m.to())));
    InterruptedView {
        title: text::interrupted_title(lang),
        detail: text::interrupted_detail(lang, position.fullmoves().get(), kept.human),
        hint: text::interrupted_hint(lang),
        board: board_view(position.board(), kept.human, &[], &[], arrow),
        actions: vec![
            Action::new(text::resume(lang), Command::ResumeInterrupted),
            Action::new(text::new_game(lang), Command::ForgetInterrupted),
        ],
    }
}

/// Corrections in words, with the squares to mark and the pieces that miss.
#[expect(clippy::type_complexity, reason = "a table of cases")]
fn correction_lines(
    lang: Language,
    corrections: &[Correction],
) -> (
    Vec<CorrectionLine>,
    Vec<(Square, Mark)>,
    Vec<(Square, Piece)>,
) {
    let mut marks = Vec::new();
    let mut ghosts = Vec::new();
    let mut lines = Vec::new();
    for correction in corrections {
        match *correction {
            Correction::Put { square, piece } => {
                marks.push((square, Mark::Wrong));
                ghosts.push((square, piece));
                lines.push(CorrectionLine {
                    verb: text::put(lang),
                    target: format!("{}{square}", figure(piece)),
                });
            }
            Correction::Clear { square } => {
                marks.push((square, Mark::Wrong));
                lines.push(CorrectionLine {
                    verb: text::clear(lang),
                    target: square.to_string(),
                });
            }
        }
    }
    (lines, marks, ghosts)
}

fn fix_view(lang: Language, session: &Session, corrections: &[Correction]) -> FixView {
    let (lines, marks, ghosts) = correction_lines(lang, corrections);
    let empty = Board::empty();
    let actual = session.actual_board().unwrap_or(&empty);
    FixView {
        title: text::fix_the_board(lang),
        status: if session.clock().running().is_none() {
            text::clocks_paused(lang)
        } else {
            String::new()
        },
        corrections: lines,
        board: board_view(actual, session.facing(), &marks, &ghosts, None),
        hint: text::fix_the_board_hint(lang),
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
    use femtochess_core::clock::{Cadence, TimeControl};
    use femtochess_core::commands::Mode;
    use femtochess_core::preferences::Pace;
    use femtochess_core::session::Settings;
    use femtochess_core::shakmaty::PositionErrorKinds;

    const EN: Language = Language::En;

    /// A session whose game has just started, the human with `color`.
    fn started(color: Color) -> (Session, Vec<Effect>) {
        let mut s = Session::new(Settings::default());
        let orientation = match color {
            Color::White => Orientation::WhiteBottom,
            Color::Black => Orientation::BlackBottom,
        };
        let effects = s.on_board(
            &codes_from_board(&Board::new(), orientation),
            Duration::ZERO,
        );
        (s, effects)
    }

    fn searches(effects: &[Effect]) -> usize {
        effects
            .iter()
            .filter(|e| matches!(e, Effect::Search { .. }))
            .count()
    }

    /// A black queen on the 5th rank: Maia's Elo from 600 (a5) to 2600 (h5), a vintage
    /// program's levels spread the same way, and Gaia's full strength left alone.
    #[test]
    fn levels_on_the_board() {
        let t = Duration::from_secs;
        let (mut s, _) = started(Color::White);
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let applied = ui.on_board_command(&mut s, BoardCommand::Level(2), t(1));
        assert!(applied.preferences_changed);
        assert_eq!(ui.preferences().elo, 1200);
        assert_eq!(
            ui.notice(t(2)),
            Some(text::maia_level_chosen(EN, 1200).as_str())
        );
        ui.on_board_command(&mut s, BoardCommand::Level(7), t(1));
        assert_eq!(ui.preferences().elo, 2600);

        let prefs = Preferences {
            opponent: Opponent::Vintage,
            vintage: "microchess".into(),
            ..Preferences::default()
        };
        let mut ui = Ui::new(prefs, vec![Opponent::Vintage], 1);
        ui.on_board_command(&mut s, BoardCommand::Level(7), t(1));
        assert_eq!(ui.preferences().vintage_level, 3, "MicroChess's strongest");
        ui.on_board_command(&mut s, BoardCommand::Level(0), t(1));
        assert_eq!(ui.preferences().vintage_level, 1);

        let prefs = Preferences {
            opponent: Opponent::Strong,
            ..Preferences::default()
        };
        let mut ui = Ui::new(prefs, vec![Opponent::Strong], 1);
        let applied = ui.on_board_command(&mut s, BoardCommand::Level(3), t(1));
        assert!(!applied.preferences_changed);
        assert_eq!(ui.notice(t(2)), Some(text::full_strength(EN).as_str()));
    }

    /// A black queen on the 6th rank: the engines this board has, Maia, Gaia, then the
    /// historical programs it can play. The engine playing White, already thinking at the
    /// first move, starts again: the new one plays it.
    #[test]
    fn engines_on_the_board() {
        let t = Duration::from_secs;
        let (mut s, effects) = started(Color::Black);
        assert_eq!(searches(&effects), 1, "the engine plays White");
        let mut ui = Ui::new(
            Preferences::default(),
            vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage],
            1,
        );
        ui.set_vintages(vec!["turochamp".into(), "microchess".into()]);
        let applied = ui.on_board_command(&mut s, BoardCommand::Engine(1), t(1));
        assert_eq!(ui.preferences().opponent, Opponent::Strong);
        assert_eq!(
            ui.notice(t(2)),
            Some(text::engine_chosen(EN, text::GAIA).as_str())
        );
        assert!(matches!(
            applied.effects.first(),
            Some(Effect::CancelSearch)
        ));
        assert_eq!(searches(&applied.effects), 1, "a new search, for Gaia");

        ui.on_board_command(&mut s, BoardCommand::Engine(3), t(1));
        assert_eq!(
            (ui.preferences().opponent, ui.preferences().vintage.as_str()),
            (Opponent::Vintage, "microchess")
        );
        // No fifth engine: nothing changes.
        let applied = ui.on_board_command(&mut s, BoardCommand::Engine(4), t(1));
        assert!(!applied.preferences_changed);
        assert_eq!(ui.preferences().vintage, "microchess");
    }

    /// A white queen on the 3rd, 4th or 6th rank, or the kings alone on the 4th: the time
    /// control, for this game if no move has been played, else for the next.
    #[test]
    fn time_controls_on_the_board() {
        let t = Duration::from_secs;
        let (mut s, _) = started(Color::White);
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let blitz = Cadence::Game(TimeControl::fischer(3, 2));
        ui.on_board_command(&mut s, BoardCommand::Time(blitz), t(1));
        assert_eq!(ui.preferences().cadence, blitz);
        let chosen = |cadence| {
            let (name, value) = cadence::summary(EN, cadence);
            text::setting_chosen(EN, &name, &value)
        };
        assert_eq!(ui.notice(t(2)), Some(chosen(blitz).as_str()));
        assert_eq!(
            s.clock().remaining(Color::White, t(1)),
            Duration::from_secs(180)
        );

        // A move played: the game keeps its clock, the next one takes the new control.
        let mut board = Board::new();
        let pawn = board.remove_piece_at(Square::E2).expect("pawn");
        board.set_piece_at(Square::E4, pawn);
        s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(3));
        let per_move = Cadence::MoveTime(Duration::from_secs(10));
        let applied = ui.on_board_command(&mut s, BoardCommand::Time(per_move), t(4));
        assert!(applied.effects.is_empty());
        assert_eq!(s.settings().cadence, per_move);
        assert_eq!(ui.notice(t(5)), Some(chosen(per_move).as_str()));
    }

    /// A game a power cut interrupted, the board showing something else: its screen, Resume
    /// (the corrections then), or New game (the board read again: a game ready, under Home).
    #[test]
    fn an_interrupted_game_is_offered() {
        let t = Duration::from_secs;
        let (mut s, effects) = started(Color::White);
        assert_eq!(searches(&effects), 0);
        let mut board = Board::new();
        let pawn = board.remove_piece_at(Square::E2).expect("pawn");
        board.set_piece_at(Square::E4, pawn);
        s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(1));
        let kept = s.interrupted().expect("a game in progress");

        let fix: fn(&View) -> bool = |v| matches!(v, View::FixBoard(_));
        let home: fn(&View) -> bool = |v| matches!(v, View::Home(_));
        for (choice, expected) in [(0, fix), (1, home)] {
            let mut s = Session::new(Settings::default());
            s.offer_interrupted(kept.clone());
            s.on_board(
                &codes_from_board(&Board::new(), Orientation::WhiteBottom),
                t(10),
            );
            let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
            let View::Interrupted(v) = view(&s, &ui, "Maia", t(11)) else {
                panic!("the interrupted game's screen")
            };
            assert_eq!(v.detail, text::interrupted_detail(EN, 1, Color::White));
            let commands: Vec<Command> = v.actions.iter().map(|a| a.command).collect();
            assert_eq!(
                commands,
                [Command::ResumeInterrupted, Command::ForgetInterrupted]
            );
            ui.apply(&mut s, v.actions[choice].command, t(12));
            assert!(expected(&view(&s, &ui, "Maia", t(13))), "choice {choice}");
            if choice == 1 {
                assert_eq!(s.phase(), Phase::HumanToMove, "a game ready");
            }
        }
    }

    #[test]
    fn modes_and_power_on_the_board() {
        let t = Duration::from_secs;
        let (mut s, _) = started(Color::White);
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let applied = ui.on_board_command(&mut s, BoardCommand::Mode(Mode::PgnReplay), t(1));
        assert!(!applied.preferences_changed);
        assert_eq!(
            ui.notice(t(2)),
            Some(text::mode_unavailable(EN, Mode::PgnReplay).as_str())
        );
        // Gaia's modes, without its network.
        ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Analysis), t(1));
        assert_eq!(
            ui.notice(t(2)),
            Some(text::needs_gaia(EN, Mode::Analysis).as_str())
        );
        ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Normal), t(1));
        assert_eq!(
            ui.notice(t(2)),
            Some(text::mode_chosen(EN, Mode::Normal).as_str())
        );
        let applied = ui.on_board_command(&mut s, BoardCommand::PowerOff, t(1));
        assert_eq!(applied.power, Some(Power::Off));
        let applied = ui.on_board_command(&mut s, BoardCommand::Restart, t(1));
        assert_eq!(applied.power, Some(Power::Restart));
    }

    /// The computers of the network: found, paired with a code, chosen; Gaia's place offered
    /// then, even without Gaia on the board.
    #[test]
    fn a_computers_engine() {
        let t = Duration::from_secs;
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let rows = |ui: &Ui, s: &Session| -> Vec<(String, String)> {
            let View::Settings(v) = view(s, ui, "Maia", t(1)) else {
                panic!("a list")
            };
            v.rows.into_iter().map(|r| (r.label, r.value)).collect()
        };
        ui.apply(&mut s, Command::OpenSettings, t(1));
        let applied = ui.apply(&mut s, Command::OpenComputers, t(1));
        assert_eq!(applied.computers, [ComputerRequest::Find]);
        assert_eq!(
            rows(&ui, &s),
            [
                (text::board_only(EN), text::in_use(EN)),
                (text::search_again(EN), text::no_computer(EN))
            ]
        );
        let pc = Computer {
            id: "b1d9e".into(),
            name: "Study PC".into(),
            engine: "Gaia 4.5.1".into(),
            host: "192.168.1.20".into(),
            port: 8648,
            pairing: ComputerPairing::None,
        };
        ui.on_computers(ComputerEvent::Found(vec![pc.clone()]));
        assert_eq!(
            rows(&ui, &s)[1].1,
            format!("{} · Gaia 4.5.1", text::tap_to_pair(EN))
        );
        // Pairing: the code shows, then the computer is paired and in use.
        let applied = ui.apply(&mut s, Command::UseComputer(Some(0)), t(2));
        assert_eq!(applied.computers, [ComputerRequest::Pair("b1d9e".into())]);
        assert_eq!(rows(&ui, &s)[0].0, text::pairing(EN));
        ui.on_computers(ComputerEvent::Code {
            id: "b1d9e".into(),
            code: "123456".into(),
        });
        assert_eq!(
            rows(&ui, &s)[0],
            (
                text::pairing_code(EN, "123456"),
                text::accept_on(EN, "Study PC")
            )
        );
        // The way to cancel, on a line of its own.
        let View::Settings(v) = view(&s, &ui, "Maia", t(1)) else {
            panic!("a list")
        };
        assert_eq!(v.rows[0].hint, text::tap_to_cancel(EN));
        assert!(v.rows[1..].iter().all(|r| r.hint.is_empty()));
        assert!(!ui.offers(Opponent::Strong));
        let applied = ui.on_computers(ComputerEvent::Paired("b1d9e".into()));
        assert!(applied.preferences_changed);
        assert_eq!(
            ui.preferences().computer,
            Some(("b1d9e".to_string(), "Study PC".to_string()))
        );
        assert_eq!(
            rows(&ui, &s)[1].1,
            format!("{} · Gaia 4.5.1", text::in_use(EN))
        );
        assert!(ui.offers(Opponent::Strong), "Gaia's place, on the computer");
        // Back to the board alone; a failed pairing says why, a cancelled one does not.
        ui.apply(&mut s, Command::UseComputer(None), t(3));
        assert_eq!(ui.preferences().computer, None);
        ui.on_computers(ComputerEvent::Found(vec![pc]));
        ui.apply(&mut s, Command::UseComputer(Some(0)), t(4));
        ui.on_computers(ComputerEvent::NotPaired {
            id: "b1d9e".into(),
            why: NotPaired::Refused,
        });
        assert_eq!(
            rows(&ui, &s).last().map(|r| r.1.as_str()),
            Some(text::not_paired(EN, &NotPaired::Refused).as_str())
        );
        ui.apply(&mut s, Command::UseComputer(Some(0)), t(5));
        let applied = ui.apply(&mut s, Command::CloseSettings, t(6));
        assert_eq!(applied.computers, [ComputerRequest::CancelPairing]);
    }

    #[test]
    fn lichess_pools_by_time_control() {
        let game = |m, i| Cadence::Game(TimeControl::fischer(m, i));
        assert_eq!(lichess_pool(game(15, 10)), "rapid");
        assert_eq!(lichess_pool(game(5, 3)), "blitz");
        assert_eq!(lichess_pool(game(3, 0)), "blitz");
        assert_eq!(lichess_pool(game(1, 0)), "bullet");
        assert_eq!(lichess_pool(game(25, 0)), "classical");
        assert_eq!(
            lichess_pool(Cadence::MoveTime(Duration::from_secs(10))),
            "rapid"
        );
    }

    /// The player's rating: set by hand first, else their Lichess rating in the time
    /// control's pool (not a provisional one), else Maia's level.
    #[test]
    fn the_players_rating() {
        use femtochess_lichess::Perf;
        let t = Duration::from_secs;
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        assert_eq!(
            ui.player_rating(),
            PlayerRating {
                elo: 1500,
                source: RatingSource::Maia
            }
        );
        let perf = |rating, games, prov| Perf {
            games,
            rating: Some(rating),
            prov,
        };
        let ratings: femtochess_lichess::Ratings = [
            ("rapid".to_string(), perf(1720, 120, false)),
            ("blitz".to_string(), perf(1400, 3, true)),
        ]
        .into_iter()
        .collect();
        let applied = ui.on_lichess(&mut s, LichessEvent::Ratings(ratings), t(1));
        assert!(
            applied.preferences_changed,
            "Maia's opponent rating may change"
        );
        assert_eq!(ui.player_rating().source, RatingSource::Maia, "signed out");
        ui.on_lichess(
            &mut s,
            LichessEvent::Account(Account::SignedIn { user: "Me".into() }),
            t(2),
        );
        assert_eq!(
            ui.player_rating(),
            PlayerRating {
                elo: 1720,
                source: RatingSource::Lichess("rapid".into())
            }
        );
        // On the New game screen, under Maia's Elo.
        ui.apply(&mut s, Command::OpenNewGame, t(3));
        let View::NewGame(n) = view(&s, &ui, "Maia", t(3)) else {
            panic!("the New game screen")
        };
        assert_eq!(n.player, text::you_rated(EN, "1720"));
        ui.apply(&mut s, Command::CloseNewGame, t(3));
        // Set by hand, from where it is, then automatic again.
        ui.apply(&mut s, Command::RatingByHand(true), t(4));
        ui.apply(&mut s, Command::RatingUp, t(4));
        assert_eq!(ui.player_rating().elo, 1750);
        assert_eq!(ui.player_rating().source, RatingSource::Set);
        ui.apply(&mut s, Command::RatingByHand(false), t(4));
        assert_eq!(ui.preferences().player_elo, None);
    }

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
        assert!(matches!(view(&s, &ui, "Maia", t(0)), View::Home(_)));

        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            t(0),
        );
        let View::Game(g) = view(&s, &ui, "Maia", t(10)) else {
            panic!("game view")
        };
        // Ready: no clock runs before the first move.
        assert_eq!(
            (g.you.detail, g.you.clock.as_str(), g.you.running),
            (
                format!("{} · {}", text::white(EN), text::to_move(EN)),
                "15:00",
                false
            )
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
            (e.san.as_str(), e.from_to.as_str(), e.spoken),
            ("♞f6", "g8 → f6", text::spoken(EN, position, reply))
        );
        assert_eq!(e.board.arrow, Some(((6.5, 0.5), (5.5, 2.5))));
        let g8 = &e.board.squares[6];
        assert_eq!(
            (g8.mark, g8.piece.map(|p| p.solid)),
            (Mark::Target, Some('♞'))
        );
    }

    fn new_game(s: &Session, ui: &Ui) -> NewGameView {
        match view(s, ui, "Maia", Duration::ZERO) {
            View::NewGame(v) => v,
            other => panic!("not the New game screen: {other:?}"),
        }
    }

    fn picker(s: &Session, ui: &Ui) -> VintageView {
        match view(s, ui, "Maia", Duration::ZERO) {
            View::Vintage(v) => v,
            other => panic!("not the picker: {other:?}"),
        }
    }

    /// The command of the picker's row named `name`.
    fn row_command(v: &VintageView, name: &str) -> Command {
        v.items
            .iter()
            .find_map(|item| match item {
                VintageItem::Row(row) if row.name == name => Some(row.command),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no row {name} in {v:?}"))
    }

    #[test]
    fn new_game_cycles_verified_modules_and_remembers_an_empty_slot() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(
            Preferences {
                opponent: Opponent::Vintage,
                vintage: "mm4".into(),
                ..Default::default()
            },
            vec![Opponent::Vintage],
            1,
        );
        ui.set_vintages(vec!["mm4".into()]);
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenNewGame, t);
        assert!(new_game(&s, &ui).program_module.is_empty());
        ui.set_vintage_modules(vec![
            VintageModule {
                host: "mm4",
                set: "hg440",
                name: "HG 440",
                automatic: true,
            },
            VintageModule {
                host: "mm5",
                set: "hg550",
                name: "HG 550",
                automatic: true,
            },
        ]);
        assert!(new_game(&s, &ui).program_module.contains("HG 440"));
        ui.apply(&mut s, Command::NextVintageModule, t);
        assert_eq!(
            new_game(&s, &ui).program_module,
            text::vintage_no_module(EN)
        );
        assert_eq!(ui.preferences().vintage_module, "auto");
        ui.apply(&mut s, Command::Start, t);
        assert_eq!(ui.preferences().vintage_module, "none");
        ui.apply(&mut s, Command::OpenNewGame, t);
        ui.apply(&mut s, Command::NextVintageModule, t);
        assert!(new_game(&s, &ui).program_module.contains("HG 440"));
        ui.apply(&mut s, Command::Start, t);
        assert_eq!(ui.preferences().vintage_module, "hg440");
    }

    #[test]
    fn the_vintage_opponent_shows_its_program_on_a_card_that_opens_the_picker() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(
            Preferences::default(),
            vec![Opponent::HumanLike, Opponent::Vintage],
            1,
        );
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenNewGame, t);
        let v = new_game(&s, &ui);
        assert_eq!((v.program.as_str(), v.machine.is_none()), ("", true));
        assert!(v.opponents[2].enabled && !v.opponents[1].enabled);
        ui.apply(&mut s, Command::Opponent(Opponent::Vintage), t);
        let v = new_game(&s, &ui);
        let card = v.machine.expect("the machine's card");
        assert_eq!(
            (card.name.as_str(), card.detail.as_str(), card.elo.as_str()),
            ("Turochamp", "1948 · A. Turing, D. Champernowne", "")
        );
        assert_eq!(
            (card.side, card.command),
            (RowSide::More, Command::OpenVintagePicker)
        );
        assert_eq!(v.program_level, "", "Turochamp has no levels");
        assert_eq!(v.program_note, text::vintage_about(EN, "turochamp"));

        // Nothing chosen yet: the picker opens on the Strength tab; the Recent tab says why.
        ui.apply(&mut s, Command::OpenVintagePicker, t);
        let p = picker(&s, &ui);
        assert!(p.tabs[1].selected);
        assert_eq!(
            (p.title, p.status),
            (text::vintage(EN), text::on_card(EN, 2))
        );
        ui.apply(&mut s, Command::VintageTab(VintageTab::Recent), t);
        assert_eq!(
            picker(&s, &ui).items,
            [VintageItem::Note(text::no_recent(EN))]
        );
        ui.apply(&mut s, Command::VintageTab(VintageTab::Strength), t);
        let command = row_command(&picker(&s, &ui), "MicroChess");
        let applied = ui.apply(&mut s, command, t);
        assert!(
            applied.preferences_changed,
            "the recent ones are kept at once"
        );
        let v = new_game(&s, &ui);
        assert_eq!(v.machine.map(|m| m.name), Some("MicroChess".to_string()));
        assert_eq!(
            (v.program_level, v.program_pace),
            (
                text::level_number(EN, 3),
                text::vintage_pace(EN, Pace::Move(100))
            )
        );
        for _ in 0..3 {
            ui.apply(&mut s, Command::Weaker, t);
        }
        let v = new_game(&s, &ui);
        assert_eq!(
            (v.program_level, v.program_pace),
            (
                text::level_number(EN, 1),
                text::vintage_pace(EN, Pace::Move(3))
            )
        );
        let applied = ui.apply(&mut s, Command::Start, t);
        assert!(applied.preferences_changed);
        let prefs = ui.preferences();
        assert_eq!(prefs.opponent, Opponent::Vintage);
        assert_eq!(
            (prefs.vintage.as_str(), prefs.vintage_level),
            ("microchess", 1)
        );
        assert_eq!(prefs.vintage_recent, ["microchess"]);
    }

    /// Back goes up a level: a program's versions, a maker's programs, the tabs, New game.
    /// A star is kept even when no game starts.
    #[test]
    fn the_picker_goes_back_a_level_at_a_time() {
        let mut s = Session::new(Settings::default());
        let prefs = Preferences {
            opponent: Opponent::Vintage,
            vintage: "mm4".into(),
            vintage_recent: vec!["mm4".into()],
            ..Preferences::default()
        };
        let mut ui = Ui::new(prefs, vec![Opponent::Vintage], 1);
        ui.set_vintages(
            VINTAGE
                .iter()
                .map(std::string::ToString::to_string)
                .collect(),
        );
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenNewGame, t);
        ui.apply(&mut s, Command::OpenVintagePicker, t);
        let p = picker(&s, &ui);
        assert!(p.tabs[0].selected, "on the Recent tab");
        let mm4 = femtochess_core::vintage::PROGRAMS
            .iter()
            .position(|p| p.set == "mm4")
            .expect("MM IV");
        let applied = ui.apply(&mut s, Command::ToggleFavourite(mm4), t);
        assert!(applied.preferences_changed);
        assert_eq!(ui.preferences().vintage_favourites, ["mm4"]);

        ui.apply(&mut s, Command::VintageTab(VintageTab::Maker), t);
        let command = row_command(&picker(&s, &ui), "Mephisto");
        ui.apply(&mut s, command, t);
        let p = picker(&s, &ui);
        assert_eq!(
            (p.screen, p.title.as_str()),
            (VintageScreen::Maker, "Mephisto")
        );
        let command = row_command(&p, "MM IV TurboKit");
        ui.apply(&mut s, command, t);
        let p = picker(&s, &ui);
        assert_eq!(
            (p.screen, p.title.as_str()),
            (VintageScreen::Versions, "MM IV")
        );
        ui.apply(&mut s, Command::CloseVintagePicker, t);
        assert_eq!(picker(&s, &ui).screen, VintageScreen::Maker);
        ui.apply(&mut s, Command::CloseVintagePicker, t);
        let p = picker(&s, &ui);
        assert!(p.screen == VintageScreen::Tabs && p.tabs[2].selected);
        ui.apply(&mut s, Command::CloseVintagePicker, t);
        new_game(&s, &ui);

        // A version chosen: back on New game with it.
        ui.apply(&mut s, Command::OpenVintagePicker, t);
        ui.apply(&mut s, Command::VintageTab(VintageTab::Strength), t);
        let p = picker(&s, &ui);
        ui.apply(&mut s, row_command(&p, "MM IV TurboKit"), t);
        let command = row_command(&picker(&s, &ui), "MM IV");
        ui.apply(&mut s, command, t);
        let v = new_game(&s, &ui);
        assert_eq!(v.machine.map(|m| m.name), Some("MM IV".to_string()));
        ui.apply(&mut s, Command::CloseNewGame, t);
        assert_eq!(ui.preferences().vintage_favourites, ["mm4"], "kept");
    }

    /// Every vintage program has its own name and, but Turochamp, its levels.
    #[test]
    fn every_vintage_program_has_a_name_and_levels() {
        let text = |set| (text::vintage_name(set), text::vintage_about(EN, set));
        let turochamp = text("turochamp");
        for program in &VINTAGE[1..] {
            assert_ne!(text(program), turochamp, "{program} has no name");
            assert!(
                !vintage_levels(program).is_empty(),
                "{program} has no levels"
            );
        }
    }

    #[test]
    fn a_machine_without_its_rom_is_offered_greyed_and_cannot_start() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(
            Preferences::default(),
            vec![Opponent::HumanLike, Opponent::Vintage],
            1,
        );
        // Only MM V's ROM on the card.
        ui.set_vintages(
            ["turochamp", "microchess", "mm5"]
                .map(String::from)
                .to_vec(),
        );
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenNewGame, t);
        ui.apply(&mut s, Command::Opponent(Opponent::Vintage), t);
        ui.apply(&mut s, Command::OpenVintagePicker, t);
        ui.apply(&mut s, Command::VintageTab(VintageTab::Maker), t);
        let command = row_command(&picker(&s, &ui), "Mephisto");
        ui.apply(&mut s, command, t);
        // MM V, then the others greyed.
        let p = picker(&s, &ui);
        let rows: Vec<&VintageRow> = p
            .items
            .iter()
            .filter_map(|item| match item {
                VintageItem::Row(row) => Some(row),
                _ => None,
            })
            .collect();
        assert_eq!((rows[0].name.as_str(), rows[0].missing), ("MM V", false));
        assert!(rows[1..].iter().all(|r| r.missing));
        ui.apply(&mut s, row_command(&p, "Rebel 5.0"), t);
        let v = new_game(&s, &ui);
        let card = v.machine.expect("the machine's card");
        assert_eq!((card.name.as_str(), card.missing), ("Rebel 5.0", true));
        assert!(v.program_missing && !v.can_start);
        assert_eq!(v.program_note, text::rom_missing(EN));
        assert_eq!(v.program_level, "", "no level without the program");
        let applied = ui.apply(&mut s, Command::Start, t);
        assert!(!applied.preferences_changed && applied.effects.is_empty());
        new_game(&s, &ui);
        assert!(
            ui.preferences().vintage_recent.is_empty(),
            "not among the recent ones"
        );
    }

    /// A vintage game's clocks are its machine's, from its level: a time a move, a game, a
    /// number of moves in a time; the cadence chosen for the other opponents is kept.
    #[test]
    fn a_vintage_game_keeps_its_machines_clocks() {
        let minutes = |m: u64| Duration::from_secs(m * 60);
        let cases = [
            ("mm5", 1, Cadence::MoveTime(Duration::from_secs(5))),
            (
                "mm5",
                7,
                Cadence::Game(TimeControl {
                    base: minutes(5),
                    increment: Duration::ZERO,
                }),
            ),
            (
                "mm4a",
                11,
                Cadence::Tournament {
                    moves: 40,
                    base: minutes(120),
                    then: minutes(120),
                    increment: Duration::ZERO,
                },
            ),
        ];
        for (program, level, expected) in cases {
            let prefs = Preferences {
                opponent: Opponent::Vintage,
                vintage: program.to_string(),
                vintage_level: level,
                ..Preferences::default()
            };
            let chosen = prefs.cadence;
            let mut s = Session::new(Settings::default());
            let mut ui = Ui::new(prefs, vec![Opponent::HumanLike, Opponent::Vintage], 1);
            ui.set_vintages(
                ["turochamp", "microchess", program]
                    .map(String::from)
                    .to_vec(),
            );
            let t = Duration::ZERO;
            ui.apply(&mut s, Command::OpenNewGame, t);
            ui.apply(&mut s, Command::Start, t);
            assert_eq!(s.settings().cadence, expected, "{program} level {level}");
            assert_eq!(ui.preferences().cadence, chosen, "the chosen cadence kept");
        }
    }

    #[test]
    fn the_strong_opponent_is_gaia_at_full_strength() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(
            Preferences::default(),
            vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage],
            1,
        );
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenNewGame, t);
        ui.apply(&mut s, Command::Opponent(Opponent::Strong), t);
        let before = ui.draft.clone();
        // Nothing to change: no level, no Elo, no other program.
        for c in [
            Command::Weaker,
            Command::Stronger,
            Command::OpenVintagePicker,
        ] {
            ui.apply(&mut s, c, t);
        }
        assert_eq!(ui.draft, before);
        let View::NewGame(v) = view(&s, &ui, "Gaia", t) else {
            panic!("new game")
        };
        assert!(v.opponents[1].selected && v.opponents[1].enabled);
        assert_eq!(v.program, "Gaia");
        assert_eq!(v.program_detail, text::gaia_about(EN));
        assert_eq!((v.program_level.as_str(), v.machine), ("", None));
        assert!(v.can_start);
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
        // The clock screen: a tournament.
        ui.apply(&mut s, Command::OpenClock, t(50));
        ui.apply(&mut s, Command::ClockMode(1), t(51));
        let View::Clock(c) = view(&s, &ui, "Maia", t(51)) else {
            panic!("clock view")
        };
        assert_eq!((c.tiles.len(), c.columns), (9, 3));
        assert_eq!(
            (c.tiles[6].label.as_str(), c.tiles[6].sub.as_str()),
            ("40/90'", "+30' · +30s")
        );
        ui.apply(&mut s, Command::PickClock(6), t(52));
        let View::NewGame(v) = view(&s, &ui, "Maia", t(60)) else {
            panic!("new game view")
        };
        assert_eq!(
            (v.elo.as_str(), v.time_control.as_str()),
            ("1100", "40/90+30")
        );
        let tournament = CADENCES[1][6];
        assert_eq!(v.clock_label, cadence::summary(EN, tournament).0);
        assert!(
            v.opponents[0].selected && !v.opponents[1].enabled,
            "strong is not available"
        );
        assert!(v.colors[2].selected);

        let applied = ui.apply(&mut s, Command::Start, t(70));
        assert!(applied.preferences_changed);
        assert_eq!(s.human(), Color::Black);
        assert_eq!(s.settings().cadence.text(), "40/90/30+30");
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
        assert_eq!(
            v.message,
            text::position_error(EN, PositionErrorKinds::PAWNS_ON_BACKRANK)
        );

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
        let account = |ui: &mut Ui, s: &mut Session, a: Account| {
            ui.on_lichess(s, LichessEvent::Account(a), t).online
        };
        account(&mut ui, &mut s, Account::SignedOut);
        ui.apply(&mut s, Command::OpenNewGame, t);
        let View::NewGame(n) = view(&s, &ui, "Maia", t) else {
            panic!("new game")
        };
        assert_eq!(n.online, "Lichess");

        // Signed out, the screen starts a sign-in at once.
        let applied = ui.apply(&mut s, Command::OpenLichess, t);
        assert_eq!(applied.online, [OnlineRequest::SignIn(EN)]);
        account(
            &mut ui,
            &mut s,
            Account::Waiting {
                qr_text: "HTTP://192.168.1.20:8645/K7QX2M".into(),
                address: "http://192.168.1.20:8645/K7QX2M".into(),
            },
        );
        let View::Lichess(l) = view(&s, &ui, "Maia", t) else {
            panic!("lichess")
        };
        let qr = l.qr.expect("a QR code");
        assert_eq!(
            qr.size, 25,
            "a version 2 code: big modules on a small screen"
        );
        assert_eq!(qr.dark.len(), 25 * 25);
        assert_eq!(l.address, text::or_open(EN, "192.168.1.20:8645/K7QX2M"));
        assert_eq!(l.action, None);
        assert!(
            ui.apply(&mut s, Command::LichessAction, t)
                .online
                .is_empty()
        );

        // Leaving while waiting cancels; back on the New game screen.
        let applied = ui.apply(&mut s, Command::CloseLichess, t);
        assert_eq!(
            applied.online,
            [OnlineRequest::CancelSignIn, OnlineRequest::Listen(false)]
        );
        assert!(matches!(view(&s, &ui, "Maia", t), View::NewGame(_)));

        // Signed in on that screen: on to the lobby.
        ui.apply(&mut s, Command::OpenLichess, t);
        let online = account(
            &mut ui,
            &mut s,
            Account::SignedIn {
                user: "Tester".into(),
            },
        );
        assert_eq!(online, [OnlineRequest::Listen(true)]);
        assert!(matches!(view(&s, &ui, "Maia", t), View::Lobby(_)));

        // The account, from the lobby: the button signs out.
        ui.apply(&mut s, Command::OpenLichessAccount, t);
        let View::Lichess(l) = view(&s, &ui, "Maia", t) else {
            panic!("lichess")
        };
        assert_eq!(
            (l.status, l.headline.as_str()),
            (text::signed_in(EN), "Tester")
        );
        assert_eq!(
            ui.apply(&mut s, Command::LichessAction, t).online,
            [OnlineRequest::SignOut]
        );
        assert_eq!(
            ui.apply(&mut s, Command::CloseLichess, t).online,
            [OnlineRequest::Listen(false)]
        );
    }
}
