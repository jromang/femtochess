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
//! - [`App::power_due`] says when the player switched the board off or restarted it, and
//!   [`App::close`] saves the game in progress before.
//!
//! The simulator calls it from Slint's event loop, a board from its own.

mod card;
mod engines;
mod games;
mod secrets;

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
use femtochess_core::game::GameEnd;
use femtochess_core::interrupted::{self, Interrupted};
use femtochess_core::movedetect::Correction;
use femtochess_core::openings::{self, Openings};
use femtochess_core::pgn;
use femtochess_core::preferences::{self, Opponent, Preferences, SoundLevel, Speak, VintageSpeed};
use femtochess_core::reader::{BoardEvent, BoardRequest};
use femtochess_core::session::{Announcement, Effect, FinishedGame, Phase, Session, Settings};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{CastlingMode, Color, Move, Square};
use femtochess_core::zones;
use femtochess_eboard_proto::pegasus::{self, PegasusBoard};
use femtochess_eboard_proto::{Field, PieceCode};
use femtochess_engines::worker::{EngineWorker, Info, Reply};
use femtochess_engines::{Engine, Limits};
use femtochess_lichess::service::Service;
use femtochess_platform::{
    AudioOut, BleEvent, BleUart, Capabilities, DateTime, Files, Http, KNOWN_FROM, LocalNetwork,
    Part, Secrets, Store, Threads, WallClock, Wifi,
};
use femtochess_ui::{DeviceWindow, Screen};
use femtochess_ui_model::{self as ui_model, Applied, Command, Power, Ui, VOICE_LANGUAGES};
use log::{info, warn};

pub use card::FolderFiles;
pub use engines::engine_limits;
use engines::{Built, EngineBook, Engines, Error, Remote};
pub use secrets::MemorySecrets;

/// How often the host feeds the session and redraws the screen.
pub const TICK: Duration = Duration::from_millis(50);
/// The provisional engine answers at once; make it look like it thinks.
pub const MIN_THINKING: Duration = Duration::from_millis(800);
/// How long the switch-off or restart notice stays before the board does it.
pub const POWER_DELAY: Duration = Duration::from_millis(1500);
/// How long Gaia thinks over a hint.
const HINT_TIME: Duration = Duration::from_millis(1500);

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
    pub link_status: String,
    /// Where else Maia's weights may be, after the card's `engines/maia3/`.
    pub maia_dir: Option<PathBuf>,
    pub overrides: Overrides,
}

/// What the host forces over the preferences (the simulator's command line).
#[derive(Clone, Debug, Default)]
pub struct Overrides {
    /// `provisional`, a Maia-3 model name (`maia3-5m`, `maia3-23m`), a weights file, `gaia`, or
    /// a vintage program.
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
}

impl std::fmt::Debug for Parts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Parts")
            .field("capabilities", &self.capabilities)
            .field("card", &self.card)
            .finish_non_exhaustive()
    }
}

/// The radio's side: Wi-Fi, HTTPS, the local network.
pub struct Network {
    pub wifi: Box<dyn Wifi>,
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
    /// The first engine built (Maia's weights read, a machine's ROM…).
    pub engine: Duration,
    /// The whole of [`App::new`]: the card read (the preferences, the openings, the opening
    /// tree, the books, the voices, the ROMs), the engine built, the services started.
    pub start: Duration,
}

/// The application.
pub struct App {
    session: Session,
    engine: EngineWorker,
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
    voice_override: Option<Option<String>>,
    ui: Ui,
    /// The Pegasus emulation, when it is on.
    phone: Option<(Box<dyn BleUart>, PegasusBoard)>,
    /// The last pieces seen, for the app when it connects.
    last_codes: Option<[PieceCode; 64]>,
    /// Where the e-board's lights are asked for, and the fields last asked.
    board_requests: Option<Sender<BoardRequest>>,
    lit: Vec<Field>,
    /// The board's first snapshot since it answered is to be logged.
    log_pieces: bool,
    /// The engine is Maia, whose Elo follows the preferences.
    maia: bool,
    /// The kind of opponent the engine plays, and the vintage program at its level; another
    /// engine is built when the preferences change.
    kind: (Opponent, String, u8),
    /// What builds the engines: the card, the overrides, a seed; and where they answer.
    engines: Engines,
    reply_tx: Sender<Reply>,
    /// Gaia watching or giving hints, when it is not the opponent (one Gaia at a time).
    analyst: Option<EngineWorker>,
    /// Gaia's news while it analyses.
    infos_tx: Sender<Info>,
    infos: Receiver<Info>,
    /// The engine's opening book (none for Maia, which plays its own openings).
    book: Option<EngineBook>,
    started: Instant,
    board_events: Receiver<BoardEvent>,
    replies: Receiver<Reply>,
    link_status: String,
    /// Lichess: the account and the games, off the screen's thread.
    lichess: Option<Service>,
    /// Wi-Fi, off the screen's thread.
    wifi: Option<femtochess_wifi::service::Service>,
    /// The computers of the network, off the screen's thread.
    computers: Option<femtochess_remote::service::Service>,
    /// The network's parts, while the device has no Wi-Fi: its services start when it has.
    waiting_network: Option<Network>,
    /// What the device has, as the application uses it: as the host declares it, less the parts
    /// it did not give.
    capabilities: Capabilities,
    /// Switched off or restarted from the board, at this time: the host does it a moment later,
    /// its notice read.
    power: Option<(Power, Duration)>,
    timings: Timings,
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
        let begun = Instant::now();
        let Config {
            scripted,
            seed,
            link_status,
            maia_dir,
            overrides,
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
        } = parts;
        let Overrides {
            engine,
            elo,
            sounds,
            voice,
            book,
            rest_after,
        } = overrides;
        let files = FolderFiles::new(sd.clone());
        let mut prefs = match files.read(preferences::PATH) {
            Ok(bytes) => {
                let (prefs, problems) = Preferences::from_toml(&String::from_utf8_lossy(&bytes));
                problems.iter().for_each(|p| warn!("{p}"));
                prefs
            }
            Err(_) => Preferences::default(),
        };
        if let Some(elo) = elo {
            prefs.elo = elo.clamp(preferences::ELO_MIN, preferences::ELO_MAX);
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
                let _ = lost.send(BoardEvent::Disconnected(
                    "no link to an e-board on this device".into(),
                ));
                events
            }
        };

        let (reply_tx, replies) = mpsc::channel();
        let (infos_tx, infos) = mpsc::channel();
        // `--engine turochamp`, `microchess`, `rebel5`, `mm4` or `mm5` chooses that vintage
        // opponent for this run.
        let (choice, kind) = match engine.as_deref() {
            Some("gaia") => (None, Opponent::Strong),
            Some(name) if preferences::VINTAGE.contains(&name) => {
                if prefs.vintage != name {
                    prefs.vintage_level = preferences::default_vintage_level(name);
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
        let tables = femtochess_tablebase::Tablebases::open(&sd.join(femtochess_tablebase::DIR));
        match &tables {
            Some(t) => info!(
                "endgame tables: {} files, up to {} pieces",
                t.count(),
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
            sd: sd.clone(),
            book,
            seed,
            computer,
            remote,
        };
        // Gaia when its network is on the card, or a computer's engine in its place; else the
        // human-like opponent stands in.
        let strong = engines.gaia_network().exists() || engines.computer.is_some();
        info!(
            "strong opponent: {}",
            if strong {
                "Gaia"
            } else {
                "none (no Gaia network on the card)"
            }
        );
        let building = Instant::now();
        let built = engines.build(
            if kind == Opponent::Strong && !strong {
                Opponent::HumanLike
            } else {
                kind
            },
            &prefs.vintage,
            prefs.vintage_level,
            prefs.elo,
        )?;
        let engine_time = building.elapsed();
        let opponent_elo = built.elo;
        let maia = opponent_elo.is_some();
        let engine_book = built.book;
        let engine = spawn(
            threads.as_ref(),
            built.engine,
            reply_tx.clone(),
            MIN_THINKING,
        )?;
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
        let openings = match files.read(openings::PATH) {
            Ok(bytes) => {
                let (openings, problems) = Openings::from_tsv(&String::from_utf8_lossy(&bytes));
                problems.iter().take(3).for_each(|p| warn!("{p}"));
                info!("opening names: {}", openings.len());
                openings
            }
            Err(_) => Openings::default(),
        };
        // The strong opponent the device cannot offer now stays in the preferences; the
        // human-like one plays in its place.
        let plays = if prefs.opponent == Opponent::Strong && !strong {
            Opponent::HumanLike
        } else {
            prefs.opponent
        };
        let kind = (plays, prefs.vintage.clone(), prefs.vintage_level);
        let mut available = vec![Opponent::HumanLike, Opponent::Vintage];
        if engines.gaia_network().exists() {
            available.insert(1, Opponent::Strong);
        }
        let mut ui = Ui::new(prefs, available, seed);
        ui.set_capabilities(capabilities.clone());
        ui.set_rest_after(rest_after);
        ui.set_time(clock.now(), clock.source());
        ui.set_openings(openings);
        // The opening tree, for the analysis: what players do in each position.
        match files
            .open(femtochess_otree::PATH)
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
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => warn!("opening tree: {e}"),
        }
        let books = files
            .read(books::INI)
            .map(|bytes| Books::from_ini(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_default();
        info!("opening books: {}", books.len());
        ui.set_books(books);
        // The voices on the card, for the settings.
        let voices: Vec<String> = VOICE_LANGUAGES
            .iter()
            .flat_map(|(code, _)| ["m", "f"].map(|g| format!("{code}-{g}")))
            .filter(|name| {
                let (sound, index) = voice::paths(name);
                files.open(&sound).is_ok() && files.read(&index).is_ok()
            })
            .collect();
        ui.set_voices(voices);
        let offered = engines::vintages(&sd);
        info!("vintage programs: {}", offered.join(", "));
        ui.set_vintages(offered);
        let (lichess, computers, wifi) = match network {
            Some(network) => {
                let services = Services::start(network, secrets.as_ref(), scripted);
                (
                    Some(services.lichess),
                    Some(services.computers),
                    Some(services.wifi),
                )
            }
            None => (None, None, None),
        };
        let mut app = App {
            session,
            ui,
            phone,
            last_codes: None,
            board_requests: board_requests.filter(|_| capabilities.eboard),
            lit: Vec::new(),
            log_pieces: true,
            maia,
            kind,
            engines,
            reply_tx,
            analyst: None,
            infos_tx,
            infos,
            book: engine_book,
            level_override,
            scripted,
            voice: None,
            voice_override: voice,
            opponent: engine.name().to_string(),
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
            engine,
            started: Instant::now(),
            board_events,
            replies,
            link_status,
            lichess,
            computers,
            wifi,
            waiting_network,
            capabilities,
            power: None,
            timings: Timings::default(),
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
        Ok(app)
    }

    /// The time since the application started, the session's clock.
    pub fn now(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn session(&self) -> &Session {
        &self.session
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
                    })
                }
                Err(e) => warn!("the computers of the network: {e}"),
            }
            let services = Services::start(network, self.secrets.as_ref(), self.scripted);
            self.lichess = Some(services.lichess);
            self.computers = Some(services.computers);
            self.wifi = Some(services.wifi);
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
        self.engines.computer.is_some() || self.engines.gaia_network().exists()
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
    /// built when first needed. `None` without its network.
    fn analyst(&mut self) -> Option<&mut EngineWorker> {
        if self.kind.0 == Opponent::Strong {
            return Some(&mut self.engine);
        }
        if self.analyst.is_none() {
            let path = self.engines.gaia_network();
            let tables = self.engines.tables.clone();
            let built = self
                .engines
                .strong(femtochess_gaia::Gaia::new(&path))
                .and_then(|gaia| {
                    let engine: Box<dyn Engine> = match tables {
                        Some(tables) => {
                            Box::new(femtochess_tablebase::WithTablebases::new(gaia, tables))
                        }
                        None => Box::new(gaia),
                    };
                    spawn(
                        self.threads.as_ref(),
                        engine,
                        self.reply_tx.clone(),
                        Duration::ZERO,
                    )
                    .map_err(|e| e.to_string())
                });
            match built {
                Ok(worker) => self.analyst = Some(worker),
                Err(e) => {
                    warn!("analysis: {e}");
                    return None;
                }
            }
        }
        self.analyst.as_mut()
    }

    fn run(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Search {
                    id,
                    position,
                    history,
                    limits,
                } => self
                    .engine
                    .search(id, position, history, engine_limits(limits)),
                Effect::CancelSearch => self.engine.cancel(),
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
                        self.engine.cancel();
                    } else if let Some(gaia) = self.analyst.as_mut() {
                        gaia.cancel();
                    }
                }
                // Gaia thinking on the player's time: its next search finds its table full. The
                // other engines do not keep what they found.
                Effect::Ponder {
                    id,
                    position,
                    history,
                } => {
                    if self.kind.0 == Opponent::Strong {
                        let limits = Limits {
                            infinite: true,
                            ..Limits::default()
                        };
                        self.engine.search(id, position, history, limits);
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
                Effect::GameFinished(finished) => self.save(&finished),
                Effect::Persist(kept) => self.persist(kept),
                Effect::Announce(announcement) => {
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
        // The local date and time in the player's zone, and UTC's, when the clock knows them.
        let utc = self.clock.now().filter(|&s| s >= KNOWN_FROM);
        let zone = zones::named(&self.ui.preferences().time_zone);
        let date = utc.map(|s| zone.local(s));
        let utc = utc.map(DateTime::from_unix);
        let path = match self.saved.get(&finished.id) {
            Some(path) => path.clone(),
            None => {
                let root = self.files.root().to_path_buf();
                let path = games::new_path(date.as_ref(), self.store.as_mut(), |p| {
                    root.join(p).exists()
                });
                self.saved.insert(finished.id, path.clone());
                path
            }
        };
        // The player's rating when it is known.
        let rating = self.ui.player_rating();
        let you = (
            "Player".to_string(),
            (rating.source != ui_model::RatingSource::Maia).then_some(rating.elo),
        );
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
        let text = pgn::write(&finished.game, &tags, finished.end);
        match self.files.write(&path, text.as_bytes()) {
            Ok(()) => info!("saved {path}"),
            Err(e) => warn!("could not save {path}: {e}"),
        }
    }

    /// A touch on the screen, as the model's command: it wakes the clock at rest first (a touch
    /// on the clock at rest only wakes it: [`Command::Wake`]).
    pub fn command(&mut self, command: Command) {
        let now = self.now();
        self.ui.activity(now);
        let applied = self.ui.apply(&mut self.session, command, now);
        if applied.preferences_changed {
            // A voice or a book chosen on the screen wins over the overrides from now on.
            match command {
                Command::SetVoiceLanguage(_) | Command::SetVoiceGender(_) => {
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

    /// What a command or a board command changed.
    fn applied(&mut self, applied: Applied) {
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
        if applied.preferences_changed {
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
        if applied.try_voice {
            self.speak(voice::sample());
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
            self.analyst = None;
        }
        let wanted = (
            self.plays(prefs.opponent),
            prefs.vintage.clone(),
            prefs.vintage_level,
        );
        if wanted != self.kind || (new_computer && self.kind.0 == Opponent::Strong) {
            // One Gaia at a time: its network and its stop flag are the process's.
            if wanted.0 == Opponent::Strong {
                self.analyst = None;
            }
            match self
                .engines
                .build(wanted.0, &prefs.vintage, prefs.vintage_level, prefs.elo)
            {
                Ok(Built { engine, elo, book }) => {
                    self.opponent = engine.name().to_string();
                    self.opponent_elo = elo;
                    self.maia = elo.is_some();
                    self.book = book;
                    self.kind = wanted;
                    match spawn(
                        self.threads.as_ref(),
                        engine,
                        self.reply_tx.clone(),
                        MIN_THINKING,
                    ) {
                        Ok(worker) => self.engine = worker,
                        Err(e) => warn!("engine: {e}"),
                    }
                    info!("engine: {}", self.opponent);
                }
                Err(e) => warn!("engine: {e}"),
            }
        }
        self.level = self.level_override.unwrap_or(sound_level(prefs.sound));
        // The voice is opened here (its index and its pages' positions read) and handed to the
        // loudspeaker, whose thread reads its clips from the card as it says them.
        let wanted = self.voice_override.clone().unwrap_or(prefs.voice.clone());
        if let Some(speaker) = self.speaker.as_mut()
            && wanted != self.voice
        {
            let opened = wanted
                .as_deref()
                .and_then(|name| match open_voice(&self.files, name) {
                    Ok(voice) => Some(voice),
                    Err(e) => {
                        warn!("no voice {name}: {e}");
                        None
                    }
                });
            let found = opened.is_some();
            self.voice = match speaker.set_voice(opened) {
                Ok(()) => wanted.filter(|_| found),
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
            book.loaded = prefs.book.clone();
        }
        if self.kind.0 == Opponent::Vintage {
            // A machine in real time, switched on during the player's turn or not; the scripted
            // demos must not wait for its time.
            let speed = if self.scripted {
                VintageSpeed::Fast
            } else {
                prefs.vintage_speed
            };
            self.engine
                .set_option(femtochess_retro::follow::REAL_TIME, speed.option());
        }
        if self.maia {
            // The scripted demos must not wait for a human's time.
            let human_time = prefs.human_time && !self.scripted;
            self.engine
                .set_option("HumanTime", if human_time { "true" } else { "false" });
            // Maia at its level; its opponent at the player's rating, or Maia's level when it is
            // unknown (as the reference's `Elo` option).
            self.engine.set_option("SelfElo", &prefs.elo.to_string());
            let opponent = self.ui.player_rating().elo;
            self.engine.set_option("OppoElo", &opponent.to_string());
            self.opponent = format!("Maia {}", prefs.elo);
            self.opponent_elo = Some(prefs.elo);
        }
    }

    /// Feeds everything that arrived since the last tick, then lets time pass: the wall clock's
    /// time for the screens, the clock at rest when it is due.
    pub fn tick(&mut self) {
        self.ui.set_time(self.clock.now(), self.clock.source());
        while let Ok(event) = self.board_events.try_recv() {
            match event {
                BoardEvent::Pieces(codes) => {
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
                    let effects = self.session.on_board(&codes, self.now());
                    // Home or the game: a game the board starts shows, but not its first reading's.
                    self.ui.on_board(&self.session);
                    self.run(effects);
                }
                BoardEvent::Connected { trademark } => {
                    info!("board: connected, {trademark:?}");
                    self.log_pieces = true;
                    self.link_status = format!("Board: {trademark}")
                }
                BoardEvent::Note(note) => info!("board: {note}"),
                BoardEvent::Disconnected(why) => {
                    info!("board lost: {why}");
                    // Without a link, the screen says why itself.
                    self.link_status = if self.capabilities.eboard {
                        format!("Board lost: {why}")
                    } else {
                        String::new()
                    };
                    let effects = self.session.on_board_lost(self.now());
                    self.run(effects);
                }
            }
        }
        while let Ok(info) = self.infos.try_recv() {
            self.ui.on_analysis(&self.session, info.id, info.analysis);
        }
        while let Ok(reply) = self.replies.try_recv() {
            let now = self.now();
            // A hint, not a move of the game.
            if reply.id != 0 && reply.id == self.session.hint_id() {
                if let Some(result) = reply.result {
                    self.ui.on_hint(&self.session, reply.id, result.best);
                }
                continue;
            }
            let effects = match reply.result {
                Some(result) => self.session.on_engine_move(reply.id, result.best, now),
                // No move in a position that has some: the engine gives up.
                None => self.session.on_engine_gave_up(reply.id, now),
            };
            self.run(effects);
        }
        self.serve_phone();
        while let Some(state) = self.wifi.as_ref().and_then(|wifi| wifi.poll()) {
            self.ui.on_wifi(state);
        }
        while let Some(event) = self.computers.as_ref().and_then(|c| c.poll()) {
            let applied = self.ui.on_computers(event);
            self.applied(applied);
        }
        while let Some(event) = self.lichess.as_ref().and_then(|l| l.poll()) {
            let now = self.now();
            let applied = self.ui.on_lichess(&mut self.session, event, now);
            self.run(applied.effects);
            for request in applied.online {
                self.online(request);
            }
        }
        let effects = self.session.on_tick(self.now());
        self.run(effects);
        self.ui.rest(&self.session, self.now());
        self.light_board();
    }

    /// The fields the board's lights should show, in the board's numbering, as PicoChess lights
    /// them: what a phone app asks (the Pegasus emulation's lights); else the squares to correct
    /// on a board shown wrong; else the engine's move to play; else the hint. None otherwise.
    pub fn board_lights(&self) -> Vec<Field> {
        let squares: Vec<Square> = if let Some(phone) = self.ui.lit_by_phone() {
            phone.to_vec()
        } else if self.session.board_lost() {
            Vec::new()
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
        let orientation = self.session.orientation();
        squares.into_iter().map(|s| orientation.field(s)).collect()
    }

    /// Asks the board's reader for the lights, when they changed.
    fn light_board(&mut self) {
        let Some(requests) = &self.board_requests else {
            return;
        };
        let lights = self.board_lights();
        if lights != self.lit {
            if requests.send(BoardRequest::Lights(lights.clone())).is_err() {
                self.board_requests = None;
            }
            self.lit = lights;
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
                                let orientation = self.session.orientation();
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
    fn say(&self, announcement: &Announcement) {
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
    fn speak(&self, ids: Vec<String>) {
        if self.level == Level::Off {
            return;
        }
        if let (Some(_), Some(speaker)) = (&self.voice, &self.speaker) {
            speaker.say(ids);
        }
    }

    /// Plays a cue at once over what the voice says, else after what is queued.
    fn play(&self, cue: Cue) {
        if self.level != Level::Off
            && let Some(speaker) = &self.speaker
        {
            speaker.cue(cue);
        }
    }

    /// Shows the view on the device's screen (it is drawn again only where it changed).
    pub fn draw(&self, screen: &Screen) {
        screen.show(ui_model::view(
            &self.session,
            &self.ui,
            &self.opponent,
            self.now(),
        ));
        screen
            .window()
            .set_link_status(self.link_status.as_str().into());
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

/// The network's services, each on its own thread.
struct Services {
    lichess: Service,
    computers: femtochess_remote::service::Service,
    wifi: femtochess_wifi::service::Service,
}

impl Services {
    fn start(network: Network, secrets: &dyn Fn() -> Box<dyn Secrets>, scripted: bool) -> Services {
        Services {
            lichess: Service::start(network.http, secrets(), femtochess_lichess::signin::PORT),
            computers: femtochess_remote::service::Service::start(network.local, secrets()),
            // The scripted runs remember no network, and take any free port.
            wifi: femtochess_wifi::service::Service::start(
                network.wifi,
                if scripted {
                    Box::new(MemorySecrets::default())
                } else {
                    secrets()
                },
                if scripted { 0 } else { network.wifi_port },
            ),
        }
    }
}

/// An engine on its own thread, started by the board.
fn spawn(
    threads: &dyn Threads,
    engine: Box<dyn Engine>,
    replies: Sender<Reply>,
    min_time: Duration,
) -> std::io::Result<EngineWorker> {
    EngineWorker::spawn_on(engine, replies, min_time, |run| {
        threads.spawn(femtochess_platform::ENGINE_THREAD, run)
    })
}

/// A voice of the card's `voices/`.
fn open_voice(files: &FolderFiles, name: &str) -> std::io::Result<Voice> {
    let (wav, json) = voice::paths(name);
    let index = String::from_utf8_lossy(&files.read(&json)?).into_owned();
    voice::Pack::open(files.open(&wav)?, &index)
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
