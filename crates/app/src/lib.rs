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

mod card;
mod engines;
mod games;
mod profiles;
mod repertoires;
mod rom_cache;
mod secrets;
mod tutor;
mod variations;
mod web;

pub use femtochess_tablebase::{ListFolder, Listed};
pub use rom_cache::RomDirectory;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use femtochess_audio::player::{Player, Voice};
use femtochess_audio::voice;
use femtochess_audio::{Cue, Level};
use femtochess_core::books::{self, Books};
use femtochess_core::estimate;
use femtochess_core::game::GameEnd;
use femtochess_core::interrupted::{self, Interrupted};
use femtochess_core::movedetect::Correction;
use femtochess_core::openings::{self, Openings};
use femtochess_core::pgn;
use femtochess_core::preferences::{self, Opponent, Preferences, SoundLevel, Speak, VintageSpeed};
use femtochess_core::puzzle;
use femtochess_core::reader::{BoardEvent, BoardRequest, Lost};
use femtochess_core::repertoire;
use femtochess_core::session::{Announcement, Effect, FinishedGame, Phase, Session, Settings};
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{CastlingMode, Color, Move, Position, Square};
use femtochess_core::zones;
use femtochess_eboard_proto::pegasus::{self, PegasusBoard};
use femtochess_eboard_proto::{Field, PieceCode};
use femtochess_engines::provisional::Provisional;
use femtochess_engines::worker::{EngineWorker, Info, Policy, Reply};
use femtochess_engines::{Engine, Limits};
use femtochess_lichess::service::Service;
use femtochess_platform::{
    AudioOut, BleEvent, BleUart, Capabilities, DateTime, ENGINE_THREAD, Files, Http, KNOWN_FROM,
    LOAD_THREAD, LocalNetwork, Part, Secrets, Store, Threads, Update, WallClock, Wifi,
};
use femtochess_ui::{BootStage, DeviceWindow, Screen};
use femtochess_ui_model::{
    self as ui_model, Applied, CardVoice, Command, LinkStatus, Power, Ui, UpdateFailure,
    UpdateState,
};
use log::{info, warn};

pub use card::{FolderFiles, FreeSpace};
pub use engines::engine_limits;
use engines::{EngineBook, Engines, Error, Plan, Ready, Remote};
pub use secrets::MemorySecrets;

/// How often the host feeds the session and redraws the screen.
pub const TICK: Duration = Duration::from_millis(50);
/// The provisional engine answers at once; make it look like it thinks.
pub const MIN_THINKING: Duration = Duration::from_millis(800);
/// How long the switch-off or restart notice stays before the board does it.
pub const POWER_DELAY: Duration = Duration::from_millis(1500);
/// How long Gaia thinks over a hint.
const HINT_TIME: Duration = Duration::from_millis(1500);
/// How long after an engine failed it is asked for its move again.
const ASK_AGAIN: Duration = Duration::from_secs(5);
/// How long the application runs on a new firmware's first start before it confirms it works.
pub const CONFIRM_AFTER: Duration = Duration::from_secs(30);
/// The least time between two checks for a release that the application makes by itself.
const CHECK_EVERY: Duration = Duration::from_hours(24);
/// The store's key that makes the next start the voice recorder's (`crates/voice-recorder`, #104).
pub const VOICE_KEY: &str = "voice";
/// The store's key of the firmware's version last confirmed (NVS keys: 15 characters at most).
const RAN_KEY: &str = "update-ran";
/// The store's key of the time of the last check made by itself: seconds since 1970, UTC.
const CHECKED_KEY: &str = "update-checked";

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
    pub overrides: Overrides,
    pub updates: Updates,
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

/// The application.
///
/// **Maia and Gaia together, where they fit** (`Capabilities::maia_and_gaia`: the PC, and the
/// CoreP4X with Maia in int8, some 6 MiB beside Gaia's 16): the analysing Gaia (a hint, an
/// analysis, the tutor's judge) is built beside Maia the opponent and stays; a Maia of the
/// tutor's own beside Gaia or a vintage machine. One Gaia at a time all the same (its network
/// and its stop flag are the process's), and one Maia.
///
/// **Elsewhere, one big engine at a time.** Maia in f32 (some 21 MiB) and Gaia do not fit
/// together in a board's 32 MiB of PSRAM, with the rest: they are never built at the same time.
/// An engine goes, its thread ended and its memory given back ([`EngineWorker::close`]), before
/// the next is built:
/// - the opponent changed: the old one goes, and the analysing Gaia too before a big one;
/// - the analysing Gaia (a hint, an analysis) wanted during a game against Maia: Maia is put
///   away, then Gaia built; Maia comes back, Gaia gone first, when it must play (its search
///   waits for it on its thread), or as soon as Gaia is done with (a hint given, the engine no
///   longer watching) to be ready meanwhile. A Gaia opponent is its own analyst; the small
///   engines (the vintage machines, the provisional engine, a computer of the network alone)
///   stay.
pub struct App {
    session: Session,
    /// The opponent's engine: `None` while it is put away (Maia, for the analysing Gaia), until
    /// it must play or Gaia is done with.
    engine: Option<EngineWorker>,
    opponent: String,
    opponent_elo: Option<u32>,
    files: FolderFiles,
    /// What a power cut must not lose (the game in progress): the board's NVS.
    store: Box<dyn Store>,
    /// The wall clock, for the time shown and the games' dates.
    clock: Box<dyn WallClock>,
    secrets: Box<dyn Fn() -> Box<dyn Secrets>>,
    threads: Arc<dyn Threads>,
    /// The file of each game already saved, by the session's game id.
    saved: HashMap<u64, String>,
    /// A card to save to (the games, the preferences).
    card: bool,
    /// The loudspeaker: its cues, and its voice on a thread of its own.
    speaker: Option<Player>,
    level: Level,
    /// The level forced over the preferences.
    level_override: Option<Level>,
    /// A scripted demo runs: no waiting for a human's time.
    scripted: bool,
    /// The name of the voice that says the moves, which the loudspeaker holds.
    voice: Option<String>,
    /// The voice forced over the preferences.
    #[expect(
        clippy::option_option,
        reason = "asked or not, and what for: a type of its own comes with #285"
    )]
    voice_override: Option<Option<String>>,
    ui: Ui,
    /// The Pegasus emulation, when it is on.
    phone: Option<(Box<dyn BleUart>, PegasusBoard)>,
    /// The last pieces seen, for the app when it connects.
    last_codes: Option<[PieceCode; 64]>,
    /// Raw Sentio readings, including partial diagrams before any game.
    occupancy: Option<[bool; Field::COUNT]>,
    /// Where the e-board's lights are asked for, and the fields last asked.
    board_requests: Option<Sender<BoardRequest>>,
    lit: Vec<Field>,
    /// Game, ply and reply already requested on a move-reporting board.
    sent_move: Option<(u64, usize, Move)>,
    /// The board's first snapshot since it answered is to be logged.
    log_pieces: bool,
    /// The opponent is Maia, whose Elo follows the preferences (put away or not).
    maia: bool,
    /// The kind of opponent the engine plays, and the vintage program at its level; another
    /// engine is built when the preferences change.
    kind: (Opponent, String, u8, String),
    /// What builds the engines: the card, the overrides, a seed; and where they answer.
    engines: Engines,
    reply_tx: Sender<Reply>,
    /// Gaia watching or giving hints, when it is not the opponent (one Gaia at a time).
    analyst: Option<EngineWorker>,
    /// Gaia's news while it analyses.
    infos_tx: Sender<Info>,
    infos: Receiver<Info>,
    /// The tutor's jobs (#90), its judge when it is the computer of the network alone, its Maia
    /// of its own, and Maia's policies.
    tutor: tutor::Runner,
    judge: Option<EngineWorker>,
    tutor_maia: Option<EngineWorker>,
    /// The hint Gaia is searching, until it answers (or its Gaia is gone): the tutor's judge
    /// waits for it on the same Gaia.
    hinting: Option<u64>,
    /// When the opponent, which failed, is asked for its move again.
    ask_again: Option<Duration>,
    policies_tx: Sender<Policy>,
    policies: Receiver<Policy>,
    /// The engine's opening book (none for Maia, which plays its own openings).
    book: Option<EngineBook>,
    started: Instant,
    board_events: Receiver<BoardEvent>,
    replies: Receiver<Reply>,
    link_status: LinkStatus,
    /// Lichess: the account and the games, off the screen's thread.
    lichess: Option<Service>,
    /// Wi-Fi, off the screen's thread.
    wifi: Option<femtochess_wifi::service::Service>,
    /// The computers of the network, off the screen's thread.
    computers: Option<femtochess_remote::service::Service>,
    /// Optional local companion, disabled at boot. Its LED test expires even after disconnect.
    web: Option<femtochess_web::Server>,
    web_lights: Duration,
    variations: variations::Explorer,
    profile_revision: Option<u64>,
    cartridges: std::collections::BTreeSet<&'static str>,
    /// Read the wired lease independently of station scans and phone setup.
    local_network: Option<Arc<dyn LocalNetwork>>,
    /// Network services deferred until the device enables networking.
    waiting_network: Option<Network>,
    /// What the device has, as the application uses it: as the host declares it, less the parts
    /// it did not give.
    capabilities: Capabilities,
    /// Switched off or restarted from the board, at this time: the host does it a moment later,
    /// its notice read.
    power: Option<(Power, Duration)>,
    timings: Timings,
    /// The firmware's updates: its version, its install, its confirmation.
    update: Option<Box<dyn Update>>,
    /// The updates' service, off the screen's thread (with the network).
    updates: Option<femtochess_update::Service>,
    /// Where the releases come from, and whether to look for them by itself.
    update_config: Updates,
    /// The firmware's version.
    version: String,
    /// The last check made by itself in this run, and the time of the last one kept (UTC).
    checked: Option<Duration>,
    checked_utc: Option<u64>,
    /// This start, confirmed after a while ([`CONFIRM_AFTER`]); a new firmware's first one.
    confirm: bool,
    first_start: bool,
    confirm_after: Duration,
    /// The install the player said yes to, in so many ticks (its screen drawn first).
    install_in: Option<u8>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("opponent", &self.opponent)
            .field("kind", &self.kind)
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
            overrides,
            updates: update_config,
        } = config;
        let Parts {
            mut capabilities,
            card: sd,
            store,
            clock,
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
        let mut prefs = match files.read(preferences::PATH) {
            Ok(bytes) => {
                let (prefs, problems) = Preferences::from_toml(&String::from_utf8_lossy(&bytes));
                for problem in &problems {
                    warn!("{problem}");
                }
                prefs
            }
            Err(_) => Preferences::default(),
        };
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
        let level_override = sounds;
        let level = level_override.unwrap_or(sound_level(prefs.sound));
        let speaker = match (level, speaker) {
            (Level::Off, _) | (_, None) => None,
            (_, Some(open)) if capabilities.audio_out => {
                open().map_err(|e| warn!("no sound: {e}")).ok()
            }
            _ => None,
        }
        .map(|output| Player::start(output, threads.clone()));
        let phone = phone
            .filter(|_| capabilities.ble)
            .map(|uart| (uart, PegasusBoard::new(*b"10001", *b"1000000001")));
        // Without Wi-Fi, the network's parts wait for it.
        let local_network = network.as_ref().map(|n| n.local.clone());
        let (network, waiting_network) = if capabilities.wifi {
            (network, None)
        } else {
            (None, network)
        };
        // No link to an e-board: the board is lost from the start, as one unplugged.
        let board_events = match board.filter(|_| capabilities.eboard) {
            Some(events) => events,
            None => {
                let (lost, events) = mpsc::channel();
                let _ = lost.send(BoardEvent::Disconnected(Lost::NoLink));
                events
            }
        };

        let (reply_tx, replies) = mpsc::channel();
        let (infos_tx, infos) = mpsc::channel();
        let (policies_tx, policies) = mpsc::channel();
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
        let remote = match &network {
            Some(network) => Some(Remote {
                network: network.local.clone(),
                board: femtochess_remote::service::board(secrets().as_mut())?,
            }),
            None => None,
        };
        // The scripted runs use no computer of the network (and never save the preferences).
        if scripted {
            prefs.computer = None;
        }
        // The computer chosen, when the device has the network; else kept in the preferences,
        // unused, for when it has.
        let computer = prefs
            .computer
            .as_ref()
            .filter(|_| remote.is_some())
            .and_then(|(id, _)| {
                let token = secrets().get(&femtochess_remote::service::token_key(id))?;
                Some((id.clone(), token))
            });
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
            makers: engines::Makers::default(),
        };
        // Gaia when its network is on the card, or a computer's engine in its place; else the
        // human-like opponent stands in.
        let strong = engines.has_gaia() || engines.computer.is_some();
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
        let plan = engines.build(
            if kind == Opponent::Strong && !strong {
                Opponent::HumanLike
            } else {
                kind
            },
            &prefs.vintage,
            prefs.vintage_level,
            &prefs.vintage_module,
            prefs.elo,
        );
        let opponent_elo = plan.elo;
        let maia = opponent_elo.is_some();
        let engine_book = plan.book;
        // Maia and the card's Gaia are read on their thread while the start goes on: their names
        // are known, and a first search waits for them. The provisional engine takes the place of
        // one that cannot be built.
        let known = match opponent_elo {
            _ if !matches!(plan.ready, Ready::Make { .. }) => None,
            Some(elo) => Some(format!("Maia {elo}")),
            None if kind == Opponent::Strong && strong && engines.computer.is_none() => {
                Some(ui_model::text::GAIA.to_string())
            }
            None => None,
        };
        let ready = match known {
            Some(_) => or_provisional(plan.ready, seed),
            None => plan.ready,
        };
        let mut engine = launch(threads.as_ref(), ready, reply_tx.clone(), MIN_THINKING)?;
        let opponent = match known {
            Some(name) => name,
            None => engine.wait_built()?.to_string(),
        };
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
        // The strong opponent the device cannot offer now stays in the preferences; the
        // human-like one plays in its place.
        let plays = if prefs.opponent == Opponent::Strong && !strong {
            Opponent::HumanLike
        } else {
            prefs.opponent
        };
        let kind = (
            plays,
            prefs.vintage.clone(),
            prefs.vintage_level,
            prefs.vintage_module.clone(),
        );
        let mut available = vec![Opponent::HumanLike, Opponent::Vintage];
        if engines.has_gaia() {
            available.insert(1, Opponent::Strong);
        }
        let mut ui = Ui::new(prefs, available, seed);
        ui.set_capabilities(capabilities.clone());
        ui.set_maia(engines.has_maia());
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
        if let Ok(kept) = files.read(estimate::PATH) {
            ui.set_estimate(&String::from_utf8_lossy(&kept));
        }
        // The puzzles, and the player's progress in them.
        match files
            .open(femtochess_puzzles::PATH)
            .map_err(femtochess_puzzles::Error::from)
            .and_then(femtochess_puzzles::Puzzles::open)
        {
            Ok(puzzles) => {
                info!("puzzles: {} ({})", puzzles.len(), puzzles.source());
                let kept = files
                    .read(puzzle::PATH)
                    .ok()
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
                ui.set_puzzles(puzzles, kept.as_deref());
            }
            Err(e) if e.is_missing() => {}
            Err(e) => warn!("{e}"),
        }
        // What the player knows of their openings.
        if let Ok(kept) = files.read(repertoire::PATH) {
            ui.set_repertoires(Some(&String::from_utf8_lossy(&kept)));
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
        let first_start = ran.as_deref() != Some(version.as_str());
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
        let update_service = UpdateService {
            files: files.clone(),
            source: update_config.source.clone(),
            version: version.clone(),
            threads: threads.clone(),
        };
        let (lichess, computers, wifi, updates) = match network {
            Some(network) => {
                let services =
                    Services::start(network, secrets.as_ref(), scripted, &update_service);
                (
                    Some(services.lichess),
                    Some(services.computers),
                    services.wifi,
                    Some(services.updates),
                )
            }
            None => (None, None, None, None),
        };
        let mut app = App {
            session,
            ui,
            phone,
            last_codes: None,
            occupancy: None,
            board_requests: board_requests.filter(|_| capabilities.eboard),
            lit: Vec::new(),
            sent_move: None,
            log_pieces: true,
            maia,
            kind,
            engines,
            reply_tx,
            analyst: None,
            infos_tx,
            infos,
            tutor: tutor::Runner::default(),
            judge: None,
            tutor_maia: None,
            hinting: None,
            ask_again: None,
            policies_tx,
            policies,
            book: engine_book,
            level_override,
            scripted,
            voice: None,
            voice_override: voice,
            opponent,
            opponent_elo,
            files,
            store,
            clock,
            secrets,
            threads,
            saved: HashMap::new(),
            card,
            speaker,
            level,
            engine: Some(engine),
            started: Instant::now(),
            board_events,
            replies,
            link_status,
            lichess,
            computers,
            wifi,
            web: None,
            web_lights: Duration::ZERO,
            variations: variations::Explorer::default(),
            profile_revision: None,
            cartridges: offered.modules,
            local_network,
            waiting_network,
            capabilities,
            power: None,
            timings: Timings::default(),
            update,
            updates,
            update_config,
            version,
            checked: None,
            checked_utc,
            confirm: !scripted,
            first_start,
            confirm_after: CONFIRM_AFTER,
            install_in: None,
        };
        // Opens the voice of the preferences (or of the overrides).
        app.apply_preferences();
        // A game a power cut interrupted, offered before the board is read (not in the scripted
        // runs).
        if !scripted {
            let kept = app
                .store
                .get(interrupted::KEY)
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .and_then(|text| Interrupted::parse(&text));
            if let Some(kept) = kept {
                info!("an interrupted game: {} moves", kept.game.ply_count());
                app.session.offer_interrupted(kept);
            }
        }
        app.timings = Timings {
            engine: engine_time,
            start: begun.elapsed(),
        };
        app.load_profiles();
        Ok(app)
    }

    /// The time since the application started, the session's clock.
    pub fn now(&self) -> Duration {
        self.started.elapsed()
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
        self.wifi.as_ref()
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
            && let Some(network) = self.waiting_network.take()
        {
            info!("Wi-Fi: its services start");
            match femtochess_remote::service::board((self.secrets)().as_mut()) {
                Ok(board) => {
                    self.engines.remote = Some(Remote {
                        network: network.local.clone(),
                        board,
                    });
                }
                Err(e) => warn!("the computers of the network: {e}"),
            }
            let update_service = UpdateService {
                files: self.files.clone(),
                source: self.update_config.source.clone(),
                version: self.version.clone(),
                threads: self.threads.clone(),
            };
            let services = Services::start(
                network,
                self.secrets.as_ref(),
                self.scripted,
                &update_service,
            );
            self.lichess = Some(services.lichess);
            self.computers = Some(services.computers);
            self.wifi = services.wifi;
            self.updates = Some(services.updates);
        }
        capabilities.wifi &= self.lichess.is_some();
        if capabilities == self.capabilities {
            return;
        }
        info!("capabilities: {capabilities:?}");
        self.capabilities = capabilities.clone();
        self.ui.set_capabilities(capabilities);
        self.apply_preferences();
        // Gaia watching as the preferences say when it is there now, else only playing.
        let mode = if self.strong() {
            self.ui.preferences().mode
        } else {
            femtochess_core::commands::Mode::Normal
        };
        if self.session.mode() != mode {
            let effects = self.session.set_mode(mode, self.now());
            self.run(effects);
        }
    }

    /// The network, for the computers of the network: Wi-Fi, and its services started.
    fn has_network(&self) -> bool {
        self.capabilities.wifi && self.engines.remote.is_some()
    }

    /// Gaia's place can be played: Gaia's network on the card, or a computer of the network.
    fn strong(&self) -> bool {
        self.engines.computer.is_some() || self.engines.has_gaia()
    }

    /// The opponent that plays for the preferences' `opponent`: the human-like one in place of
    /// the strong one the device cannot offer now.
    fn plays(&self, opponent: Opponent) -> Opponent {
        if opponent == Opponent::Strong && !self.strong() {
            Opponent::HumanLike
        } else {
            opponent
        }
    }

    /// Switched off or restarted from the board, its notice on the screen or not yet.
    pub fn power(&self) -> Option<Power> {
        self.power.map(|(power, _)| power)
    }

    /// Switched off or restarted from the board, its notice shown long enough: the host does it
    /// now ([`App::close`] first).
    pub fn power_due(&self) -> Option<Power> {
        self.power
            .filter(|&(_, at)| self.now().saturating_sub(at) >= POWER_DELAY)
            .map(|(power, _)| power)
    }

    /// Saves the game in progress, as the application closes.
    pub fn close(&mut self) {
        if let Some(game) = self.session.game_in_progress() {
            self.save(&game);
        }
    }

    /// Gaia for the analysis and the hints: the opponent itself when it is Gaia, else its own,
    /// built when first needed: beside Maia where both fit, else Maia put away first (one big
    /// engine at a time). `None` without its network or a computer of the network in its place.
    fn analyst(&mut self) -> Option<&mut EngineWorker> {
        if self.kind.0 == Opponent::Strong {
            return self.engine.as_mut();
        }
        if self.analyst.is_none() {
            if !self.strong() {
                return None;
            }
            // A computer of the network alone is small; Gaia is big (it fits beside Maia where the
            // device says so).
            if self.maia && self.engines.has_gaia() && !self.capabilities.maia_and_gaia {
                self.put_away();
            }
            match launch(
                self.threads.as_ref(),
                self.engines.analyst(),
                self.reply_tx.clone(),
                Duration::ZERO,
            ) {
                Ok(worker) => self.analyst = Some(worker),
                Err(e) => {
                    warn!("analysis: {e}");
                    return None;
                }
            }
        }
        self.analyst.as_mut()
    }

    /// In Gaia's place, a computer's engine and the device's own take turns as the computer
    /// answers or not: the screen names the one that plays.
    fn show_who_answers(&mut self, engine: String) {
        let shared = self.kind.0 == Opponent::Strong && self.engines.computer.is_some();
        if shared && engine != self.opponent {
            info!("engine: {engine} plays, in {}'s place", self.opponent);
            self.opponent = engine;
        }
    }

    /// The opponent in memory, for the log of an engine built beside it.
    fn beside(&self) -> &str {
        if self.engine.is_some() {
            &self.opponent
        } else {
            "no opponent (put away)"
        }
    }

    /// Maia goes for the analysing Gaia, its memory given back before Gaia is built (where they do
    /// not fit together).
    fn put_away(&mut self) {
        if let Some(maia) = self.engine.take() {
            maia.close();
            info!("engine: {} put away for the analysing Gaia", self.opponent);
        }
    }

    /// The opponent, brought back if it was put away.
    fn opponent(&mut self) -> Option<&mut EngineWorker> {
        self.bring_back();
        self.engine.as_mut()
    }

    /// The opponent put away for the analysing Gaia comes back: Gaia goes first, its memory given
    /// back, then the opponent is built again on its thread while the application goes on (a
    /// search waits for it there). Nothing when it is there.
    fn bring_back(&mut self) {
        if self.engine.is_some() {
            return;
        }
        if let Some(gaia) = self.analyst.take() {
            gaia.close();
        }
        let (kind, vintage, level, module) = self.kind.clone();
        let elo = self.ui.preferences().elo;
        let plan = self.engines.build(kind, &vintage, level, &module, elo);
        let ready = or_provisional(plan.ready, self.engines.seed);
        match launch(
            self.threads.as_ref(),
            ready,
            self.reply_tx.clone(),
            MIN_THINKING,
        ) {
            Ok(worker) => {
                info!("engine: {} comes back", self.opponent);
                self.engine = Some(worker);
                self.maia_options();
            }
            Err(e) => warn!("engine: {e}"),
        }
    }

    /// `wanted` (the kind of opponent, the vintage program at its level) plays from now on, Maia
    /// at `elo`. The opponent before goes first, its memory given back, and the analysing Gaia
    /// too before Gaia (Gaia's network and stop flag are the process's: one Gaia at a time), or
    /// before Maia where they do not fit together (one big engine at a time); the tutor's own
    /// Maia before Maia. The provisional engine plays if it cannot be built.
    fn replace_opponent(&mut self, wanted: (Opponent, String, u8, String), elo: u32) {
        let begun = Instant::now();
        if let Some(old) = self.engine.take() {
            old.close();
        }
        // One Gaia at a time; and a big engine beside Gaia only where both fit.
        let together = self.capabilities.maia_and_gaia;
        if (wanted.0 == Opponent::Strong || self.engines.big(wanted.0) && !together)
            && let Some(gaia) = self.analyst.take()
        {
            gaia.close();
        }
        // The tutor's own Maia goes for Maia the opponent, or where Maia and Gaia do not fit; its
        // computer alone serves only beside Maia.
        if (wanted.0 == Opponent::HumanLike || !together)
            && let Some(maia) = self.tutor_maia.take()
        {
            maia.close();
        }
        if wanted.0 != Opponent::HumanLike
            && let Some(judge) = self.judge.take()
        {
            judge.close();
        }
        let plan = self
            .engines
            .build(wanted.0, &wanted.1, wanted.2, &wanted.3, elo);
        if let Err(e) = self.start_opponent(plan) {
            warn!("engine: {e}; the provisional engine plays");
            let provisional = self.engines.provisional();
            if let Err(e) = self.start_opponent(provisional) {
                warn!("engine: {e}");
            }
        }
        self.kind = wanted;
        info!("engine: {}, in {:.1?}", self.opponent, begun.elapsed());
    }

    /// Starts the opponent of `plan`, waiting for it to be built.
    fn start_opponent(&mut self, plan: Plan) -> Result<(), String> {
        let Plan { ready, elo, book } = plan;
        let mut worker = launch(
            self.threads.as_ref(),
            ready,
            self.reply_tx.clone(),
            MIN_THINKING,
        )
        .map_err(|e| e.to_string())?;
        self.opponent = worker.wait_built()?.to_string();
        self.opponent_elo = elo;
        self.maia = elo.is_some();
        self.book = book;
        self.engine = Some(worker);
        Ok(())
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
                    let infos = self.infos_tx.clone();
                    if let Some(engine) = self.opponent() {
                        let limits = engine_limits(limits);
                        if heard {
                            engine.search_reporting(id, position, history, limits, infos);
                        } else {
                            engine.search(id, position, history, limits);
                        }
                    }
                }
                Effect::MoveNow => {
                    if let Some(engine) = &self.engine {
                        info!("game: the engine is to play now");
                        engine.move_now();
                    }
                }
                Effect::CancelSearch => {
                    if let Some(engine) = self.engine.as_mut() {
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
                        && let Some(lichess) = &self.lichess
                    {
                        lichess.send(request);
                    }
                    let infos = self.infos_tx.clone();
                    if let Some(gaia) = self.analyst() {
                        let limits = Limits {
                            infinite: true,
                            ..Limits::default()
                        };
                        gaia.analyze(id, position, history, limits, 3, infos);
                    }
                }
                Effect::StopAnalysis => {
                    if self.kind.0 == Opponent::Strong {
                        if let Some(engine) = self.engine.as_mut() {
                            engine.cancel();
                        }
                    } else if let Some(gaia) = self.analyst.as_mut() {
                        gaia.cancel();
                    }
                    // Gaia no longer watching: Maia, put away for it, comes back while the
                    // player moves.
                    if !self.session.watching() {
                        self.bring_back();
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
                    if self.kind.0 == Opponent::Strong
                        && !tutor
                        && let Some(engine) = self.engine.as_mut()
                    {
                        let limits = Limits {
                            infinite: true,
                            ..Limits::default()
                        };
                        engine.search(id, position, history, limits);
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
                        gaia.search(id, position, history, limits);
                        self.hinting = Some(id);
                    }
                }
                Effect::Command(command) => {
                    let now = self.now();
                    let applied = self.ui.on_board_command(&mut self.session, command, now);
                    if applied.preferences_changed
                        && let Some(book) = self.book.as_mut()
                    {
                        // The book chosen on the board wins over the overrides' from now on.
                        book.fixed = false;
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
                        self.maia_options();
                    }
                    self.save(&finished);
                }
                Effect::Persist(kept) => self.persist(kept),
                Effect::Announce(announcement) => {
                    log_announcement(&announcement);
                    if let Some(cue) = femtochess_audio::cue_for(&announcement, self.level) {
                        self.play(cue);
                    }
                    self.say(&announcement);
                }
            }
        }
    }

    /// A request for Lichess, when the board has a network.
    fn online(&self, request: femtochess_lichess::service::Request) {
        if let Some(lichess) = self.lichess.as_ref().filter(|_| self.capabilities.wifi) {
            lichess.send(request);
        }
    }

    /// Keeps the game in progress where a power cut cannot lose it, or forgets it (not in the
    /// scripted runs).
    fn persist(&mut self, kept: Option<Interrupted>) {
        if self.scripted {
            return;
        }
        let done = match kept {
            Some(kept) => self.store.set(interrupted::KEY, kept.to_text().as_bytes()),
            None => self.store.remove(interrupted::KEY),
        };
        if let Err(e) = done {
            warn!("could not keep the game in progress: {e}");
        }
    }

    /// Writes a game to `games/` on the card; a resumed game overwrites its own file.
    fn save(&mut self, finished: &FinishedGame) {
        // The scripted demos leave the card as they found it.
        if self.scripted || !self.card {
            return;
        }
        let path = match self.saved.get(&finished.id) {
            Some(path) => path.clone(),
            None => {
                let utc = self.clock.now().filter(|&s| s >= KNOWN_FROM);
                let zone = zones::named(&self.ui.preferences().time_zone);
                let date = utc.map(|s| zone.local(s));
                let root = self.files.root().to_path_buf();
                let path = games::new_path(date.as_ref(), self.store.as_mut(), |p| {
                    root.join(p).exists()
                });
                self.saved.insert(finished.id, path.clone());
                path
            }
        };
        // The tutor's verdict on the game's last move too (a move that ends the game is saved at
        // once), and its waiting ones given.
        let now = self.now();
        self.ui.tutor_follow(&self.session, now);
        let text = self.pgn(finished);
        match self.files.write(&path, text.as_bytes()) {
            Ok(()) => info!("saved {path}"),
            Err(e) => warn!("could not save {path}: {e}"),
        }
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
        let utc = self.clock.now().filter(|&s| s >= KNOWN_FROM);
        let zone = zones::named(&self.ui.preferences().time_zone);
        let date = utc.map(|s| zone.local(s));
        let utc = utc.map(DateTime::from_unix);
        // The player's rating when it is known; a guest has none.
        let (name, rating) = self.ui.signed(finished.id);
        let you = (name.to_string(), rating);
        let engine = (self.opponent.clone(), self.opponent_elo);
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
                    self.voice_override = None;
                }
                Command::PickBook(_) => {
                    if let Some(book) = self.book.as_mut() {
                        book.fixed = false;
                    }
                }
                _ => {}
            }
        }
        self.applied(applied);
    }

    /// The preferences changed: applied, and kept.
    fn preferences_changed(&mut self) {
        self.apply_preferences();
        // The scripted demos leave the card as they found it.
        if !self.scripted && self.card {
            let text = self.ui.preferences().to_toml();
            match self.files.write(preferences::PATH, text.as_bytes()) {
                Ok(()) => info!("saved {}", preferences::PATH),
                Err(e) => warn!("could not save {}: {e}", preferences::PATH),
            }
        }
    }

    /// What a command or a board command changed.
    fn applied(&mut self, applied: Applied) {
        if applied.voice_recorder
            && let Err(e) = self.store.set(VOICE_KEY, b"1")
        {
            warn!("the voice recorder not asked for: {e}");
        }
        if let Some(power) = applied.power {
            self.power = Some((power, self.now()));
        }
        // The time set by hand: the board's clock, and the screens at once.
        if let Some(seconds) = applied.set_clock {
            match self.clock.set(seconds) {
                Ok(()) => info!("clock: set by hand"),
                Err(e) => warn!("clock: the time set by hand not kept: {e}"),
            }
            self.ui.set_time(self.clock.now(), self.clock.source());
        }
        // The preferences first: a new game's first search goes to its opponent, at its level.
        if self.ui.follow_level(&self.session) || applied.preferences_changed {
            self.preferences_changed();
        }
        self.run(applied.effects);
        for request in applied.online {
            self.online(request);
        }
        if let Some(wifi) = self.wifi.as_ref().filter(|_| self.capabilities.wifi) {
            for request in applied.wifi {
                wifi.send(request);
            }
        }
        if let Some(computers) = self.computers.as_ref().filter(|_| self.capabilities.wifi) {
            for request in applied.computers {
                computers.send(request);
            }
        }
        for request in applied.update {
            self.request_update(request);
        }
        // The install the player said yes to: its screen drawn first, then the install.
        if applied.install {
            self.install_in = Some(1);
        }
        if applied.try_voice {
            self.speak(voice::sample());
        }
        if applied.puzzles_changed {
            self.save_puzzles();
        }
        // The card's games, a few files at a time.
        let mut request = applied.games.filter(|_| self.card);
        while let Some(asked) = request {
            let news = games::answer(&self.files, asked);
            request = self.ui.on_games(news);
        }
        // Their openings: a file is read whole.
        let mut request = applied.repertoire.filter(|_| self.card);
        while let Some(asked) = request {
            let news = repertoires::answer(&self.files, asked);
            request = self.ui.on_repertoire(news);
        }
        if applied.repertoires_changed {
            self.save_repertoires();
        }
        if applied.estimate_changed {
            self.save_estimate();
            self.maia_options();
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
            self.save_progress(puzzle::PATH, &text);
        }
    }

    /// And in their openings.
    fn save_repertoires(&mut self) {
        let text = self.ui.repertoires().to_toml();
        self.save_progress(repertoire::PATH, &text);
    }

    /// And their rating by their games.
    fn save_estimate(&mut self) {
        let text = self.ui.estimate().to_toml();
        self.save_progress(estimate::PATH, &text);
    }

    /// Keeps a progress, written beside the old one before it takes its place: a power cut loses
    /// the last puzzle or line at most.
    fn save_progress(&mut self, path: &str, text: &str) {
        // The scripted demos leave the card as they found it.
        if self.scripted || !self.card {
            return;
        }
        let part = format!("{path}.part");
        let done = self
            .files
            .write(&part, text.as_bytes())
            .and_then(|()| self.files.rename(&part, path));
        if let Err(e) = done {
            warn!("could not save {path}: {e}");
        }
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
            .map(|c| c.0.clone());
        let new_computer = computer != self.engines.computer.as_ref().map(|c| c.0.clone());
        if new_computer {
            let secrets = &self.secrets;
            self.engines.computer = computer.and_then(|id| {
                let token = secrets().get(&femtochess_remote::service::token_key(&id))?;
                Some((id, token))
            });
            if let Some(analyst) = self.analyst.take() {
                analyst.close();
            }
            if let Some(judge) = self.judge.take() {
                judge.close();
            }
        }
        let wanted = (
            self.plays(prefs.opponent),
            prefs.vintage.clone(),
            prefs.vintage_level,
            prefs.vintage_module.clone(),
        );
        if wanted != self.kind || (new_computer && self.kind.0 == Opponent::Strong) {
            self.replace_opponent(wanted, prefs.elo);
        }
        self.level = self.level_override.unwrap_or(sound_level(prefs.sound));
        // The voice's index is read here, its pages' positions on the loudspeaker's thread, which
        // then reads its clips from the card as it says them.
        let wanted = self.voice_override.clone().unwrap_or(prefs.voice.clone());
        if let Some(speaker) = self.speaker.as_mut()
            && wanted != self.voice
        {
            let opened = match wanted.as_deref().map(|name| open_voice(&self.files, name)) {
                Some(Ok(open)) => speaker.open_voice(open).map(|()| true),
                Some(Err(e)) => {
                    warn!("no voice {}: {e}", wanted.as_deref().unwrap_or_default());
                    speaker.set_voice(None).map(|()| false)
                }
                None => speaker.set_voice(None).map(|()| false),
            };
            self.voice = match opened {
                Ok(found) => wanted.filter(|_| found),
                Err(e) => {
                    warn!("no voice: {e}");
                    None
                }
            };
            if let Some(name) = &self.voice {
                info!("voice: {name}");
            }
        }
        if let Some(book) = self.book.as_mut()
            && !book.fixed
            && book.loaded != prefs.book
        {
            let opened = prefs.book.as_deref().and_then(|name| {
                engines::open_book(self.files.open(&format!("{}/{name}", books::DIR)), name)
            });
            if let Ok(mut slot) = book.slot.lock() {
                *slot = opened;
            }
            book.loaded.clone_from(&prefs.book);
        }
        if self.kind.0 == Opponent::Vintage
            && let Some(engine) = self.engine.as_mut()
        {
            // A machine in real time, switched on during the player's turn or not; the scripted
            // demos must not wait for its time.
            let speed = if self.scripted {
                VintageSpeed::Fast
            } else {
                prefs.vintage_speed
            };
            engine.set_option(femtochess_retro::follow::REAL_TIME, speed.option());
        }
        self.maia_options();
    }

    /// Maia's options from the preferences (once it comes back when it is put away).
    fn maia_options(&mut self) {
        if !self.maia {
            return;
        }
        let prefs = self.ui.preferences();
        let elo = prefs.elo;
        self.opponent = format!("Maia {elo}");
        self.opponent_elo = Some(elo);
        // The scripted demos must not wait for a human's time.
        let human_time = prefs.human_time && !self.scripted;
        // Its opponent at the player's rating, or Maia's level when it is unknown (as the
        // reference's `Elo` option).
        let opponent = self.ui.player_rating().elo;
        let Some(engine) = self.engine.as_mut() else {
            return;
        };
        engine.set_option("HumanTime", if human_time { "true" } else { "false" });
        // Maia at its level.
        engine.set_option("SelfElo", &elo.to_string());
        engine.set_option("OppoElo", &opponent.to_string());
    }

    /// Feeds everything that arrived since the last tick, then lets time pass: the wall clock's
    /// time for the screens, the clock at rest when it is due.
    #[expect(clippy::too_many_lines, reason = "to be split by #285")]
    pub fn tick(&mut self) {
        self.ui.set_time(self.clock.now(), self.clock.source());
        while let Ok(event) = self.board_events.try_recv() {
            match event {
                BoardEvent::Occupancy(fields) => self.occupancy = Some(fields),
                BoardEvent::Pieces(codes) | BoardEvent::LogicalPieces(codes) => {
                    if self.log_pieces {
                        self.log_pieces = false;
                        info!("board: its pieces {}", placement(&codes));
                    }
                    // A piece moved wakes the clock at rest.
                    if self.last_codes != Some(codes) {
                        let now = self.now();
                        self.ui.activity(now);
                    }
                    self.last_codes = Some(codes);
                    if self.ui.phone_mode()
                        && let Some((_, board)) = self.phone.as_mut()
                    {
                        board.set_pieces(&codes);
                    }
                    let effects = if matches!(event, BoardEvent::LogicalPieces(_)) {
                        self.session.on_logical_board(&codes, self.now())
                    } else {
                        self.session.on_board(&codes, self.now())
                    };
                    // Home or the game: a game the board starts shows, but not its first reading's.
                    self.ui.on_board(&self.session);
                    if self.ui.follow_level(&self.session) {
                        self.preferences_changed();
                    }
                    self.run(effects);
                }
                BoardEvent::Connected { trademark } => {
                    info!("board: connected, {trademark:?}");
                    self.log_pieces = true;
                    self.link_status = LinkStatus::Connected(trademark);
                }
                BoardEvent::Draw => {
                    info!("board: draw declared");
                    let effects = self.session.on_board_draw(self.now());
                    self.run(effects);
                }
                BoardEvent::Note(note) => info!("board: {note}"),
                BoardEvent::Disconnected(why) => {
                    self.occupancy = None;
                    self.sent_move = None;
                    info!("board lost: {why}");
                    // Without a link, the screen says why itself.
                    self.link_status = if self.capabilities.eboard {
                        LinkStatus::Lost(why)
                    } else {
                        LinkStatus::Quiet
                    };
                    let effects = self.session.on_board_lost(self.now());
                    self.run(effects);
                }
            }
        }
        // The engines built on their threads meanwhile.
        if let Some(built) = self.engine.as_mut().and_then(EngineWorker::try_built) {
            match built {
                Ok(took) => {
                    // In the place of an engine that could not be built.
                    if let Some(engine) = &self.engine
                        && engine.name() == Provisional::NAME
                    {
                        self.opponent = Provisional::NAME.to_string();
                        self.opponent_elo = None;
                        self.maia = false;
                    }
                    info!("engine: {} built in {took:.1?}", self.opponent);
                }
                Err(e) => warn!("engine: {e}"),
            }
        }
        if let Some(built) = self.analyst.as_mut().and_then(EngineWorker::try_built) {
            match built {
                Ok(took) => info!(
                    "analysis: Gaia built in {took:.1?}, beside {}",
                    self.beside()
                ),
                Err(e) => warn!("analysis: {e}"),
            }
        }
        if let Some(built) = self.tutor_maia.as_mut().and_then(EngineWorker::try_built) {
            match built {
                Ok(took) => info!(
                    "tutor: its Maia built in {took:.1?}, beside {}",
                    self.beside()
                ),
                Err(e) => warn!("tutor: {e}"),
            }
        }
        while let Ok(info) = self.infos.try_recv() {
            // The tutor's (an opponent's search it hears too), or the session's analysis.
            if let Some(info) = self.tutor_info(info) {
                self.ui.on_analysis(&self.session, info.id, info.analysis);
            }
        }
        while let Ok(policy) = self.policies.try_recv() {
            self.tutor_policy(policy);
        }
        while let Ok(reply) = self.replies.try_recv() {
            let now = self.now();
            // The tutor's own searches answer nobody.
            if self.tutor.owns(reply.id) {
                self.tutor_searched(reply.id);
                continue;
            }
            if self.hinting == Some(reply.id) {
                self.hinting = None;
            }
            // A hint, not a move of the game.
            if self.session.hint_id() == Some(reply.id) {
                if let Err(e) = &reply.result {
                    warn!("hint: {e}");
                }
                if let Ok(Some(result)) = reply.result {
                    let position = self.session.game().current();
                    if position.is_legal(result.best) {
                        info!(
                            "game: the hint, {} ({})",
                            SanPlus::from_move(position.clone(), result.best),
                            result.best.to_uci(CastlingMode::Standard)
                        );
                    }
                    self.ui.on_hint(&self.session, reply.id, result.best);
                }
                // The hint given: Maia, put away for it, comes back while the player thinks.
                if !self.session.watching() {
                    self.bring_back();
                }
                continue;
            }
            self.show_who_answers(reply.engine);
            let effects = match reply.result {
                Ok(Some(result)) => self.session.on_engine_move(reply.id, result.best, now),
                // No move in a position that has some: the engine gives up.
                Ok(None) => self.session.on_engine_gave_up(reply.id, now),
                // The computer it runs on does not answer: the game waits for it.
                Err(e) => {
                    warn!("engine: {e}");
                    if self.session.on_engine_failed(reply.id, now) {
                        self.ask_again = Some(now + ASK_AGAIN);
                    }
                    continue;
                }
            };
            self.run(effects);
        }
        let now = self.now();
        if self.ask_again.is_some_and(|at| now >= at) {
            self.ask_again = None;
            let effects = self.session.ask_again(now);
            self.run(effects);
        }
        self.serve_phone();
        self.poll_web();
        self.variation_tick();
        let wired = self.local_network.as_ref().and_then(|n| n.ethernet_ip());
        // With no station driver there is no Wi-Fi setup to keep available
        // offline. Expose network services only while Ethernet has a lease.
        if self.wifi.is_none()
            && self.lichess.is_some()
            && self.capabilities.wifi != wired.is_some()
        {
            let mut capabilities = self.capabilities.clone();
            capabilities.wifi = wired.is_some();
            self.set_capabilities(capabilities);
        }
        self.ui.on_ethernet(wired, self.wifi.is_some());
        while let Some(state) = self
            .wifi
            .as_ref()
            .and_then(femtochess_wifi::service::Service::poll)
        {
            self.ui.on_wifi(state);
        }
        while let Some(event) = self
            .computers
            .as_ref()
            .and_then(femtochess_remote::service::Service::poll)
        {
            let applied = self.ui.on_computers(event);
            self.applied(applied);
        }
        self.updates_tick();
        while let Some(event) = self
            .lichess
            .as_ref()
            .and_then(femtochess_lichess::service::Service::poll)
        {
            let now = self.now();
            let applied = self.ui.on_lichess(&mut self.session, event, now);
            self.run(applied.effects);
            for request in applied.online {
                self.online(request);
            }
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

    fn request_update(&mut self, request: femtochess_update::Request) {
        let Some(updates) = self.updates.as_ref().filter(|_| self.capabilities.wifi) else {
            return;
        };
        self.ui.update_requested(&request);
        if !updates.send(request) {
            self.updates = None;
            self.ui
                .on_update(UpdateState::Failed(UpdateFailure::Offline), self.now());
        }
    }

    /// The updates: their news for the screens; a new firmware confirmed once it has run a
    /// while; the install the player said yes to; the check made by itself.
    fn updates_tick(&mut self) {
        let now = self.now();
        while let Some(state) = self
            .updates
            .as_ref()
            .and_then(femtochess_update::Service::poll)
        {
            self.ui.on_update(state, now);
        }
        if self.confirm && now >= self.confirm_after {
            self.confirm = false;
            self.confirm_update();
        }
        match self.install_in.take() {
            Some(0) => self.install(),
            Some(ticks) => self.install_in = Some(ticks - 1),
            None => {}
        }
        if self.check_due(now) {
            info!("updates: the day's check");
            self.request_update(femtochess_update::Request::Check);
            self.checked = Some(now);
            if let Some(utc) = self.clock.now().filter(|&s| s >= KNOWN_FROM) {
                self.checked_utc = Some(utc);
                if !self.scripted
                    && let Err(e) = self.store.set(CHECKED_KEY, utc.to_string().as_bytes())
                {
                    warn!("updates: the check's time not kept: {e}");
                }
            }
        }
    }

    /// Whether to look for a release now, unasked: once a day, with either uplink up, nothing under way,
    /// out of a game (online or on the board).
    fn check_due(&self, now: Duration) -> bool {
        let up = self.capabilities.wifi && self.ui.online();
        if !self.update_config.automatic
            || self.updates.is_none()
            || !up
            || !self.ui.update_idle()
            || self.ui.game_in_progress(&self.session)
            || self
                .checked
                .is_some_and(|at| now.saturating_sub(at) < CHECK_EVERY)
        {
            return false;
        }
        // A day since the last one, before this start too, when the time is known.
        match (
            self.clock.now().filter(|&s| s >= KNOWN_FROM),
            self.checked_utc,
        ) {
            (Some(utc), Some(last)) => utc < last || utc - last >= CHECK_EVERY.as_secs(),
            _ => true,
        }
    }

    /// The firmware has run a while since this start: it works. A new firmware's version is
    /// kept then, so that its next starts say nothing.
    fn confirm_update(&mut self) {
        let done = match self.update.as_mut() {
            Some(update) => update.confirm(),
            None => Ok(()),
        };
        match done {
            Ok(()) if self.first_start => {
                info!("updates: firmware {} confirmed", self.version);
                if let Err(e) = self.store.set(RAN_KEY, self.version.as_bytes()) {
                    warn!("updates: the version confirmed not kept: {e}");
                }
            }
            Ok(()) => info!(
                "updates: firmware {} ran a while: this start confirmed",
                self.version
            ),
            Err(e) => warn!("updates: firmware {} not confirmed: {e}", self.version),
        }
    }

    /// Installs the firmware downloaded, as the player said: made ready, then the board restarts.
    fn install(&mut self) {
        let now = self.now();
        let done = match self.update.as_mut() {
            Some(update) => update.install(femtochess_update::FIRMWARE),
            None => Err(std::io::ErrorKind::Unsupported.into()),
        };
        match done {
            Ok(()) => {
                info!("updates: the firmware installs as the board restarts");
                self.power = Some((Power::Restart, now));
            }
            Err(e) => {
                warn!("updates: the firmware not installed: {e}");
                self.ui
                    .on_update(UpdateState::Failed(UpdateFailure::Install), now);
            }
        }
    }

    /// The firmware's version.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The fields the board's lights should show, in the board's numbering, as PicoChess lights
    /// them: what a phone app asks (the Pegasus emulation's lights); else the squares to correct
    /// on a board shown wrong; else the engine's move to play; else the hint; a puzzle's, or an
    /// opening's line's, while one is on the board. None otherwise.
    pub fn board_lights(&self) -> Vec<Field> {
        let squares: Vec<Square> = if let Some(phone) = self.ui.lit_by_phone() {
            phone.to_vec()
        } else if self.session.board_lost() {
            Vec::new()
        } else if self.web_lights > self.now()
            && !self.session.remote()
            && !self.ui.game_in_progress(&self.session)
        {
            vec![Square::A1, Square::A8, Square::H1, Square::H8]
        } else if let Some(squares) = self.ui.puzzle_lights().or_else(|| self.ui.opening_lights()) {
            squares
        } else if let Some(fixes) = self.session.corrections().filter(|f| !f.is_empty()) {
            fixes
                .iter()
                .map(|fix| match *fix {
                    Correction::Put { square, .. } | Correction::Clear { square } => square,
                })
                .collect()
        } else if let Phase::EngineMoveToPlay(m) = self.session.phase() {
            move_squares(m)
        } else if let Some(m) = self.ui.hint_move(&self.session) {
            move_squares(m)
        } else {
            Vec::new()
        };
        let orientation = self.session.field_orientation();
        squares.into_iter().map(|s| orientation.field(s)).collect()
    }

    /// Updates display lights and commits engine replies independently.
    fn light_board(&mut self) {
        let Some(requests) = &self.board_requests else {
            return;
        };
        let lights = self.board_lights();
        if lights != self.lit {
            if requests.send(BoardRequest::Lights(lights.clone())).is_err() {
                self.board_requests = None;
                return;
            }
            self.lit = lights;
        }

        // A hint, correction or phone LED is never a move. Wait until the
        // physical board agrees with the position the reply was chosen for.
        let session = &self.session;
        let Phase::EngineMoveToPlay(mv) = session.phase() else {
            self.sent_move = None;
            return;
        };
        if session.board_lost() {
            self.sent_move = None;
            return;
        }
        let key = (session.game_id(), session.game().ply_count(), mv);
        if self.sent_move == Some(key)
            || session.suspended()
            || session.actual_board() != Some(session.game().current().board())
        {
            return;
        }
        if let Some(before) = self.last_codes {
            if requests
                .send(BoardRequest::EngineMove {
                    mv,
                    before: Box::new(before),
                    flip_opening: session.logical_board()
                        && session.facing() == Color::Black
                        && session.game().ply_count() == 0
                        && session.game().current() == &femtochess_core::shakmaty::Chess::default(),
                })
                .is_err()
            {
                self.board_requests = None;
            }
            self.sent_move = Some(key);
        }
    }

    /// The Pegasus emulation: the app's connection, its commands, and what to send it.
    fn serve_phone(&mut self) {
        let Some((mut uart, mut board)) = self.phone.take() else {
            return;
        };
        while let Some(event) = uart.poll() {
            let now = self.now();
            match event {
                BleEvent::Connected => {
                    info!("phone app connected");
                    if let Some(codes) = &self.last_codes {
                        board.set_pieces(codes);
                    }
                    let effects = self.ui.phone_connected(&mut self.session, now);
                    self.run(effects);
                }
                BleEvent::Disconnected => {
                    info!("phone app disconnected");
                    let effects = self.ui.phone_disconnected(&mut self.session, now);
                    self.run(effects);
                }
                BleEvent::Received(data) => {
                    for event in board.receive(&data) {
                        match event {
                            pegasus::Event::Unlocked => info!("phone app unlocked the board"),
                            pegasus::Event::Leds(leds) => {
                                let orientation = self.session.field_orientation();
                                let squares =
                                    leds.fields.iter().map(|&f| orientation.square(f)).collect();
                                self.ui.phone_lights(squares);
                                self.play(Cue::EngineMove);
                            }
                            pegasus::Event::LedsOff => self.ui.phone_lights(Vec::new()),
                        }
                    }
                }
            }
        }
        for message in board.take_notifications() {
            uart.notify(&message);
        }
        self.phone = Some((uart, board));
    }

    /// Says a move or the end, after its cue.
    fn say(&mut self, announcement: &Announcement) {
        if self.level == Level::Off {
            return;
        }
        let ids = match announcement {
            Announcement::EngineMove(played) => voice::move_clips(&played.before, played.m),
            Announcement::Moved(played)
                if !played.by_engine && self.ui.preferences().speak == Speak::Both =>
            {
                voice::move_clips(&played.before, played.m)
            }
            Announcement::GameOver(end) => voice::end_clips(*end),
            _ => return,
        };
        self.speak(ids);
    }

    /// Says clips with the voice, after what is queued: the loudspeaker's voice thread decodes
    /// them, the application does not wait.
    fn speak(&mut self, ids: Vec<String>) {
        if self.level == Level::Off {
            return;
        }
        if let (Some(_), Some(speaker)) = (&self.voice, &mut self.speaker) {
            speaker.say(ids);
        }
    }

    /// Plays a cue at once over what the voice says, else after what is queued.
    fn play(&mut self, cue: Cue) {
        if self.level != Level::Off
            && let Some(speaker) = &mut self.speaker
        {
            speaker.cue(cue);
        }
    }

    /// Shows the view on the device's screen (it is drawn again only where it changed).
    pub fn draw(&self, screen: &Screen) {
        screen.window().set_screen_off(self.ui.screen_off());
        if self.ui.screen_off() {
            return;
        }
        screen.show(ui_model::view(
            &self.session,
            &self.ui,
            &self.opponent,
            self.now(),
        ));
        screen.window().set_link_status(
            ui_model::text::link_status(self.ui.language(), &self.link_status).into(),
        );
    }
}

/// A board snapshot as a FEN placement, its eighth rank first as the board sends it (`?` for a
/// code that is no piece), for the log.
fn placement(codes: &[PieceCode; 64]) -> String {
    let ranks: Vec<String> = codes
        .chunks(8)
        .map(|rank| {
            let mut row = String::new();
            let mut empty = 0;
            for &code in rank {
                match code {
                    PieceCode::Empty => empty += 1,
                    code => {
                        if empty > 0 {
                            row.push_str(&empty.to_string());
                            empty = 0;
                        }
                        row.push(code.fen_char().unwrap_or('?'));
                    }
                }
            }
            if empty > 0 {
                row.push_str(&empty.to_string());
            }
            row
        })
        .collect();
    ranks.join("/")
}

/// A move's squares, from then to (the king's for castling, as UCI writes it).
fn move_squares(m: Move) -> Vec<Square> {
    match m.to_uci(CastlingMode::Standard) {
        UciMove::Normal { from, to, .. } => vec![from, to],
        _ => Vec::new(),
    }
}

/// Logs what happened to the game: the moves (their SAN, and their squares as UCI writes them,
/// the engine's to be played on the board), takebacks, the end, the board's commands; the log
/// is what a board under test or a scripted run has to go by.
fn log_announcement(announcement: &Announcement) {
    let uci = |m: Move| m.to_uci(CastlingMode::Standard).to_string();
    match announcement {
        Announcement::NewGame => info!("game: a new game"),
        Announcement::Moved(played) => info!(
            "game: {} ({}) on the board, by {}",
            played.san,
            uci(played.m),
            if played.by_engine {
                "the engine"
            } else {
                "the player"
            }
        ),
        Announcement::EngineMove(played) => info!(
            "game: the engine plays {} ({}), to be played on the board",
            played.san,
            uci(played.m)
        ),
        Announcement::BoardWrong => info!("game: the board shows another position"),
        Announcement::BoardFixed => info!("game: the board is right again"),
        Announcement::BoardLost => info!("game: the board's link lost"),
        Announcement::BoardBack => info!("game: the board's link back"),
        Announcement::GameResumed => info!("game: resumed"),
        Announcement::TakenBack(moves) => info!("game: {moves} move(s) taken back"),
        Announcement::GameOver(end) => info!("game: over, {end:?}"),
        Announcement::Command(command) => info!("game: the board's command {command:?}"),
        Announcement::TrainingDone => info!("training: done"),
    }
}

/// The network's services, each on its own thread.
struct Services {
    lichess: Service,
    computers: femtochess_remote::service::Service,
    wifi: Option<femtochess_wifi::service::Service>,
    updates: femtochess_update::Service,
}

/// What the updates' service starts with: the card, where the releases are, the firmware's
/// version, and the board's threads, which start its own.
struct UpdateService {
    files: FolderFiles,
    source: femtochess_update::Source,
    version: String,
    threads: Arc<dyn Threads>,
}

impl Services {
    fn start(
        network: Network,
        secrets: &dyn Fn() -> Box<dyn Secrets>,
        scripted: bool,
        update: &UpdateService,
    ) -> Services {
        let running = femtochess_update::Version::parse(&update.version).unwrap_or_else(|e| {
            warn!("updates: {e}: any firmware is newer");
            femtochess_update::Version {
                major: 0,
                minor: 0,
                patch: 0,
                pre: String::new(),
                build: String::new(),
            }
        });
        Services {
            updates: femtochess_update::Service::start(
                update.threads.as_ref(),
                network.http.clone(),
                Box::new(update.files.clone()),
                update.source.clone(),
                running,
            ),
            lichess: Service::start_with_network(
                network.http,
                secrets(),
                femtochess_lichess::signin::PORT,
                Some(network.local.clone()),
            ),
            computers: femtochess_remote::service::Service::start(network.local, secrets()),
            // The scripted runs remember no network, and take any free port.
            wifi: network.wifi.map(|wifi| {
                femtochess_wifi::service::Service::start(
                    wifi,
                    if scripted {
                        Box::new(MemorySecrets::default())
                    } else {
                        secrets()
                    },
                    if scripted { 0 } else { network.wifi_port },
                )
            }),
        }
    }
}

/// An engine on its own thread, started by the board: a big one built there (Gaia on its own
/// thread, [`femtochess_platform::GAIA_THREAD`]), a small one built before.
fn launch(
    threads: &dyn Threads,
    ready: Ready,
    replies: Sender<Reply>,
    min_time: Duration,
) -> std::io::Result<EngineWorker> {
    match ready {
        Ready::Built(engine) => EngineWorker::spawn_on(engine, replies, min_time, |run| {
            threads.spawn(ENGINE_THREAD, run)
        }),
        Ready::Make { thread, make } => {
            EngineWorker::build_on(make, replies, min_time, |run| threads.spawn(thread, run))
        }
    }
}

/// `ready`, with the provisional engine in its place if it cannot be built (Maia's weights gone
/// from the card): the opponent brought back without waiting always plays.
fn or_provisional(ready: Ready, seed: u64) -> Ready {
    match ready {
        Ready::Make { thread, make } => Ready::Make {
            thread,
            make: Box::new(move |stop| {
                make(stop).or_else(|e| {
                    if !stop.is_stopped() {
                        warn!("engine: {e}; the provisional engine plays");
                    }
                    Ok(Box::new(Provisional::new(seed)) as Box<dyn Engine>)
                })
            }),
        },
        built @ Ready::Built(_) => built,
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

/// The voices of the card's `voices/`, as their indexes describe them.
fn card_voices(files: &FolderFiles) -> voice::Voices {
    let Ok(entries) = std::fs::read_dir(files.root().join(voice::DIR)) else {
        return voice::Voices::default();
    };
    let packs = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|file| file.strip_suffix(".opus").map(str::to_string))
        .filter_map(|name| {
            let (_, index) = voice::paths(&name);
            let text = files.read(&index).ok()?;
            match voice::About::read(&String::from_utf8_lossy(&text)) {
                Ok(about) => Some((name, about)),
                Err(e) => {
                    warn!("voice {name}: {e}");
                    None
                }
            }
        })
        .collect();
    voice::Voices::new(packs)
}

/// A voice of the card's `voices/`, by its pack's name: its index read and its sound's file
/// opened, and what is left to do to say with it, some hundreds of small reads.
fn open_voice(
    files: &FolderFiles,
    pack: &str,
) -> std::io::Result<impl FnOnce() -> Result<Voice, voice::Error> + Send + 'static> {
    let (sound, json) = voice::paths(pack);
    let index = String::from_utf8_lossy(&files.read(&json)?).into_owned();
    // Its pages' headers are read one by one, some 3 KB apart, and a seek empties the buffer: with
    // the usual 8 KB, that read 2.3 MB of a voice of 0.8 MB. The clips are read a page at a time,
    // past the buffer.
    let source = files.open_with(512, &sound)?;
    Ok(move || voice::Pack::open(source, &index))
}

fn sound_level(level: SoundLevel) -> Level {
    match level {
        SoundLevel::Off => Level::Off,
        SoundLevel::Essential => Level::Essential,
        SoundLevel::All => Level::All,
    }
}

#[cfg(test)]
mod tests;
