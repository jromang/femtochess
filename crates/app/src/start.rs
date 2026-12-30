//! The start: the card read, the first engine and the services started, a stage at a time.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use femtochess_audio::voice::Voices;
use femtochess_core::books::{self, Books};
use femtochess_core::commands::Mode;
use femtochess_core::estimate::{self, Estimate};
use femtochess_core::openings::{self, Openings};
use femtochess_core::preferences::{self, Opponent, Preferences};
use femtochess_core::session::{Session, Settings};
use femtochess_core::{puzzle, repertoire};
use femtochess_platform::{Capabilities, Content, Recovery, ThreadClass, Threads};
use femtochess_storage::FolderFiles;
use femtochess_tablebase::Tablebases;
use femtochess_ui::BootStage;
use femtochess_ui_model::{self as ui_model, CardVoice, Found, HostEvent, Restored, Ui};
use log::{info, warn};

use crate::board_io::BoardIo;
use crate::card::{self, OpenFiles};
use crate::clocks::Clocks;
use crate::engines::Engines;
use crate::hearing::Hearing;
use crate::kept::Reading;
use crate::phone::Phone;
use crate::records::{Keeps, Records};
use crate::replies::Answers;
use crate::roster::{EngineRoster, Pace};
use crate::screens::Screens;
use crate::services::{Remembers, Services};
use crate::sound::{Sound, VoiceChoice, card_voices};
use crate::updates::UpdateFlow;
use crate::{
    App, Config, ListFolder, Overrides, Parts, Timings, engines, rom_cache, tutor, variations, web,
};

/// Why the application does not start. What it can do without (a service, a file of the card)
/// is logged instead.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StartError {
    #[error("no thread for the opponent: {0}")]
    Opponent(#[source] std::io::Error),
}

impl App {
    /// Reads the card (the preferences, the opening names and tree, the books, the voices, the
    /// ROMs), builds the engine of the preferences, starts the services the board has, and
    /// offers the game a power cut interrupted.
    pub fn new(config: Config, parts: Parts) -> Result<App, StartError> {
        Self::new_with_progress(config, parts, |_, _| {})
    }

    /// As in [`App::new`], reporting startup on the caller's thread, before the event loop runs.
    pub fn new_with_progress(
        mut config: Config,
        parts: Parts,
        mut progress: impl FnMut(BootStage, ui_model::Language),
    ) -> Result<App, StartError> {
        let begun = Instant::now();
        let scripted = config.scripted;
        let mut capabilities = present(&parts);
        let (mut sd, threads) = (parts.card, parts.threads);
        let recovery = config.recovery.take();
        let left_out = recovery
            .as_ref()
            .is_some_and(|r| r.content == Content::LeftOut);
        if left_out {
            leave_out(&mut config, &mut capabilities, &mut sd);
        }
        let files = FolderFiles::with_free_space(sd.clone(), parts.free_space);
        let mut player_files = Reading::new(files.clone(), scripted || left_out);
        let voices = read_voices(&files);
        let mut prefs = read_preferences(&mut player_files, &mut config.overrides, &voices);

        let forced = &config.overrides;
        let voice = VoiceChoice::of(forced);
        let speaker = parts.speaker.filter(|_| capabilities.audio_out);
        let sound = Sound::open(speaker, prefs.sound, forced.sounds, voice, &threads);
        let hearing = Hearing::new(parts.microphone, &capabilities, &threads);
        let phone = parts.phone.filter(|_| capabilities.ble).map(Phone::new);
        let events = parts.board.filter(|_| capabilities.eboard);
        let board = BoardIo::new(events, parts.board_requests, config.link_status.clone());
        let mut services = Services::new(parts.network, parts.secrets, Remembers::of(scripted));
        let lang = forced
            .language
            .unwrap_or_else(|| ui_model::language_of(&prefs));
        let names = OpeningNames::read(&files, threads.as_ref());

        progress(BootStage::Tables, lang);
        // The scripted runs use no computer of the network (and never save the preferences).
        if scripted {
            prefs.computer = None;
        }
        let engines = engines_of(&config, &files, &prefs, &services, &capabilities);
        progress(BootStage::Engine, lang);
        let building = Instant::now();
        let roster = EngineRoster::start(
            engines,
            threads.clone(),
            Pace::of(scripted),
            capabilities.maia_and_gaia,
            &prefs,
        )
        .map_err(StartError::Opponent)?;
        let engine = building.elapsed();
        let session = session_of(&prefs, roster.engines());

        let ui = Ui::new(prefs, opponents(roster.engines()), config.seed);
        let mut screens = Screens { ui, session };
        describe(&mut screens, &capabilities, &roster, &config.overrides);
        let (utc, source) = (parts.clock.now(), parts.clock.source());
        screens.tell(HostEvent::Time { utc, source });
        let mut records = player_files.records(parts.store, scripted, capabilities.card);
        let card = furnish(&mut screens, &mut records, &mut player_files);
        let understood = hearing.languages(records.files());
        tell_languages(&mut screens, &voices, understood, &config.overrides);
        let mut offered =
            rom_cache::vintages(&files, config.rom_directory, scripted, |checked, total| {
                progress(BootStage::Roms { checked, total }, lang);
            });
        let web = web::Companion::new(config.web_port, &mut offered);
        offer(&mut screens, offered);
        progress(BootStage::Openings, lang);
        screens.tell(HostEvent::Found(Found::Openings(names.wait(&files))));

        let mut updates = UpdateFlow::new(parts.update, config.updates, &records, &mut screens);
        if capabilities.wifi {
            services.start(&mut updates, &threads, records.files());
        }
        let mut app = App {
            session: screens.session,
            ui: screens.ui,
            roster,
            answers: Answers::default(),
            tutor: tutor::Runner::default(),
            board,
            phone,
            sound,
            hearing,
            records,
            player_change: None,
            archive: crate::diagnostics::Archive::default(),
            card,
            clocks: Clocks::ready(parts.clock, parts.uptime),
            services,
            updates,
            web,
            panel: crate::panel::Controller::default(),
            variations: variations::Explorer::default(),
            threads,
            capabilities,
            leaving: None,
            warning: crate::battery::Warning::None,
            timings: Timings::default(),
        };
        app.take_up(player_files, recovery.as_ref());
        app.timings = Timings {
            engine,
            start: begun.elapsed(),
        };
        Ok(app)
    }

    /// The last of the start: the preferences applied, and what the player's files hold for the
    /// application itself.
    fn take_up(&mut self, mut player_files: Reading, recovery: Option<&Recovery>) {
        self.restore_web_access();
        // Opens the voice of the preferences (or of the overrides).
        self.apply_preferences();
        // A game a power cut interrupted, offered before the board is read (not in the scripted
        // runs).
        if self.records.keeps() == Keeps::Changes
            && let Some(kept) = player_files.interrupted(&mut self.records)
        {
            info!("an interrupted game: {} moves", kept.game.ply_count());
            self.session.offer_interrupted(kept);
        }
        self.load_profiles(&mut player_files);
        if !player_files.kept_aside.is_empty() {
            self.tell(HostEvent::Damaged(player_files.kept_aside));
        }
        // The last of the start's news: they wait for the others.
        if let Some(recovery) = recovery {
            self.tell(HostEvent::Recovered(Box::new(recovery.clone())));
        }
    }
}

/// What the device has: what is not given, the board lacks.
fn present(parts: &Parts) -> Capabilities {
    let mut capabilities = parts.capabilities.clone();
    capabilities.audio_out &= parts.speaker.is_some();
    capabilities.ble &= parts.phone.is_some();
    capabilities.wifi &= parts.network.is_some();
    capabilities.eboard &= parts.board.is_some();
    capabilities
}

/// The start leaves the card's content out.
fn leave_out(config: &mut Config, capabilities: &mut Capabilities, sd: &mut PathBuf) {
    warn!("the card's content left out: the starts that read it crashed");
    capabilities.card = false;
    *sd = femtochess_storage::nowhere();
    config.rom_directory = None;
    config.list_folder = None;
}

fn read_voices(files: &FolderFiles) -> Voices {
    let reading = Instant::now();
    let voices = card_voices(files);
    info!(
        "voices: {} in {:.1?}",
        voices.packs().len(),
        reading.elapsed()
    );
    voices
}

/// The preferences of the card, what the host forces put over them. The engine forced stays in
/// `forced` when it is not one that the preferences name.
fn read_preferences(
    player_files: &mut Reading,
    forced: &mut Overrides,
    voices: &Voices,
) -> Preferences {
    let mut prefs = player_files
        .read(preferences::PATH, Preferences::from_toml)
        .unwrap_or_default();
    if let Some(elo) = forced.elo {
        prefs.elo = elo.clamp(preferences::ELO_MIN, preferences::ELO_MAX);
    }
    // A voice named by its language and gender ("en-m", "fr-f"), as rookstudio's packs were, is
    // the card's first pack of that language and gender: its name is kept from now on.
    let named = [
        prefs.voice.as_mut(),
        forced.voice.iter_mut().flatten().next(),
    ];
    for name in named.into_iter().flatten() {
        if let Some(pack) = voices.pack(name).filter(|pack| pack != name) {
            info!("voice {name}: {pack}");
            *name = pack.to_string();
        }
    }
    // `--engine turochamp`, `microchess`, `rebel5`, `mm4` or `mm5` chooses that vintage
    // opponent for this run.
    match forced
        .engine
        .as_deref()
        .map(femtochess_retro::rom::canonical_set)
    {
        Some("gaia") => prefs.opponent = Opponent::Strong,
        Some(name) if preferences::VINTAGE.contains(&name) => {
            if prefs.vintage != name {
                prefs.vintage_level = preferences::default_vintage_level(name);
                prefs.vintage_module = "auto".into();
            }
            prefs.vintage = name.to_string();
            prefs.opponent = Opponent::Vintage;
        }
        _ => return prefs,
    }
    forced.engine = None;
    prefs
}

/// What builds the engines, with the endgame tables of the card and the computers of the network.
fn engines_of(
    config: &Config,
    files: &FolderFiles,
    prefs: &Preferences,
    services: &Services,
    capabilities: &Capabilities,
) -> Engines {
    let tables = open_tables(files.root(), config.list_folder);
    // The computer chosen, when the device has the network; else kept in the preferences,
    // unused, for when it has.
    let remote = services
        .waiting()
        .filter(|_| capabilities.wifi)
        .and_then(|network| services.remote(network));
    let engines = Engines {
        tables: tables.map(Arc::new),
        choice: config.overrides.engine.clone(),
        maia_dir: config.maia_dir.clone(),
        int8: config.maia_int8,
        card: files.clone(),
        book: config.overrides.book.clone(),
        seed: config.seed,
        computer: remote.as_ref().and_then(|_| services.computer(prefs)),
        remote,
        makers: config.makers.clone(),
    };
    // Gaia when its network is on the card, or a computer's engine in its place; else the
    // human-like opponent stands in, and the strong one stays in the preferences.
    info!(
        "strong opponent: {}",
        if engines.has_strong() {
            "Gaia"
        } else {
            "none (no Gaia network on the card)"
        }
    );
    engines
}

fn open_tables(sd: &Path, list_folder: Option<ListFolder>) -> Option<Tablebases> {
    let reading = Instant::now();
    let tables = Tablebases::open(&sd.join(femtochess_tablebase::DIR), list_folder);
    match &tables {
        Some(t) => info!(
            "endgame tables: {} files in {:.1?}, up to {} pieces",
            t.count(),
            reading.elapsed(),
            t.max_pieces()
        ),
        None => info!("endgame tables: none on the card"),
    }
    tables
}

/// Gaia watches only with its network.
fn session_of(prefs: &Preferences, engines: &Engines) -> Session {
    Session::new(Settings {
        cadence: prefs.game_cadence(),
        mode: if engines.has_strong() {
            prefs.mode
        } else {
            Mode::Normal
        },
        ..Settings::default()
    })
}

/// The opponents that the screens offer.
fn opponents(engines: &Engines) -> Vec<Opponent> {
    let mut available = vec![Opponent::HumanLike, Opponent::Vintage];
    if engines.has_gaia() {
        available.insert(1, Opponent::Strong);
    }
    available
}

/// What the device has, and what is forced for this run.
fn describe(
    screens: &mut Screens,
    capabilities: &Capabilities,
    roster: &EngineRoster,
    forced: &Overrides,
) {
    screens.tell(HostEvent::Capabilities(capabilities.clone()));
    let maia = roster.engines().has_maia();
    screens.tell(HostEvent::Found(Found::Maia(maia)));
    screens.tell(HostEvent::Found(Found::RestAfter(forced.rest_after)));
}

/// The opening tree, the puzzles and the books of the card, and the player's progress: the files
/// that stay open.
fn furnish(screens: &mut Screens, records: &mut Records, player_files: &mut Reading) -> OpenFiles {
    crate::players::start(records, screens, player_files);
    let files = records.files();
    // The opening tree, for the analysis: what players do in each position.
    let tree = card::opening_tree(files);
    if let Some(tree) = &tree {
        screens.tell(HostEvent::Found(Found::Tree(tree.header().clone())));
    }
    // The player's rating by their games.
    if let Some(rating) = player_files.read(estimate::PATH, Estimate::from_toml) {
        screens.tell(HostEvent::Restored(Restored::Rating(rating)));
    }
    // The puzzles, and the player's progress in them.
    let puzzles = card::puzzles(files);
    if puzzles.is_some() {
        let guess = screens.ui.first_guess();
        let kept = player_files.read(puzzle::PATH, |text| {
            puzzle::Progress::from_toml(text, guess)
        });
        let progress = kept.unwrap_or_else(|| puzzle::Progress::new(guess));
        screens.tell(HostEvent::Found(Found::Puzzles(progress)));
    }
    // What the player knows of their openings.
    if let Some(openings) = player_files.read(repertoire::PATH, repertoire::Progress::from_toml) {
        screens.tell(HostEvent::Restored(Restored::Openings(openings)));
    }
    player_files.use_files(files.clone());
    let books = card::whole(files, books::INI)
        .map_or_default(|bytes| Books::from_ini(&String::from_utf8_lossy(&bytes)));
    info!("opening books: {}", books.len());
    screens.tell(HostEvent::Found(Found::Books(books)));
    OpenFiles::new(tree, puzzles)
}

/// What the card says, and understands, and the language `forced` for this run, which the voice
/// follows.
fn tell_languages(
    screens: &mut Screens,
    voices: &Voices,
    understood: Vec<String>,
    forced: &Overrides,
) {
    screens.tell(HostEvent::Found(Found::Voices(told(voices))));
    screens.tell(HostEvent::Found(Found::VoiceCommands(understood)));
    if let Some(language) = forced.language {
        screens.tell(HostEvent::Found(Found::Language(language)));
    }
}

/// The voices on the card, by their packs' names, for the settings.
fn told(voices: &Voices) -> Vec<CardVoice> {
    voices
        .packs()
        .iter()
        .map(|(pack, about)| CardVoice {
            pack: pack.clone(),
            language: about.language.clone(),
            name: about.name.clone().unwrap_or_else(|| pack.clone()),
            woman: about.gender().map(|g| g == "f"),
        })
        .collect()
}

fn offer(screens: &mut Screens, offered: rom_cache::Offered) {
    // Hundreds of names hold a board's serial console, and the start, for 0.4 s.
    if offered.programs.len() <= 40 {
        info!("vintage programs: {}", offered.programs.join(", "));
    } else {
        info!("vintage programs: {}", offered.programs.len());
    }
    let modules = engines::vintage_modules(&offered);
    screens.tell(HostEvent::Found(Found::VintageModules(modules)));
    screens.tell(HostEvent::Found(Found::Vintages(offered.programs)));
}

/// The openings' names, half a second of reading them, on the other core meanwhile.
struct OpeningNames(Receiver<Openings>);

impl OpeningNames {
    fn read(files: &FolderFiles, threads: &dyn Threads) -> OpeningNames {
        let (named, names) = mpsc::channel();
        let files = files.clone();
        let naming = Box::new(move || {
            // The start gave up: nobody waits for them.
            let _ = named.send(card_openings(&files));
        });
        if let Err(e) = threads.spawn(ThreadClass::Load, naming) {
            warn!("no thread for the opening names: {e}");
        }
        OpeningNames(names)
    }

    /// Waits for them; without their thread, they are read here.
    fn wait(self, files: &FolderFiles) -> Openings {
        self.0.recv().unwrap_or_else(|_| card_openings(files))
    }
}

/// The openings' names on the card.
fn card_openings(files: &FolderFiles) -> Openings {
    let Some(bytes) = card::whole(files, openings::PATH) else {
        return Openings::default();
    };
    let (openings, problems) = Openings::from_tsv(&String::from_utf8_lossy(&bytes));
    problems.iter().take(3).for_each(|p| warn!("{p}"));
    info!("opening names: {}", openings.len());
    openings
}
