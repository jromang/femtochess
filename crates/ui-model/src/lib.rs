//! What the screens show, computed from the play session.
//!
//! Front-ends (the touch GUI, the "Pico" front-end, the simulator) draw a [`View`] and send
//! [`Command`]s; they hold no game logic.

use std::time::Duration;

use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::{Effect, Session};
use femtochess_core::standing::Standing;
use femtochess_platform::{Capabilities, Part};
use femtochess_random::Xorshift64;

pub mod text;
pub mod tutor;

mod analysis;
mod battery;
mod board;
mod board_command;
mod books;
mod cadence;
mod card;
mod command;
mod computers;
mod connections;
pub use connections::ConnectionChange;
mod custom;
mod device;
mod gaia;
mod game;
mod games;
mod home;
mod host;
mod lichess;
mod more;
mod navigation;
mod new_game;
mod online;
mod panel;
mod phone;
mod players;
mod preferences;
mod profiles;
mod puzzles;
mod rating;
mod recovery;
mod repertoire;
#[cfg(feature = "samples")]
pub mod samples;
mod settings;
mod setup;
mod sharing;
mod spoken;
mod time;
mod training;
mod updates;
mod view;
pub use femtochess_engines::panel::Display as PanelDisplay;
pub use panel::{PanelAction, PanelView};
mod vintage;
mod voice;
mod wifi;

pub use analysis::{AnalysisLine, AnalysisView, eval_text, white_share};
pub use board::{BoardView, CorrectionLine, Mark, PieceView, SquareView, figurine};
pub use books::BooksView;
pub use cadence::{ClockTile, ClockView};
pub use command::Command;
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
pub use gaia::{TreeFor, TreeNews, TreeRequest};
pub use game::{
    EngineMoveView, FixView, GameView, InterruptedView, MORE, MenuIcon, MenuRow, PlayerLine,
    format_clock,
};
pub use games::{Entry, GamesNews, GamesRequest, GamesTab, GamesView, ReplayView, Tone};
pub use home::{HomeTile, HomeView, SetUpView};
pub use host::{
    EngineNews, Found, HostEffect, HostEvent, NetworkNews, PhoneNews, ProfileNews, Restored,
    UpdateNews, WebNews,
};
pub use new_game::NewGameView;
pub use online::{AiView, ChallengeView, LichessView, LobbyView, OnlineTags, SeekingView, Tile};
pub use phone::PhoneView;
pub use players::{LocalPlayer, LocalPlayers, PlayerId, PlayerStatus, Score as PlayerScore};
pub use sharing::BroadcastStatus;
pub use sharing::{ReadError as ShareReadError, ShareMode, ShareNews, ShareSetting};
pub const LOCAL_SITE: &str = "FemtoChess";
pub use profiles::{MAX_PROFILES, PlayingProfile, ProfileNameView, ProfileTouch, profile_name};
pub use rating::{PlayerRating, RatingSource, RatingView, Told, WhoView, lichess_pool};
pub use repertoire::{
    BookNews, BookRequest, Opened, RepertoireNews, RepertoireRequest, RepertoireTab,
};
pub use settings::{CardVoice, RowKind, SettingsRow, SettingsView, SoundView};
pub use setup::SetupView;
pub use spoken::{Aloud, Listening, SayingsView, TalkView, VoiceNews};
pub use time::{Light, RestView, SetTimeView, StatusBar, TimeField, TimeZoneView};
pub use training::{TrainingChoice, TrainingView};
pub use tutor::TutorView;
pub use updates::{UpdateRow, UpdatesView, installing_view};
pub use view::{Action, Choice, Qr, View, view};
pub use vintage::{
    RowSide, VintageItem, VintageModule, VintageRow, VintageScreen, VintageTab, VintageView,
};
pub use voice::{HeardLine, HeardMark, VoiceTouch, VoiceView};
pub use wifi::{WebAccess, WifiView};

use card::Card;
use command::{HostCommand, Of};
use computers::Computers;
use gaia::Watched;
use home::HomeAt;
use lichess::Lichess;
use navigation::{Asked, Cover, GamePage, HomePage, Root, Stack, Touch};
use profiles::Profiles;
use time::TimeState;
use updates::Updates;
use wifi::Network;

/// What a command changed: the host gets it as [`HostEffect`]s.
#[derive(Debug, Default)]
pub(crate) struct Applied {
    player: Option<LocalPlayer>,
    sharing: Option<ShareSetting>,
    web_access: Option<WebAccess>,
    pub(crate) effects: Vec<Effect>,
    /// The preferences changed: save them and apply them (engine level, sounds).
    pub(crate) preferences_changed: bool,
    /// For the network side.
    pub(crate) online: Vec<OnlineRequest>,
    /// For the Wi-Fi.
    pub(crate) wifi: Vec<WifiRequest>,
    /// For the computers of the network.
    pub(crate) computers: Vec<ComputerRequest>,
    /// Say a sample move with the voice.
    pub(crate) try_voice: bool,
    /// The board asked to be switched off or restarted.
    pub(crate) power: Option<Power>,
    /// The next start is the voice recorder's (with `power`: a restart).
    pub(crate) voice_recorder: bool,
    /// The time set by hand, for the wall clock: seconds since 1970, UTC.
    pub(crate) set_clock: Option<u64>,
    /// For the card: its answer is [`HostEvent::Tree`].
    pub(crate) tree: Option<TreeRequest>,
    /// For the card: its answer is [`HostEvent::Puzzle`].
    pub(crate) puzzle: Option<femtochess_puzzles::Request>,
    /// For the updates' service.
    pub(crate) update: Vec<UpdateRequest>,
    /// The player said yes to the firmware downloaded: install it, then restart.
    pub(crate) install: bool,
    /// For the card: its answer is [`HostEvent::Games`].
    pub(crate) games: Option<GamesRequest>,
    /// The player's progress in the puzzles changed: keep it ([`Ui::puzzle_progress`]).
    pub(crate) puzzles_changed: bool,
    /// For the card: its answer is [`HostEvent::Repertoire`].
    pub(crate) repertoire: Option<RepertoireRequest>,
    /// For the card: its answer is [`HostEvent::Book`].
    pub(crate) book: Option<BookRequest>,
    /// The player's progress in their openings changed: keep it ([`Ui::repertoires`]).
    pub(crate) repertoires_changed: bool,
    /// The player's rating by their games changed: keep it ([`Ui::estimate`]).
    pub(crate) estimate_changed: bool,
    /// Who played the game over changed: save it again.
    pub(crate) save_again: bool,
    /// For the microphones: their answer is [`HostEvent::Voice`].
    pub(crate) listening: Option<Listening>,
    /// What the player asked to hear.
    pub(crate) aloud: Option<Aloud>,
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
    Lost(femtochess_core::eboard::Lost),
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

/// The screens' own state.
#[derive(Clone, Debug)]
pub struct Ui {
    battery: femtochess_platform::battery::Battery,
    prefs: Preferences,
    /// The screens: what is under them all, those open, what covers them, and what the last
    /// touch opened over the one that shows.
    root: Root,
    stack: Stack,
    cover: Cover,
    asked: Asked,
    /// The board has been read once: its first reading leaves Home where it is.
    board_read: bool,
    /// Gaia analyses for Home's Analyse: the preferences keep their mode, which the session
    /// takes again on Home.
    analysing_once: bool,
    /// Short news of the screens' own (a book chosen on the board, a release found), and until
    /// when.
    notice: Option<(String, Duration)>,
    /// After a crash: what Home says once that news is over.
    crash_news: recovery::News,
    /// What the device has: what needs a part it lacks is greyed or hidden.
    capabilities: Capabilities,
    card: Card,
    network: Network,
    computers: Computers,
    connection_change: Option<connections::Pending>,
    lichess: Lichess,
    sharing: sharing::Sharing,
    gaia: Watched,
    /// The tutor's verdicts on the game's moves, and its screen.
    tutor: tutor::Tutor,
    rating: Standing,
    /// The player's progress in the card's puzzles, and in their openings.
    progress: Option<femtochess_core::puzzle::Progress>,
    repertoires: femtochess_core::repertoire::Progress,
    profiles: Profiles,
    players: Option<LocalPlayers>,
    /// The voice commands.
    spoken: spoken::Spoken,
    /// The wall clock's time, and the clock at rest's delays.
    time: TimeState,
    /// The firmware's version and its updates.
    updates: Updates,
    random: Xorshift64,
}

impl Ui {
    /// `available`: the opponents this board can offer now.
    pub fn new(prefs: Preferences, available: Vec<Opponent>, seed: u64) -> Ui {
        Ui {
            prefs,
            // At start, before any game.
            root: Root {
                home: Some((HomeAt::default(), HomePage::Tiles)),
                game: GamePage::Board,
            },
            stack: Stack::default(),
            cover: Cover::default(),
            asked: Asked::default(),
            board_read: false,
            analysing_once: false,
            notice: None,
            crash_news: recovery::News::default(),
            capabilities: device::everything(),
            card: Card::new(available),
            network: Network::default(),
            computers: Computers::default(),
            connection_change: None,
            lichess: Lichess::default(),
            sharing: sharing::Sharing::default(),
            gaia: Watched::default(),
            tutor: tutor::Tutor::default(),
            rating: Standing::default(),
            progress: None,
            repertoires: femtochess_core::repertoire::Progress::default(),
            profiles: Profiles::default(),
            players: None,
            spoken: spoken::Spoken::default(),
            time: TimeState::default(),
            battery: femtochess_platform::battery::Battery::Absent,
            updates: Updates::default(),
            random: Xorshift64::new(seed),
        }
    }

    /// Applies a command to the screens and the session; one that needs a part the device lacks
    /// does nothing (its entry is greyed).
    pub(crate) fn apply(
        &mut self,
        session: &mut Session,
        command: Command,
        now: Duration,
    ) -> Applied {
        let mut touch = Touch {
            session,
            now,
            asked: Asked::Nothing,
            applied: Applied::default(),
        };
        if command
            .needs()
            .is_some_and(|part| self.missing(part).is_some())
        {
            return touch.applied;
        }
        // What the last touch had opened closes, whatever this one is.
        if self.connection_pending(touch.session, now) {
            return self.answer_connection(command);
        }
        self.connection_change = None;
        touch.asked = std::mem::take(&mut self.asked);
        let command = command.of();
        if !matches!(command, Of::Talk(_)) {
            touch.applied.listening = self.end_talk();
        }
        match command {
            Of::Talk(command) => self.talk_command(command, &mut touch),
            Of::Open(command) => self.open(command, &mut touch),
            Of::Root(command) => self.root_command(command, &mut touch),
            Of::Game(command) => self.game_command(command, &mut touch),
            Of::NewGame(command) => self.new_game_command(command, &mut touch),
            Of::Picker(command) => self.picker_command(command, &mut touch),
            Of::Clock(command) => self.clock_command(command),
            Of::Custom(command) => self.custom_command(command, &mut touch),
            Of::Setup(command) => self.setup_command(command, &mut touch),
            Of::Lichess(command) => self.lichess_command(command, &mut touch),
            Of::Online(command) => self.online_command(command, &mut touch),
            Of::Page(command) => self.page_command(command, &mut touch),
            Of::SetTime(command) => self.set_time_command(command, &mut touch),
            Of::Preference(command) => self.preference_command(command, &mut touch),
            Of::Rating(command) => self.rating_command(command, &mut touch),
            Of::Network(command) => self.network_command(command, &mut touch),
            Of::Update(command) => self.update_command(command, &mut touch),
            Of::Games(command) => self.games_command(command, &mut touch),
            Of::Replay(command) => self.replay_command(command, &mut touch),
            Of::Puzzle(command) => self.puzzle_command(command, &mut touch),
            Of::Opening(command) => self.opening_command(command, &mut touch),
            // The application's own.
            Of::Host(
                HostCommand::SaveProfile
                | HostCommand::ToggleWeb
                | HostCommand::Wake
                | HostCommand::OpenPanel
                | HostCommand::Panel(_),
            ) => {}
        }
        touch.applied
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

    /// The latest notice, while it is fresh.
    pub fn notice(&self, now: Duration) -> Option<&str> {
        self.notice
            .as_ref()
            .filter(|(_, until)| now < *until)
            .map(|(text, _)| text.as_str())
            .or_else(|| self.crash_news.at(now))
    }

    pub fn preferences(&self) -> &Preferences {
        &self.prefs
    }

    /// Says on Home that files of the player's were damaged: `copies` are kept beside them.
    pub(crate) fn kept_aside(&mut self, copies: &[String], now: Duration) {
        let Some(first) = copies.first() else {
            return;
        };
        // One line for a name: the log has them all, with their folders.
        let name = first.rsplit('/').next().unwrap_or(first);
        let shown = match copies.len() {
            1 => name.to_string(),
            all => format!("{name} +{}", all - 1),
        };
        let notice = text::files_damaged(self.language(), &shown);
        self.notice = Some((notice, now + updates::NEWS));
    }
}
