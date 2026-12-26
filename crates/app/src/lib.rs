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
mod services;
mod sound;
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
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use femtochess_audio::Level;
use femtochess_audio::voice;
use femtochess_core::books::{self, Books};
use femtochess_core::estimate::{self, Estimate};
use femtochess_core::game::GameEnd;
use femtochess_core::openings::{self, Openings};
use femtochess_core::pgn;
use femtochess_core::preferences::{self, Opponent, Preferences};
use femtochess_core::puzzle;
use femtochess_core::reader::{BoardEvent, BoardRequest};
use femtochess_core::repertoire;
use femtochess_core::session::{Effect, FinishedGame, Session, Settings};
use femtochess_core::shakmaty::Color;
use femtochess_core::zones;
use femtochess_engines::Limits;
use femtochess_platform::{
    AudioOut, BleUart, Capabilities, DateTime, Files, Http, LOAD_THREAD, LocalNetwork, Part,
    Secrets, Store, Threads, Update, Uptime, WallClock, Wifi,
};
use femtochess_ui::{BootStage, DeviceWindow, Screen};
use femtochess_ui_model::{self as ui_model, Applied, CardVoice, Command, LinkStatus, Power, Ui};
use log::{info, warn};

use activity::Activity;
use board_io::BoardIo;
use clocks::Clocks;
pub use engines::engine_limits;
use engines::{Engines, Error, OpponentSpec};
pub use femtochess_storage::{FolderFiles, FreeSpace};
use journal::log_announcement;
use kept::Reading;
pub use makers::{MaiaWeights, MakeGaia, MakeMaia, Makers};
pub use news::NewsFrom;
use phone::Phone;
use records::{Keeps, Records};
use replies::Answers;
use request::{EngineWorker, Info, RequestId};
use roster::{EngineRoster, MaiaSettings, Pace, Role};
use services::{Remembers, Services};
use sound::{Sound, VoiceChoice, card_voices};
use updates::{CHECKED_KEY, RAN_KEY, Start, UpdateFlow};

/// How often the host feeds the session and redraws the screen.
pub const TICK: Duration = Duration::from_millis(50);
/// The least time between the opponent's search and its answer: an engine that answers at once
/// looks like it thinks.
pub const MIN_THINKING: Duration = Duration::from_millis(800);
/// How long the switch-off or restart notice stays before the board does it.
pub const POWER_DELAY: Duration = Duration::from_millis(1500);
/// How long Gaia thinks over a hint.
const HINT_TIME: Duration = Duration::from_millis(1500);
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
    /// Reads the card (the preferences, the opening names and tree, the books, the voices, the
    /// ROMs), builds the engine of the preferences, starts the services the board has, and
    /// offers the game a power cut interrupted.
    pub fn new(config: Config, parts: Parts) -> Result<App, Error> {
        Self::new_with_progress(config, parts, |_, _| {})
    }

    /// As in [`App::new`], reporting startup on the caller's thread, before the event loop runs.
    #[expect(clippy::too_many_lines, reason = "to be split by #285")]
    pub fn new_with_progress(
        config: Config,
        parts: Parts,
        mut progress: impl FnMut(BootStage, ui_model::Language),
    ) -> Result<App, Error> {
        let begun = Instant::now();
        let Config {
            scripted,
            seed,
            link_status,
            maia_dir,
            maia_int8,
            rom_directory,
            list_folder,
            makers,
            overrides,
            updates: update_config,
            web_port,
        } = config;
        let Parts {
            mut capabilities,
            card: sd,
            store,
            clock,
            uptime,
            secrets,
            threads,
            board,
            board_requests,
            speaker,
            phone,
            network,
            free_space,
            mut update,
        } = parts;
        let Overrides {
            engine,
            elo,
            sounds,
            voice,
            book,
            rest_after,
            language,
        } = overrides;
        let files = FolderFiles::with_free_space(sd.clone(), free_space);
        let mut player_files = Reading::new(files.clone(), scripted);
        let mut prefs = player_files
            .read(preferences::PATH, Preferences::from_toml)
            .unwrap_or_default();
        if let Some(elo) = elo {
            prefs.elo = elo.clamp(preferences::ELO_MIN, preferences::ELO_MAX);
        }
        // The voices on the card. A voice named by its language and gender ("en-m", "fr-f"), as
        // rookstudio's packs were, is the card's first pack of that language and gender: its
        // name is kept from now on.
        let reading = Instant::now();
        let voices = card_voices(&files);
        info!(
            "voices: {} in {:.1?}",
            voices.packs().len(),
            reading.elapsed()
        );
        let migrate = |name: &mut String| {
            if let Some(pack) = voices.pack(name).filter(|pack| pack != name) {
                info!("voice {name}: {pack}");
                *name = pack.to_string();
            }
        };
        if let Some(name) = prefs.voice.as_mut() {
            migrate(name);
        }
        let mut voice = voice;
        if let Some(Some(name)) = voice.as_mut() {
            migrate(name);
        }
        // What is not given, the board lacks.
        capabilities.audio_out &= speaker.is_some();
        capabilities.ble &= phone.is_some();
        capabilities.wifi &= network.is_some();
        capabilities.eboard &= board.is_some();
        let choice = voice.map_or(VoiceChoice::Preferred, VoiceChoice::Forced);
        let speaker = speaker.filter(|_| capabilities.audio_out);
        let sound = Sound::open(speaker, prefs.sound, sounds, choice, &threads);
        let phone = phone.filter(|_| capabilities.ble).map(Phone::new);
        // The scripted runs remember no network, and take any free port.
        let remembers = if scripted {
            Remembers::NoNetwork
        } else {
            Remembers::All
        };
        // Without Wi-Fi, the network's parts wait for it.
        let mut services = Services::new(network, secrets, remembers);
        let board = board.filter(|_| capabilities.eboard);
        let board = BoardIo::new(board, board_requests, link_status);

        // `--engine turochamp`, `microchess`, `rebel5`, `mm4` or `mm5` chooses that vintage
        // opponent for this run.
        let (choice, kind) = match engine.as_deref().map(femtochess_retro::rom::canonical_set) {
            Some("gaia") => (None, Opponent::Strong),
            Some(name) if preferences::VINTAGE.contains(&name) => {
                if prefs.vintage != name {
                    prefs.vintage_level = preferences::default_vintage_level(name);
                    prefs.vintage_module = "auto".into();
                }
                prefs.vintage = name.to_string();
                (None, Opponent::Vintage)
            }
            _ => (engine, prefs.opponent),
        };
        if matches!(kind, Opponent::Vintage | Opponent::Strong) {
            prefs.opponent = kind;
        }
        let card = capabilities.card;
        if !card {
            info!("no SD card: nothing is saved");
        }
        let lang = language.unwrap_or_else(|| ui_model::language_of(&prefs));
        // The openings' names, half a second of reading them, on the other core meanwhile.
        let (named, names) = mpsc::channel();
        let theirs = files.clone();
        let naming = Box::new(move || {
            let _ = named.send(card_openings(&theirs));
        });
        if let Err(e) = threads.spawn(LOAD_THREAD, naming) {
            warn!("no thread for the opening names: {e}");
        }
        progress(BootStage::Tables, lang);
        let reading = Instant::now();
        let tables = femtochess_tablebase::Tablebases::open(
            &sd.join(femtochess_tablebase::DIR),
            list_folder,
        );
        match &tables {
            Some(t) => info!(
                "endgame tables: {} files in {:.1?}, up to {} pieces",
                t.count(),
                reading.elapsed(),
                t.max_pieces()
            ),
            None => info!("endgame tables: none on the card"),
        }
        // The computers of the network, for their engines: never in the scripted runs.
        let remote = services
            .waiting()
            .filter(|_| capabilities.wifi)
            .map(|network| services.remote(network))
            .transpose()?;
        // The scripted runs use no computer of the network (and never save the preferences).
        if scripted {
            prefs.computer = None;
        }
        // The computer chosen, when the device has the network; else kept in the preferences,
        // unused, for when it has.
        let computer = remote.as_ref().and_then(|_| services.computer(&prefs));
        let engines = Engines {
            tables: tables.map(Arc::new),
            choice,
            maia_dir,
            int8: maia_int8,
            sd: sd.clone(),
            book,
            seed,
            computer,
            remote,
            makers,
        };
        // Gaia when its network is on the card, or a computer's engine in its place; else the
        // human-like opponent stands in, and the strong one stays in the preferences.
        let strong = engines.has_strong();
        info!(
            "strong opponent: {}",
            if strong {
                "Gaia"
            } else {
                "none (no Gaia network on the card)"
            }
        );
        progress(BootStage::Engine, lang);
        let building = Instant::now();
        let roster = EngineRoster::start(
            engines,
            threads.clone(),
            if scripted {
                Pace::Fastest
            } else {
                Pace::Preferred
            },
            capabilities.maia_and_gaia,
            &prefs,
        )?;
        let engine_time = building.elapsed();
        // Gaia watches only with its network.
        let session = Session::new(Settings {
            cadence: prefs.cadence,
            mode: if strong {
                prefs.mode
            } else {
                femtochess_core::commands::Mode::Normal
            },
            ..Settings::default()
        });
        let mut available = vec![Opponent::HumanLike, Opponent::Vintage];
        if roster.engines().has_gaia() {
            available.insert(1, Opponent::Strong);
        }
        let mut ui = Ui::new(prefs, available, seed);
        ui.set_capabilities(capabilities.clone());
        ui.set_maia(roster.engines().has_maia());
        ui.set_rest_after(rest_after);
        ui.set_time(clock.now(), clock.source());
        // The opening tree, for the analysis: what players do in each position.
        match files
            .open(femtochess_otree::PATH)
            .map_err(femtochess_otree::Error::from)
            .and_then(femtochess_otree::Tree::open)
        {
            Ok(tree) => {
                let header = tree.header();
                info!(
                    "opening tree: {} positions from {} games ({})",
                    header.positions, header.games, header.source
                );
                ui.set_tree(tree);
            }
            Err(e) if e.is_missing() => {}
            Err(e) => warn!("{e}"),
        }
        // The player's rating by their games.
        if let Some(rating) = player_files.read(estimate::PATH, Estimate::from_toml) {
            ui.restore_rating(rating);
        }
        // The puzzles, and the player's progress in them.
        match files
            .open(femtochess_puzzles::PATH)
            .map_err(femtochess_puzzles::Error::from)
            .and_then(femtochess_puzzles::Puzzles::open)
        {
            Ok(puzzles) => {
                info!("puzzles: {} ({})", puzzles.len(), puzzles.source());
                ui.set_puzzles(puzzles, |guess| {
                    player_files.read(puzzle::PATH, |text| {
                        puzzle::Progress::from_toml(text, guess)
                    })
                });
            }
            Err(e) if e.is_missing() => {}
            Err(e) => warn!("{e}"),
        }
        // What the player knows of their openings.
        if let Some(openings) = player_files.read(repertoire::PATH, repertoire::Progress::from_toml)
        {
            ui.restore_openings(openings);
        }
        let books = files
            .read(books::INI)
            .map(|bytes| Books::from_ini(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_default();
        info!("opening books: {}", books.len());
        ui.set_books(books);
        // The voices on the card, by their packs' names, for the settings.
        ui.set_voices(
            voices
                .packs()
                .iter()
                .map(|(pack, about)| CardVoice {
                    pack: pack.clone(),
                    language: about.language.clone(),
                    name: about.name.clone().unwrap_or_else(|| pack.clone()),
                    woman: about.gender().map(|g| g == "f"),
                })
                .collect(),
        );
        // The language forced for this run, the voice following it.
        if let Some(language) = language {
            ui.set_language(language);
        }
        let offered = rom_cache::vintages(&sd, rom_directory, scripted, |checked, total| {
            progress(BootStage::Roms { checked, total }, lang);
        });
        // Hundreds of names hold a board's serial console, and the start, for 0.4 s.
        if offered.programs.len() <= 40 {
            info!("vintage programs: {}", offered.programs.join(", "));
        } else {
            info!("vintage programs: {}", offered.programs.len());
        }
        ui.set_vintage_modules(engines::vintage_modules(&offered));
        ui.set_vintages(offered.programs);
        progress(BootStage::Openings, lang);
        // Without its thread, read here.
        ui.set_openings(names.recv().unwrap_or_else(|_| card_openings(&files)));
        // The firmware's version, and whether this is its first start (a new one, not yet
        // confirmed). Every start is confirmed after a while (a board's rescue counts it as one
        // that did not fail), a new firmware's version kept then; the scripted runs confirm
        // nothing.
        let version = update
            .as_ref()
            .map_or_else(|| env!("CARGO_PKG_VERSION").to_string(), |u| u.version());
        ui.set_firmware_version(version.clone());
        let ran = (!scripted)
            .then(|| store.get(RAN_KEY))
            .flatten()
            .and_then(|bytes| String::from_utf8(bytes).ok());
        let new_firmware = ran.as_deref() != Some(version.as_str());
        if let Some(old) = ran.filter(|old| *old != version) {
            info!("updates: updated from {old} to {version}");
            ui.updated(&version, Duration::ZERO);
        }
        // An install that did not happen, or a firmware the board went back from: said once.
        if let Some(why) = update.as_mut().and_then(|u| u.failed_install()) {
            warn!("updates: the new firmware was not installed: {why}");
            ui.install_failed(Duration::ZERO);
        }
        let checked_utc = (!scripted)
            .then(|| store.get(CHECKED_KEY))
            .flatten()
            .and_then(|bytes| String::from_utf8(bytes).ok()?.parse().ok());
        let start = if scripted {
            Start::Settled
        } else {
            Start::ToConfirm { new_firmware }
        };
        let mut updates = UpdateFlow::new(update, version, start, update_config, checked_utc);
        if capabilities.wifi {
            services.start(&mut updates, threads.as_ref(), &files);
        }
        let mut app = App {
            session,
            ui,
            phone,
            board,
            roster,
            answers: Answers::default(),
            tutor: tutor::Runner::default(),
            sound,
            records: Records::new(
                files,
                store,
                if scripted {
                    Keeps::Nothing
                } else {
                    Keeps::Changes
                },
                card,
            ),
            clocks: Clocks::ready(clock, uptime),
            threads,
            services,
            web: web::Companion::new(web_port, offered.modules),
            variations: variations::Explorer::default(),
            capabilities,
            leaving: None,
            timings: Timings::default(),
            updates,
        };
        // Opens the voice of the preferences (or of the overrides).
        app.apply_preferences();
        // A game a power cut interrupted, offered before the board is read (not in the scripted
        // runs).
        if !scripted && let Some(kept) = player_files.interrupted(&mut app.records) {
            info!("an interrupted game: {} moves", kept.game.ply_count());
            app.session.offer_interrupted(kept);
        }
        app.timings = Timings {
            engine: engine_time,
            start: begun.elapsed(),
        };
        app.load_profiles(&mut player_files);
        if !player_files.kept_aside.is_empty() {
            app.ui.kept_aside(&player_files.kept_aside, Duration::ZERO);
        }
        Ok(app)
    }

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

    /// The network, for the computers of the network: Wi-Fi, and its services started.
    fn has_network(&self) -> bool {
        self.capabilities.wifi && self.roster.engines().remote.is_some()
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

    #[expect(clippy::too_many_lines, reason = "to be split by #285")]
    fn run(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Search {
                    id,
                    position,
                    history,
                    limits,
                } => {
                    // The opponent judging for the tutor: its search tells it the score after
                    // the player's move.
                    let heard = self.ui.tutor_hears_opponent(&self.session);
                    if heard {
                        let ply = self.session.game().ply_count();
                        self.tutor.hear(id, ply, position.clone());
                    }
                    self.answers.wait(self.now());
                    let infos = self.roster.infos();
                    let maia = self.maia_settings();
                    let id = RequestId::Session(id);
                    if let Some(engine) = self.roster.opponent(maia) {
                        let limits = engine_limits(limits);
                        if heard {
                            engine.search_reporting(id, position, history, limits, infos);
                        } else {
                            engine.search(id, position, history, limits);
                        }
                    }
                }
                Effect::MoveNow => {
                    if let Some(engine) = self.roster.current(Role::Opponent) {
                        info!("game: the engine is to play now");
                        engine.move_now();
                        self.answers.hurry(self.now());
                    }
                }
                Effect::CancelSearch => {
                    if let Some(engine) = self.roster.current_mut(Role::Opponent) {
                        engine.cancel();
                    }
                }
                Effect::Analyze {
                    id,
                    position,
                    history,
                } => {
                    // Lichess too: its tablebase, its players, its cloud.
                    if let Some(request) = self.ui.on_analyze(&self.session, id)
                        && let Some(lichess) = self.services.lichess()
                    {
                        lichess.send(request);
                    }
                    let infos = self.roster.infos();
                    if let Some(gaia) = self.analyst() {
                        let limits = Limits {
                            infinite: true,
                            ..Limits::default()
                        };
                        gaia.analyze(RequestId::Session(id), position, history, limits, 3, infos);
                    }
                }
                Effect::StopAnalysis => {
                    if let Some(gaia) = self.roster.current_mut(Role::Analyst) {
                        gaia.cancel();
                    }
                    // Gaia no longer watching: Maia, put away for it, comes back while the
                    // player moves.
                    if !self.session.watching() {
                        self.roster.bring_back(self.maia_settings());
                    }
                }
                // Gaia thinking on the player's time: its next search finds its table full. The
                // other engines do not keep what they found.
                Effect::Ponder {
                    id,
                    position,
                    history,
                } => {
                    // The tutor's analysis on the opponent is its thinking on the player's time.
                    let tutor = self.ui.tutor_hears_opponent(&self.session);
                    if self.roster.plays_strong()
                        && !tutor
                        && let Some(engine) = self.roster.current_mut(Role::Opponent)
                    {
                        let limits = Limits {
                            infinite: true,
                            ..Limits::default()
                        };
                        engine.search(RequestId::Session(id), position, history, limits);
                    }
                }
                Effect::Hint {
                    id,
                    position,
                    history,
                } => {
                    if let Some(gaia) = self.analyst() {
                        let limits = Limits {
                            movetime: Some(HINT_TIME),
                            ..Limits::default()
                        };
                        gaia.search(RequestId::Session(id), position, history, limits);
                        self.answers.hint = Some(id);
                    }
                }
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
                        self.roster.set_maia(self.maia_settings());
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

    /// Writes a game to `games/` on the card; a resumed game overwrites its own file.
    fn save(&mut self, finished: &FinishedGame) {
        if !self.records.writes() {
            return;
        }
        let zone = zones::named(&self.ui.preferences().time_zone);
        let date = self.clocks.utc().map(|s| zone.local(s));
        let path = self.records.game_path(finished.id, date.as_ref());
        // The tutor's verdict on the game's last move too (a move that ends the game is saved at
        // once), and its waiting ones given.
        let now = self.now();
        self.ui.tutor_follow(&self.session, now);
        let text = self.pgn(finished);
        self.records.keep(&path, &text);
    }

    /// The game on the board as PGN text, with the tutor's marks and comments, as it would be
    /// saved now (for the scripted runs, which save nothing on the card).
    pub fn game_pgn(&self) -> String {
        self.pgn(&self.session.game_so_far())
    }

    /// A game as PGN text: its tags (the players, their ratings, the dates, the clock, the
    /// opening), its moves with the tutor's annotations.
    fn pgn(&self, finished: &FinishedGame) -> String {
        // The local date and time in the player's zone, and UTC's, when the clock knows them.
        let utc = self.clocks.utc();
        let zone = zones::named(&self.ui.preferences().time_zone);
        let date = utc.map(|s| zone.local(s));
        let utc = utc.map(DateTime::from_unix);
        // The player's rating when it is known; a guest has none.
        let (name, rating) = self.ui.signed(finished.id);
        let you = (name.to_string(), rating);
        let engine = (self.roster.name().to_string(), self.roster.maia_elo());
        let ((white, white_elo), (black, black_elo)) = match finished.human {
            Color::White => (you, engine),
            Color::Black => (engine, you),
        };
        let cadence = self.session.settings().cadence;
        let opening = self
            .ui
            .openings()
            .of_game(finished.game.positions())
            .cloned();
        let local = !finished.online && !self.session.watching() && !self.session.replaying();
        let mut tags = pgn::Tags {
            event: "FemtoChess game".into(),
            site: "FemtoChess".into(),
            date: date.map_or_else(|| games::UNKNOWN_DATE.to_string(), |d| d.pgn_date()),
            utc_date: utc.map(|d| d.pgn_date()),
            utc_time: utc.map(|d| d.pgn_time()),
            white,
            black,
            white_elo,
            black_elo,
            time_control: cadence.pgn(),
            eco: opening.as_ref().map(|o| o.eco.clone()),
            opening: opening.map(|o| o.name),
            engine: local.then_some(!finished.human),
            aids: local.then(|| {
                let used = finished.aids.to_text();
                if used.is_empty() { "none".into() } else { used }
            }),
        };
        if finished.online
            && let Some(online) = self.ui.online_tags(&self.session)
        {
            tags.event = online.event;
            tags.site = online.site;
            tags.white = online.white;
            tags.black = online.black;
            tags.white_elo = online.white_elo;
            tags.black_elo = online.black_elo;
            tags.time_control = Some(online.time_control);
        }
        let mut annotations = self.ui.tutor_annotations(finished);
        self.ui.note_switches(finished, &mut annotations);
        pgn::write_annotated(&finished.game, &tags, finished.end, &annotations)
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
            self.roster.set_maia(self.maia_settings());
        }
        // The game over was a guest's, or the player's after all: its record says so.
        if applied.save_again {
            self.save(&self.session.game_so_far());
        }
    }

    /// Keeps the player's progress in the puzzles.
    fn save_puzzles(&mut self) {
        if let Some(progress) = self.ui.puzzle_progress() {
            let text = progress.to_toml();
            self.records.keep(puzzle::PATH, &text);
        }
    }

    /// And in their openings.
    fn save_repertoires(&mut self) {
        let text = self.ui.repertoires().to_toml();
        self.records.keep(repertoire::PATH, &text);
    }

    /// And their rating by their games.
    fn save_estimate(&mut self) {
        let text = self.ui.estimate().to_toml();
        self.records.keep(estimate::PATH, &text);
    }

    /// Engine, level and sounds from the preferences.
    fn apply_preferences(&mut self) {
        let prefs = self.ui.preferences().clone();
        // Another computer, or none: Gaia's place is built again. Without the network, the
        // computer chosen stays in the preferences, unused.
        let computer = prefs
            .computer
            .as_ref()
            .filter(|_| self.has_network())
            .map(|(id, _)| id);
        let current = self.roster.engines().computer.as_ref();
        let new_computer = computer != current.map(|c| &c.id);
        if new_computer {
            let computer = computer.and_then(|_| self.services.computer(&prefs));
            self.roster.set_computer(computer);
        }
        let plays = self.roster.engines().plays(prefs.opponent);
        let wanted = OpponentSpec::of(&prefs, plays);
        self.roster.play(wanted, new_computer, prefs.elo);
        self.sound.follow(&prefs, self.records.files());
        self.roster.follow_book(&prefs, self.records.files());
        self.roster.set_vintage_speed(prefs.vintage_speed);
        self.roster.set_maia(self.maia_settings());
    }

    /// Maia's options from the preferences.
    fn maia_settings(&self) -> MaiaSettings {
        let prefs = self.ui.preferences();
        MaiaSettings {
            elo: prefs.elo,
            human_time: prefs.human_time,
            // Its opponent at the player's rating, or Maia's level when it is unknown (as the
            // reference's `Elo` option).
            opponent_elo: self.ui.player_rating().elo,
        }
    }

    /// Gaia for the analysis and the hints.
    fn analyst(&mut self) -> Option<&mut EngineWorker> {
        let elo = self.ui.preferences().elo;
        self.roster.worker(Role::Analyst, elo)
    }

    /// Feeds everything that arrived since the last tick, then lets time pass: the wall clock's
    /// time for the screens, the clock at rest when it is due.
    pub fn tick(&mut self) {
        self.show_time();
        self.follow_board();
        self.roster.follow_built();
        while let Some(info) = self.roster.next_info() {
            // The tutor's (an opponent's search it hears too), or the session's analysis.
            if let Some(Info { id, analysis }) = self.tutor_info(info)
                && let RequestId::Session(id) = id
            {
                self.ui.on_analysis(&self.session, id, analysis);
            }
        }
        while let Some(policy) = self.roster.next_policy() {
            self.tutor_policy(policy);
        }
        self.follow_replies();
        let now = self.now();
        if self.answers.asks_again(now) {
            let effects = self.session.ask_again(now);
            self.run(effects);
        }
        self.serve_phone();
        self.poll_web();
        self.variation_tick();
        let wired = self.services.local().and_then(|n| n.ethernet_ip());
        // With no station driver there is no Wi-Fi setup to keep available
        // offline. Expose network services only while Ethernet has a lease.
        if self.services.wifi().is_none()
            && self.services.are_started()
            && self.capabilities.wifi != wired.is_some()
        {
            let mut capabilities = self.capabilities.clone();
            capabilities.wifi = wired.is_some();
            self.set_capabilities(capabilities);
        }
        self.ui.on_ethernet(wired, self.services.wifi().is_some());
        while let Some(state) = self
            .services
            .wifi()
            .and_then(femtochess_wifi::service::Service::poll)
        {
            self.ui.on_wifi(state);
        }
        while let Some(event) = self
            .services
            .computers()
            .and_then(femtochess_remote::service::Service::poll)
        {
            let applied = self.ui.on_computers(event);
            self.applied(applied);
        }
        self.updates_tick();
        while let Some(event) = self
            .services
            .lichess()
            .and_then(femtochess_lichess::service::Service::poll)
        {
            self.follow_lichess(event);
        }
        let effects = self.session.on_tick(self.now());
        self.run(effects);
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
        self.tutor_tick();
        self.ui.rest(&self.session, self.now());
        self.light_board();
    }
}

/// The openings' names on the card.
fn card_openings(files: &FolderFiles) -> Openings {
    let Ok(bytes) = files.read(openings::PATH) else {
        return Openings::default();
    };
    let (openings, problems) = Openings::from_tsv(&String::from_utf8_lossy(&bytes));
    problems.iter().take(3).for_each(|p| warn!("{p}"));
    info!("opening names: {}", openings.len());
    openings
}
