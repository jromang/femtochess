//! FemtoChess itself, the same on every board and in the simulator: the e-board's events and the
//! screen's touches given to the session; the engines (Maia, Gaia, the vintage machines, the
//! computers of the network), their books and the endgame tables; voices and sounds; the
//! preferences, the games and the game in progress kept; Lichess, Wi-Fi and the computers of the
//! network, each on its own thread.
//!
//! The application knows the hardware only through the [`femtochess_platform`] traits, which a
//! host hands it as [`Parts`], with the [`Capabilities`] it declares: what a board lacks is left
//! out (no e-board link: the board is lost from the start; no loudspeaker: silence; no Wi-Fi: no
//! Lichess, no computers of the network), and the screens grey what needs it, with the reason.
//! The preferences that need it are kept as they are, unused, for another device or for when it
//! comes ([`App::set_capabilities`]: Wi-Fi up late). The host runs it from its own loop:
//!
//! - [`App::new`] reads the card and builds the first engine;
//! - [`screen`] connects the device's window: its touches become [`App::command`]s;
//! - each tick (every 50 ms), [`App::tick`] feeds what arrived and lets time pass, then
//!   [`App::draw`] shows the view on the screen; the host draws the window when it changed;
//! - [`App::power_due`] says when the player switched the board off or restarted it (or said yes
//!   to an update), and [`App::close`] saves the game in progress before.
//!
//! **Updates** (#58): with Wi-Fi up, out of a game, the application looks for a release once a
//! day ([`Updates`]), and Settings › Updates looks at once; every download and every install waits
//! for the player's yes (`femtochess_update`). The card's new files are used from the next start;
//! a new firmware is installed as the board restarts ([`femtochess_platform::Update`]), which, on
//! its first start, the application confirms after [`CONFIRM_AFTER`], and says once that it was
//! updated.
//!
//! The simulator calls it from Slint's event loop, a board from its own.

mod activity;
mod board_io;
mod clocks;
mod engines;
mod games;
mod journal;
mod kept;
mod makers;
mod news;
mod phone;
mod profiles;
mod records;
mod repertoires;
mod replies;
mod request;
mod rom_cache;
mod roster;
mod saved;
mod searches;
mod services;
mod sound;
mod start;
mod tutor;
mod updates;
mod variations;
mod view;
mod web;

pub use femtochess_tablebase::{ListFolder, Listed};
pub use rom_cache::RomDirectory;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use femtochess_audio::Level;
use femtochess_audio::voice;
use femtochess_core::game::GameEnd;
use femtochess_core::preferences;
use femtochess_core::reader::{BoardEvent, BoardRequest};
use femtochess_core::session::{Effect, Session};
use femtochess_lichess::service::Service as Lichess;
use femtochess_platform::{
    AudioOut, BleUart, Capabilities, Http, LocalNetwork, Part, Recovery, Secrets, Store, Threads,
    Update, Uptime, WallClock, Wifi,
};
use femtochess_ui::{DeviceWindow, Screen};
use femtochess_ui_model::{Applied, Command, LinkStatus, Power, Ui};
use log::{info, warn};

use activity::Activity;
use board_io::BoardIo;
use clocks::Clocks;
pub use engines::engine_limits;
pub use femtochess_storage::{FolderFiles, FreeSpace, Storage};
use journal::log_announcement;
pub use makers::{MaiaWeights, MakeGaia, MakeMaia, Makers};
pub use news::NewsFrom;
use phone::Phone;
use records::Records;
use replies::Answers;
use roster::EngineRoster;
use services::Services;
use sound::Sound;
use updates::UpdateFlow;

/// How often the host feeds the session and redraws the screen.
pub const TICK: Duration = Duration::from_millis(50);
/// The least time between the opponent's search and its answer: an engine that answers at once
/// looks like it thinks.
pub const MIN_THINKING: Duration = Duration::from_millis(800);
/// How long the switch-off or restart notice stays before the board does it.
pub const POWER_DELAY: Duration = Duration::from_millis(1500);
/// How long the application runs on a new firmware's first start before it confirms it works.
pub const CONFIRM_AFTER: Duration = Duration::from_secs(30);
/// The store's key that makes the next start the voice recorder's (`crates/voice-recorder`, #104).
pub const VOICE_KEY: &str = "voice";

/// How the host runs the application.
#[derive(Clone, Debug, Default)]
pub struct Config {
    /// A scripted run (the simulator's demos): no waiting for a human's time or a machine's, no
    /// game in progress offered or kept, the card and the secrets left as they were found, no
    /// computer of the network, no Wi-Fi network remembered.
    pub scripted: bool,
    /// The seed of the engines' and the screens' chance (Maia's moves, the books' choices).
    pub seed: u64,
    /// What the screen says of the e-board until it answers ("Waiting for the board on…").
    pub link_status: LinkStatus,
    /// Where else Maia's weights may be, after the card's `engines/maia3/`.
    pub maia_dir: Option<PathBuf>,
    /// Maia's networks in int8 (#155): a board's whose kernels compute them (the CoreP4X's PIE).
    /// Maia-3 5M is then `maia3-5m-int8` by default, and a network named in f32 (`maia3-5m`) is
    /// read in int8 too: from its int8 file, else from its f32 file quantized while it is read.
    /// `false`: the networks as they are named, Maia-3 5M in f32 by default (the simulator's, and
    /// the reference's).
    pub maia_int8: bool,
    /// A fast FAT directory listing when the board supplies one.
    pub rom_directory: Option<fn() -> Option<RomDirectory>>,
    /// The same for any folder: the endgame tables' ([`ListFolder`]).
    pub list_folder: Option<ListFolder>,
    /// What builds Maia and Gaia.
    pub makers: Makers,
    pub overrides: Overrides,
    pub updates: Updates,
    /// The start before this one crashed: what Home says of it, and whether this one leaves the
    /// card's content out.
    pub recovery: Option<Recovery>,
    /// The port FemtoChess Web listens on: none, [`femtochess_web::PORT`]; 0, any free one.
    pub web_port: Option<u16>,
}

/// Where the releases come from, and whether the application looks for them by itself.
#[derive(Clone, Debug)]
pub struct Updates {
    pub source: femtochess_update::Source,
    /// Once a day by itself, with Wi-Fi up and out of a game (the boards'); else only from
    /// Settings › Updates (the simulator's scripted runs, but the updates' own).
    pub automatic: bool,
}

impl Default for Updates {
    fn default() -> Updates {
        Updates {
            source: femtochess_update::Source::default(),
            automatic: true,
        }
    }
}

/// What the host forces over the preferences (the simulator's command line).
#[derive(Clone, Debug, Default)]
pub struct Overrides {
    /// `provisional`, a Maia-3 model name (`maia3-5m`, `maia3-23m`; in int8 `maia3-5m-int8`,
    /// its file or its f32 one quantized at load), a weights file, `gaia`, or a vintage program.
    pub engine: Option<String>,
    /// Maia's Elo at start-up.
    pub elo: Option<u32>,
    /// The sounds' level, until the end.
    pub sounds: Option<Level>,
    /// The voice (`None`: silent), until one is chosen on the screen.
    pub voice: Option<Option<String>>,
    /// An opening book file, until one is chosen on the screen or the board.
    pub book: Option<PathBuf>,
    /// The delay before the clock at rest, over the preferences' (a scripted run's, to show it).
    pub rest_after: Option<Duration>,
    /// The screens' language at start-up, over the preferences' (a scripted run's in each); the
    /// voice follows it.
    pub language: Option<femtochess_ui_model::Language>,
}

/// Opens the loudspeaker, when the sounds are on at start-up.
pub type OpenSpeaker = Box<dyn FnOnce() -> Result<Box<dyn AudioOut>, String>>;

/// The hardware, as the platform's traits. What the [`Capabilities`] say a board lacks is not
/// used, given or not; and what is not given, the board lacks. The network's parts given without
/// Wi-Fi wait for it ([`App::set_capabilities`]).
pub struct Parts {
    pub capabilities: Capabilities,
    /// The SD card's root in the file system (`/sdcard` on a board, a folder on the PC). Gaia's
    /// network, the endgame tables and the ROM sets are opened by path; the rest goes through
    /// [`Files`].
    pub card: PathBuf,
    /// The game in progress, across a power cut (the NVS).
    pub store: Box<dyn Store>,
    /// The wall clock (UTC): the RTC and the system's time on a board.
    pub clock: Box<dyn WallClock>,
    /// The monotonic clock, which the games and the screens go by.
    pub uptime: Box<dyn Uptime>,
    /// Opens the secrets (each service holds its own).
    pub secrets: Box<dyn Fn() -> Box<dyn Secrets>>,
    /// Starts the engines' threads.
    pub threads: Arc<dyn Threads>,
    /// What the e-board's reader reports (`femtochess_core::reader`).
    pub board: Option<Receiver<BoardEvent>>,
    /// What the application asks of the e-board through its reader: the fields its lights show.
    pub board_requests: Option<Sender<BoardRequest>>,
    pub speaker: Option<OpenSpeaker>,
    /// The Bluetooth LE peripheral for the Pegasus emulation, when it is on.
    pub phone: Option<Box<dyn BleUart>>,
    pub network: Option<Network>,
    /// The card's free space, which the updates check before a download.
    pub free_space: Option<FreeSpace>,
    /// The firmware's version, its install and its confirmation: none, the application's own
    /// version, and no install.
    pub update: Option<Box<dyn Update>>,
}

impl std::fmt::Debug for Parts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Parts")
            .field("capabilities", &self.capabilities)
            .field("card", &self.card)
            .finish_non_exhaustive()
    }
}

/// HTTPS and local networking, with optional Wi-Fi configuration.
pub struct Network {
    pub wifi: Option<Box<dyn Wifi>>,
    /// Where the Wi-Fi set-up page listens (`femtochess_wifi::PORT` on a board).
    pub wifi_port: u16,
    pub http: Arc<dyn Http>,
    pub local: Arc<dyn LocalNetwork>,
}

impl std::fmt::Debug for Network {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Network")
            .field("wifi_port", &self.wifi_port)
            .finish_non_exhaustive()
    }
}

/// How long the start took, for the boards to tell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timings {
    /// The first engine started (a machine's ROM read…; Maia and Gaia go on being read on their
    /// thread).
    pub engine: Duration,
    /// The whole of [`App::new`]: the card read (the preferences, the openings, the opening
    /// tree, the books, the voices, the ROMs), the engine built, the services started.
    pub start: Duration,
}

/// The application: what it is made of, each part with its state and its rules, wired together.
pub struct App {
    session: Session,
    ui: Ui,
    roster: EngineRoster,
    answers: Answers,
    tutor: tutor::Runner,
    /// The player's files on the card, and the store.
    records: Records,
    clocks: Clocks,
    threads: Arc<dyn Threads>,
    sound: Sound,
    board: BoardIo,
    /// The Pegasus emulation, when it is on.
    phone: Option<Phone>,
    /// The network's services, off the screen's thread.
    services: Services,
    /// Optional local companion, disabled at boot.
    web: web::Companion,
    variations: variations::Explorer,
    /// What the device has, as the application uses it: as the host declares it, less the parts
    /// it did not give.
    capabilities: Capabilities,
    leaving: Option<Leaving>,
    timings: Timings,
    updates: UpdateFlow,
}

/// Switched off or restarted from the board: the host does it a moment later, its notice read.
#[derive(Clone, Copy, Debug)]
struct Leaving {
    power: Power,
    since: Duration,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("opponent", &self.roster.name())
            .field("timings", &self.timings)
            .finish_non_exhaustive()
    }
}

/// The device's screen in `window`, its touches given to `app` as commands.
pub fn screen(app: &Rc<RefCell<App>>, window: DeviceWindow) -> Screen {
    let app = app.clone();
    Screen::new(window, move |command| app.borrow_mut().command(command))
}

impl App {
    /// The time since the application started, the session's clock.
    pub fn now(&self) -> Duration {
        self.clocks.now()
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Touches that do not invoke a command (scrolling or holding a finger down)
    /// also count as activity. The two idle screens handle their own wake gestures.
    pub fn touch_activity(&mut self) {
        if !self.ui.resting() && !self.ui.screen_off() {
            self.ui.activity(self.now());
        }
    }

    pub fn ui(&self) -> &Ui {
        &self.ui
    }

    /// The Wi-Fi service, when the board has Wi-Fi: for a host that sets Wi-Fi up by other means
    /// too (the installer over USB, `femtochess_wifi::improv`), which sends it requests and reads
    /// its scans; its state is the screen's ([`Ui::wifi`]).
    pub fn wifi(&self) -> Option<&femtochess_wifi::service::Service> {
        self.services.wifi()
    }

    /// How long the start took.
    pub fn timings(&self) -> Timings {
        self.timings
    }

    /// What the device has, as the application uses it.
    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    /// The device's capabilities changed while it runs (its radio up late, or lost): the screens
    /// follow, with the reasons of what it lacks now. Wi-Fi's services start when it comes, with
    /// the network's parts given to [`App::new`], and what the preferences chose of the network
    /// (the computer in Gaia's place) is used again; without Wi-Fi, nothing is asked of them. The
    /// other parts stay as they were at the start, when their drivers' parts were taken or left.
    pub fn set_capabilities(&mut self, mut capabilities: Capabilities) {
        for part in Part::ALL.into_iter().filter(|&p| p != Part::Wifi) {
            capabilities.set(part, self.capabilities.has(part));
        }
        if capabilities.wifi
            && let Some(network) = self.services.waiting()
        {
            info!("Wi-Fi: its services start");
            match self.services.remote(network) {
                Ok(remote) => self.roster.set_remote(remote),
                Err(e) => warn!("the computers of the network: {e}"),
            }
            self.services.start(
                &mut self.updates,
                self.threads.as_ref(),
                self.records.files(),
            );
        }
        capabilities.wifi &= self.services.are_started();
        if capabilities == self.capabilities {
            return;
        }
        info!("capabilities: {capabilities:?}");
        self.roster.set_together(capabilities.maia_and_gaia);
        self.capabilities = capabilities.clone();
        self.ui.set_capabilities(capabilities);
        self.apply_preferences();
        // Gaia watching as the preferences say when it is there now, else only playing.
        let mode = if self.roster.engines().has_strong() {
            self.ui.preferences().mode
        } else {
            femtochess_core::commands::Mode::Normal
        };
        if self.session.mode() != mode {
            let effects = self.session.set_mode(mode, self.now());
            self.run(effects);
        }
    }

    fn activity(&self) -> Activity {
        Activity::of(&self.session, &self.ui)
    }

    /// Switched off or restarted from the board, its notice on the screen or not yet.
    pub fn power(&self) -> Option<Power> {
        self.leaving.map(|leaving| leaving.power)
    }

    /// Switched off or restarted from the board, its notice shown long enough: the host does it
    /// now ([`App::close`] first).
    pub fn power_due(&self) -> Option<Power> {
        self.leaving
            .filter(|leaving| self.now().saturating_sub(leaving.since) >= POWER_DELAY)
            .map(|leaving| leaving.power)
    }

    /// Saves the game in progress, as the application closes.
    pub fn close(&mut self) {
        if let Some(game) = self.session.game_in_progress() {
            self.save(&game);
        }
    }

    fn run(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Search {
                    id,
                    position,
                    history,
                    limits,
                } => self.search(id, position, history, limits),
                Effect::MoveNow => self.hurry_opponent(),
                Effect::CancelSearch => self.cancel_search(),
                Effect::Analyze {
                    id,
                    position,
                    history,
                } => self.analyze(id, position, history),
                Effect::StopAnalysis => self.stop_analysis(),
                Effect::Ponder {
                    id,
                    position,
                    history,
                } => self.ponder(id, position, history),
                Effect::Hint {
                    id,
                    position,
                    history,
                } => self.hint(id, position, history),
                Effect::Command(command) => {
                    let now = self.now();
                    let applied = self.ui.on_board_command(&mut self.session, command, now);
                    if applied.preferences_changed {
                        // The book chosen on the board wins over the overrides' from now on.
                        self.roster.book_chosen();
                    }
                    self.applied(applied);
                }
                Effect::SendMove(m) => {
                    if let Some(request) = self.ui.send_move(m) {
                        self.online(request);
                    }
                }
                // An aborted online game has nothing worth keeping.
                Effect::GameFinished(finished) if finished.end == Some(GameEnd::Aborted) => {}
                Effect::GameFinished(finished) => {
                    // Counted first: its record says who played, and their rating before it.
                    if self.ui.game_over(&self.session, &finished) {
                        self.save_estimate();
                        self.apply_maia();
                    }
                    self.save(&finished);
                }
                Effect::Persist(kept) => self.records.persist(kept.as_ref()),
                Effect::Announce(announcement) => {
                    log_announcement(&announcement);
                    let speak = self.ui.preferences().speak;
                    self.sound.announce(&announcement, speak);
                }
            }
        }
    }

    /// A request for Lichess, when the board has a network.
    fn online(&self, request: femtochess_lichess::service::Request) {
        if let Some(lichess) = self.services.lichess().filter(|_| self.capabilities.wifi) {
            lichess.send(request);
        }
    }

    /// A touch on the screen, as the model's command: it wakes the clock at rest first (a touch
    /// on the clock at rest only wakes it: [`Command::Wake`]).
    pub fn command(&mut self, command: Command) {
        if command == Command::ToggleWeb {
            self.toggle_web();
            return;
        }
        let now = self.now();
        self.ui.activity(now);
        if command == Command::SaveProfile {
            self.save_touch_profile();
            return;
        }
        let applied = self.ui.apply(&mut self.session, command, now);
        if applied.preferences_changed {
            // A voice or a book chosen on the screen wins over the overrides from now on.
            match command {
                Command::SetVoice(_) | Command::SetLanguage(_) => {
                    self.sound.voice_chosen();
                }
                Command::PickBook(_) => self.roster.book_chosen(),
                _ => {}
            }
        }
        self.applied(applied);
    }

    /// The preferences changed: applied, and kept.
    fn preferences_changed(&mut self) {
        self.apply_preferences();
        let text = self.ui.preferences().to_toml();
        self.records.keep(preferences::PATH, &text);
    }

    /// The wall clock's time, for the screens.
    fn show_time(&mut self) {
        let (seconds, source) = self.clocks.wall();
        self.ui.set_time(seconds, source);
    }

    /// What a command or a board command changed.
    fn applied(&mut self, applied: Applied) {
        if applied.voice_recorder
            && let Err(e) = self.records.ask_next_start(VOICE_KEY)
        {
            warn!("the voice recorder not asked for: {e}");
        }
        if let Some(power) = applied.power {
            let since = self.now();
            self.leaving = Some(Leaving { power, since });
        }
        // The time set by hand: the board's clock, and the screens at once.
        if let Some(seconds) = applied.set_clock {
            match self.clocks.set(seconds) {
                Ok(()) => info!("clock: set by hand"),
                Err(e) => warn!("clock: the time set by hand not kept: {e}"),
            }
            self.show_time();
        }
        // The preferences first: a new game's first search goes to its opponent, at its level.
        if self.ui.follow_level(&self.session) || applied.preferences_changed {
            self.preferences_changed();
        }
        self.run(applied.effects);
        for request in applied.online {
            self.online(request);
        }
        if let Some(wifi) = self.services.wifi().filter(|_| self.capabilities.wifi) {
            for request in applied.wifi {
                wifi.send(request);
            }
        }
        if let Some(computers) = self.services.computers().filter(|_| self.capabilities.wifi) {
            for request in applied.computers {
                computers.send(request);
            }
        }
        for request in applied.update {
            self.request_update(request);
        }
        // The install the player said yes to: its screen drawn first, then the install.
        if applied.install {
            self.updates.install_soon();
        }
        if applied.try_voice {
            self.sound.speak(voice::sample());
        }
        if applied.puzzles_changed {
            self.save_puzzles();
        }
        // The card's games, a few files at a time.
        let mut request = applied.games.filter(|_| self.records.has_card());
        while let Some(asked) = request {
            let news = games::answer(self.records.files_mut(), asked);
            request = self.ui.on_games(news);
        }
        // Their openings: a file is read whole.
        let mut request = applied.repertoire.filter(|_| self.records.has_card());
        while let Some(asked) = request {
            let news = repertoires::answer(self.records.files_mut(), asked);
            request = self.ui.on_repertoire(news);
        }
        if applied.repertoires_changed {
            self.save_repertoires();
        }
        if applied.estimate_changed {
            self.save_estimate();
            self.apply_maia();
        }
        // The game over was a guest's, or the player's after all: its record says so.
        if applied.save_again {
            self.save(&self.session.game_so_far());
        }
    }

    /// Engine, level and sounds from the preferences.
    fn apply_preferences(&mut self) {
        let prefs = self.ui.preferences().clone();
        self.apply_opponent(&prefs);
        self.sound.follow(&prefs, self.records.files());
    }

    /// Feeds everything that arrived since the last tick, then lets time pass: the wall clock's
    /// time for the screens, the clock at rest when it is due.
    pub fn tick(&mut self) {
        self.show_time();
        self.follow_board();
        self.follow_engines();
        self.serve_phone();
        self.poll_web();
        self.variation_tick();
        self.follow_network();
        self.updates_tick();
        while let Some(event) = self.services.lichess().and_then(Lichess::poll) {
            self.follow_lichess(event);
        }
        let effects = self.session.on_tick(self.now());
        self.run(effects);
        self.follow_exercises();
        self.tutor_tick();
        self.ui.rest(&self.session, self.now());
        self.light_board();
    }

    /// The puzzle or the opening's line on the board, and what the player learns of it.
    fn follow_exercises(&mut self) {
        let now = self.now();
        let (effects, scored) = self.ui.puzzle_follow(&mut self.session, now);
        self.run(effects);
        if scored {
            self.save_puzzles();
        }
        let (effects, changed) = self.ui.opening_follow(&mut self.session, now);
        self.run(effects);
        if changed {
            self.save_repertoires();
        }
    }
}
