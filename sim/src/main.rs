//! FemtoChess on the desktop: the device's screen in a window, played on an emulated e-board
//! (a second window) or on a real one plugged into a serial port.
//!
//! Usage: `femtochess-sim [--port /dev/ttyACM0 | --snapshots DIR] [--engine NAME] [--elo N]`

mod ble;
mod demo;
mod eboard;
mod headless;
mod lichess_demo;
mod links;
mod localnet;
mod net;
mod render;
mod secrets;
mod speaker;
mod storage;
mod store;
mod vintage_demo;
mod wifi;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use femtochess_audio::voice;
use femtochess_audio::{Cue, Level};
use femtochess_core::books::{self, Books};
use femtochess_core::game::GameEnd;
use femtochess_core::interrupted::{self, Interrupted};
use femtochess_core::openings::{self, Openings};
use femtochess_core::pgn;
use femtochess_core::preferences::{
    self, ColorChoice, Opponent, Preferences, SoundLevel, Speak, VintageSpeed,
};
use femtochess_core::reader::{self, BoardEvent};
use femtochess_core::session::{
    Announcement, Effect, FinishedGame, SearchLimits, Session, Settings,
};
use femtochess_core::shakmaty::Color;
use femtochess_eboard_proto::pegasus::{self, PegasusBoard};
use femtochess_eboard_proto::{BoardEmulator, PieceCode};
use femtochess_engines::polyglot::{Book, SharedBook, WithBook};
use femtochess_engines::provisional::Provisional;
use femtochess_engines::worker::{EngineWorker, Info, Reply};
use femtochess_engines::{Engine, Limits};
use femtochess_lichess::service::Service;
use femtochess_maia3::{Maia3, Model};
use femtochess_platform::{
    AudioOut, BleEvent, BleUart, BoardLink, DateTime, Files, LinkError, ReadSeek, Secrets as _,
    Store as _,
};
use femtochess_retro::mephisto::{Level as MephistoLevel, Mephisto, Model as Machine};
use femtochess_ui_model::{
    self as ui_model, Applied, Command, Power, RowSide, Ui, VOICE_LANGUAGES, View, VintageItem,
    VintageRow, VintageTab, VoiceGender, VoiceLanguage,
};
use slint::ComponentHandle;

mod ui {
    //! The code generated from `ui/*.slint`.
    #![allow(clippy::unwrap_used)]
    slint::include_modules!();
}
use ui::*;

/// How often the session is fed and the screen redrawn.
const TICK: Duration = Duration::from_millis(50);
/// The Wi-Fi set-up page's port on the PC (the board uses 80; Lichess's sign-in has 8645).
const WIFI_PORT: u16 = 8646;
/// The provisional engine answers at once; make it look like it thinks.
const MIN_THINKING: Duration = Duration::from_millis(800);

struct App {
    session: Session,
    engine: EngineWorker,
    opponent: String,
    opponent_elo: Option<u32>,
    files: storage::FolderFiles,
    /// What a power cut must not lose (the game in progress): the board's NVS.
    store: store::FolderStore,
    /// The file of each game already saved, by the session's game id.
    saved: std::collections::HashMap<u64, String>,
    speaker: Option<speaker::Speaker>,
    /// Each cue rendered once, at the speaker's rate.
    sounds: std::collections::HashMap<Cue, Vec<i16>>,
    level: Level,
    /// The level forced by `--sounds`, over the preferences.
    level_override: Option<Level>,
    /// A scripted demo runs: no waiting for a human's time.
    scripted: bool,
    /// The voice that says the moves, and its name.
    voice: Option<(String, voice::Pack<Box<dyn ReadSeek>>)>,
    /// `--voice`, over the preferences.
    voice_override: Option<Option<String>>,
    ui: Ui,
    /// The Pegasus emulation, when `--ble` is given.
    phone: Option<(ble::BluezUart, PegasusBoard)>,
    /// The last pieces seen, for the app when it connects.
    last_codes: Option<[PieceCode; 64]>,
    /// The engine is Maia, whose Elo follows the preferences.
    maia: bool,
    /// The kind of opponent the engine plays, and the vintage program at its level; another
    /// engine is built when the preferences change.
    kind: (Opponent, String, u8),
    /// What builds the engines: `--engine`, the card, `--book`, a seed; and where they answer.
    engines: Engines,
    reply_tx: mpsc::Sender<Reply>,
    /// Gaia watching or giving hints, when it is not the opponent (one Gaia at a time).
    analyst: Option<EngineWorker>,
    /// Gaia's news while it analyses.
    infos_tx: mpsc::Sender<Info>,
    infos: Receiver<Info>,
    /// The engine's opening book (none for Maia, which plays its own openings).
    book: Option<EngineBook>,
    started: Instant,
    board_events: Receiver<BoardEvent>,
    replies: Receiver<Reply>,
    link_status: String,
    shown: Option<View>,
    /// Lichess: the account and the games, off the screen's thread.
    lichess: Service,
    /// Wi-Fi, off the screen's thread.
    wifi: femtochess_wifi::service::Service,
    /// The computers of the network, off the screen's thread.
    computers: femtochess_remote::service::Service,
    /// Switched off or restarted from the board, at this time: the simulator closes a moment
    /// later, its notice read.
    power: Option<(Power, Duration)>,
}

/// How long the switch-off or restart notice stays before the simulator closes.
const POWER_DELAY: Duration = Duration::from_millis(1500);

/// How long Gaia thinks over a hint.
const HINT_TIME: Duration = Duration::from_millis(1500);

impl App {
    fn now(&self) -> Duration {
        self.started.elapsed()
    }

    /// Gaia for the analysis and the hints: the opponent itself when it is Gaia, else its own,
    /// built when first needed. `None` without its network.
    fn analyst(&mut self) -> Option<&mut EngineWorker> {
        if self.kind.0 == Opponent::Strong {
            return Some(&mut self.engine);
        }
        if self.analyst.is_none() {
            let path = self.engines.sd.join(femtochess_gaia::NETWORK);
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
                    EngineWorker::spawn(engine, self.reply_tx.clone(), Duration::ZERO)
                        .map_err(|e| e.to_string())
                });
            match built {
                Ok(worker) => self.analyst = Some(worker),
                Err(e) => {
                    eprintln!("analysis: {e}");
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
                    if let Some(request) = self.ui.on_analyze(&self.session, id) {
                        self.lichess.send(request);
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
                        // The book chosen on the board wins over --book from now on.
                        book.fixed = false;
                    }
                    self.applied(applied);
                }
                Effect::SendMove(m) => {
                    if let Some(request) = self.ui.send_move(m) {
                        self.lichess.send(request);
                    }
                }
                // An aborted online game has nothing worth keeping.
                Effect::GameFinished(finished) if finished.end == Some(GameEnd::Aborted) => {}
                Effect::GameFinished(finished) => self.save(&finished),
                Effect::Persist(kept) => self.persist(kept),
                Effect::Announce(announcement) => {
                    if let (Some(cue), Some(speaker)) = (
                        femtochess_audio::cue_for(&announcement, self.level),
                        self.speaker.as_mut(),
                    ) && let Some(samples) = self.sounds.get(&cue)
                    {
                        speaker.play(samples);
                    }
                    self.say(&announcement);
                }
            }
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
            eprintln!("could not keep the game in progress: {e}");
        }
    }

    /// Writes a game to `games/` on the card; a resumed game overwrites its own file.
    fn save(&mut self, finished: &FinishedGame) {
        // The scripted demos leave the card as they found it.
        if self.scripted {
            return;
        }
        let now = DateTime::from_unix(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
        );
        let path = self
            .saved
            .entry(finished.id)
            .or_insert_with(|| format!("games/{}.pgn", now.stamp()))
            .clone();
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
            date: now.pgn_date(),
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
            Ok(()) => eprintln!("saved {path}"),
            Err(e) => eprintln!("could not save {path}: {e}"),
        }
    }

    fn command(&mut self, command: Command) {
        let now = self.now();
        let applied = self.ui.apply(&mut self.session, command, now);
        if applied.preferences_changed {
            // A voice or a book chosen on the screen wins over --voice or --book from now on.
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
        // The preferences first: a new game's first search goes to its opponent, at its level.
        if applied.preferences_changed {
            self.apply_preferences();
            // The scripted demos leave the card as they found it.
            if !self.scripted {
                let text = self.ui.preferences().to_toml();
                match self.files.write(preferences::PATH, text.as_bytes()) {
                    Ok(()) => eprintln!("saved {}", preferences::PATH),
                    Err(e) => eprintln!("could not save {}: {e}", preferences::PATH),
                }
            }
        }
        self.run(applied.effects);
        for request in applied.online {
            self.lichess.send(request);
        }
        for request in applied.wifi {
            self.wifi.send(request);
        }
        for request in applied.computers {
            self.computers.send(request);
        }
        if applied.try_voice {
            self.speak(&voice::sample());
        }
    }

    /// Engine, level and sounds from the preferences.
    fn apply_preferences(&mut self) {
        let prefs = self.ui.preferences().clone();
        let wanted = (prefs.opponent, prefs.vintage.clone(), prefs.vintage_level);
        // Another computer, or none: Gaia's place is built again.
        let computer = prefs.computer.as_ref().map(|c| c.0.clone());
        let new_computer = computer != self.engines.computer.as_ref().map(|c| c.0.clone());
        if new_computer {
            self.engines.computer = computer.and_then(|id| {
                let token =
                    secrets::FileSecrets::new().get(&femtochess_remote::service::token_key(&id))?;
                Some((id, token))
            });
            self.analyst = None;
        }
        if wanted != self.kind || (new_computer && self.kind.0 == Opponent::Strong) {
            // One Gaia at a time: its network and its stop flag are the process's.
            if prefs.opponent == Opponent::Strong {
                self.analyst = None;
            }
            match self.engines.build(
                prefs.opponent,
                &prefs.vintage,
                prefs.vintage_level,
                prefs.elo,
            ) {
                Ok(built) => {
                    self.opponent = built.engine.name().to_string();
                    self.opponent_elo = built.elo;
                    self.maia = built.elo.is_some();
                    self.book = built.book;
                    self.kind = wanted;
                    match EngineWorker::spawn(built.engine, self.reply_tx.clone(), MIN_THINKING) {
                        Ok(worker) => self.engine = worker,
                        Err(e) => eprintln!("engine: {e}"),
                    }
                    eprintln!("engine: {}", self.opponent);
                }
                Err(e) => eprintln!("engine: {e}"),
            }
        }
        self.level = self.level_override.unwrap_or(sound_level(prefs.sound));
        let wanted = self.voice_override.clone().unwrap_or(prefs.voice.clone());
        if wanted.as_deref() != self.voice.as_ref().map(|(name, _)| name.as_str()) {
            self.voice = wanted.and_then(|name| match open_voice(&self.files, &name) {
                Ok(pack) => {
                    eprintln!("voice: {name}");
                    Some((name, pack))
                }
                Err(e) => {
                    eprintln!("no voice {name}: {e}");
                    None
                }
            });
        }
        if let Some(book) = self.book.as_mut()
            && !book.fixed
            && book.loaded != prefs.book
        {
            let opened = prefs.book.as_deref().and_then(|name| {
                open_book(self.files.open(&format!("{}/{name}", books::DIR)), name)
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

    /// Feeds everything that arrived since the last tick, then lets time pass.
    fn tick(&mut self) {
        while let Ok(event) = self.board_events.try_recv() {
            match event {
                BoardEvent::Pieces(codes) => {
                    self.last_codes = Some(codes);
                    if self.ui.phone_mode()
                        && let Some((_, board)) = self.phone.as_mut()
                    {
                        board.set_pieces(&codes);
                    }
                    let effects = self.session.on_board(&codes, self.now());
                    self.run(effects);
                }
                BoardEvent::Connected { trademark } => {
                    self.link_status = format!("Board: {trademark}")
                }
                BoardEvent::Disconnected(why) => {
                    self.link_status = format!("Board lost: {why}");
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
        while let Some(state) = self.wifi.poll() {
            self.ui.on_wifi(state);
        }
        while let Some(event) = self.computers.poll() {
            let applied = self.ui.on_computers(event);
            self.applied(applied);
        }
        while let Some(event) = self.lichess.poll() {
            let now = self.now();
            let applied = self.ui.on_lichess(&mut self.session, event, now);
            self.run(applied.effects);
            for request in applied.online {
                self.lichess.send(request);
            }
        }
        let effects = self.session.on_tick(self.now());
        self.run(effects);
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
                    eprintln!("phone app connected");
                    if let Some(codes) = &self.last_codes {
                        board.set_pieces(codes);
                    }
                    let effects = self.ui.phone_connected(&mut self.session, now);
                    self.run(effects);
                }
                BleEvent::Disconnected => {
                    eprintln!("phone app disconnected");
                    let effects = self.ui.phone_disconnected(&mut self.session, now);
                    self.run(effects);
                }
                BleEvent::Received(data) => {
                    for event in board.receive(&data) {
                        match event {
                            pegasus::Event::Unlocked => eprintln!("phone app unlocked the board"),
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
        self.speak(&ids);
    }

    /// Says clips with the voice, after what is queued.
    fn speak(&mut self, ids: &[String]) {
        if self.level == Level::Off {
            return;
        }
        if let (Some((_, pack)), Some(speaker)) = (self.voice.as_mut(), self.speaker.as_mut()) {
            match pack.sentence(ids, speaker.sample_rate()) {
                Ok(Some(samples)) => speaker.play(&samples),
                Ok(None) => eprintln!("the voice lacks a clip of {ids:?}"),
                Err(e) => eprintln!("the voice: {e}"),
            }
        }
    }

    fn play(&mut self, cue: Cue) {
        if self.level != Level::Off
            && let (Some(speaker), Some(samples)) = (self.speaker.as_mut(), self.sounds.get(&cue))
        {
            speaker.play(samples);
        }
    }

    /// Redraws the device window when the view changed.
    fn draw(&mut self, device: &DeviceWindow) {
        let view = ui_model::view(&self.session, &self.ui, &self.opponent, self.now());
        if self.shown.as_ref() != Some(&view) {
            render::show(device, &view);
            self.shown = Some(view);
        }
        device.set_link_status(self.link_status.as_str().into());
    }
}

/// Where the pieces come from, and whether to run the scripted demo.
enum Mode {
    Emulated,
    Serial(String),
    Snapshots(std::path::PathBuf),
    /// A short casual game against the Lichess AI on the emulated board.
    LichessDemo(std::path::PathBuf),
    /// The vintage opponent's picker, walked through.
    VintageDemo(std::path::PathBuf),
}

struct Args {
    mode: Mode,
    /// The folder standing for the SD card.
    sd: std::path::PathBuf,
    /// `provisional`, a Maia-3 model name (`maia3-5m`, `maia3-23m`) or a weights file.
    engine: Option<String>,
    /// Forces the Elo at start-up, over the preferences.
    elo: Option<u32>,
    sounds: Option<Level>,
    /// `--voice NAME|off`, over the preferences.
    voice: Option<Option<String>>,
    /// An opening book file, over the preferences.
    book: Option<std::path::PathBuf>,
    /// The name to advertise as a Pegasus board, when the emulation is on.
    ble: Option<String>,
}

const USAGE: &str = "usage: femtochess-sim [--port /dev/ttyACM0 | --snapshots DIR | --lichess-demo DIR | --vintage-demo DIR] \
[--engine provisional|maia3-5m|maia3-23m|FILE.safetensors|gaia|turochamp|microchess|rebel5|mm4|mm5|supercon|fexcelp|amsterd|dallas16|roma16] [--elo 1500] [--sd DIR] [--sounds off|essential|all] \
[--book FILE.bin] [--voice en-m|fr-f|…|off] \
[--ble] [--ble-name NAME]";

fn parse_args() -> Result<Args, String> {
    let mut parsed = Args {
        mode: Mode::Emulated,
        sd: storage::FolderFiles::default_root(),
        engine: None,
        elo: None,
        sounds: None,
        voice: None,
        book: None,
        ble: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| USAGE.to_string());
        match flag.as_str() {
            "--port" => parsed.mode = Mode::Serial(value()?),
            "--snapshots" => parsed.mode = Mode::Snapshots(value()?.into()),
            "--lichess-demo" => parsed.mode = Mode::LichessDemo(value()?.into()),
            "--vintage-demo" => parsed.mode = Mode::VintageDemo(value()?.into()),
            "--engine" => parsed.engine = Some(value()?),
            "--elo" => parsed.elo = Some(value()?.parse().map_err(|_| USAGE.to_string())?),
            "--sd" => parsed.sd = value()?.into(),
            "--book" => parsed.book = Some(value()?.into()),
            "--ble" => parsed.ble = Some(pegasus::DEFAULT_NAME.to_string()),
            "--ble-name" => parsed.ble = Some(value()?),
            "--voice" => {
                parsed.voice = Some(match value()?.as_str() {
                    "off" => None,
                    name => Some(name.to_string()),
                })
            }
            "--sounds" => {
                parsed.sounds = Some(match value()?.as_str() {
                    "off" => Level::Off,
                    "essential" => Level::Essential,
                    "all" => Level::All,
                    _ => return Err(USAGE.to_string()),
                })
            }
            _ => return Err(USAGE.to_string()),
        }
    }
    Ok(parsed)
}

/// What builds the engine for an opponent.
struct Engines {
    /// `--engine`: Maia's weights by name or file, or the provisional engine.
    choice: Option<String>,
    /// The Syzygy tables on the card, for Gaia (never for Maia).
    tables: Option<Arc<femtochess_tablebase::Tablebases>>,
    sd: std::path::PathBuf,
    /// `--book`, over the preferences.
    book: Option<std::path::PathBuf>,
    seed: u64,
    /// The computer of the network whose engine plays in Gaia's place: its bridge's id and the
    /// board's token for it.
    computer: Option<(String, String)>,
    network: Arc<dyn femtochess_platform::LocalNetwork>,
    board: femtochess_remote::client::Board,
}

/// An engine ready to play: its Elo if it is Maia, its book if it takes one.
struct Built {
    engine: Box<dyn Engine>,
    elo: Option<u32>,
    book: Option<EngineBook>,
}

impl Engines {
    /// Gaia's place: the computer's engine while it answers, else Gaia on the card (`local`).
    /// `None` with neither.
    fn strong(
        &self,
        local: Result<femtochess_gaia::Gaia, String>,
    ) -> Result<Box<dyn Engine>, String> {
        let local = local.map(|g| Box::new(g) as Box<dyn Engine>);
        match &self.computer {
            Some((id, token)) => {
                let connect = femtochess_remote::service::connector(
                    self.network.clone(),
                    self.board.clone(),
                    id.clone(),
                    token.clone(),
                );
                Ok(Box::new(femtochess_remote::client::RemoteOrLocal::new(
                    connect,
                    local.ok(),
                )))
            }
            None => local,
        }
    }

    /// The vintage opponent is one of the historical programs, as they were (their own book, or
    /// none); the human-like one Maia (its own
    /// openings), or the provisional engine with a book when Maia's weights are missing.
    fn build(
        &self,
        opponent: Opponent,
        vintage: &str,
        level: u8,
        elo: u32,
    ) -> Result<Built, Error> {
        if opponent == Opponent::Vintage {
            let (mut engine, program): (Box<dyn Engine>, &str) = match vintage {
                "microchess" => (
                    Box::new(femtochess_retro::microchess::MicroChess::default()),
                    vintage,
                ),
                name => match machine_rom(&self.sd, name) {
                    // MM IV and MM V with their opening library modules if on the card.
                    Some(rom)
                        if let Some(model) = Machine::of_set(name)
                            && model.module().is_some() =>
                    {
                        (
                            Box::new(with_module(
                                Mephisto::new(model, &rom, MephistoLevel::default()),
                                model,
                                &self.sd,
                            )),
                            vintage,
                        )
                    }
                    Some(rom)
                        if let Some(engine) = femtochess_retro::machines::engine(name, &rom) =>
                    {
                        (engine, vintage)
                    }
                    Some(_) => {
                        eprintln!("{name}: no machine plays this set, Turochamp plays");
                        (
                            Box::new(femtochess_retro::turochamp::Turochamp::default()),
                            "turochamp",
                        )
                    }
                    None => {
                        if name != "turochamp" {
                            eprintln!(
                                "engines/retro/{name}.zip: no ROM on the card, Turochamp plays"
                            );
                        }
                        (
                            Box::new(femtochess_retro::turochamp::Turochamp::default()),
                            "turochamp",
                        )
                    }
                },
            };
            let levels = preferences::vintage_levels(program);
            if !levels.is_empty() {
                let n = usize::from(level.clamp(1, levels.len() as u8)) - 1;
                engine.set_option("Level", levels[n].option);
            }
            return Ok(Built {
                engine,
                elo: None,
                book: None,
            });
        }
        // Gaia at full strength, its openings from the Polyglot book as the other engines'.
        if opponent == Opponent::Strong {
            let gaia = self.strong(femtochess_gaia::Gaia::new(
                &self.sd.join(femtochess_gaia::NETWORK),
            ))?;
            let (engine, book) = with_book(gaia, self.book.as_deref(), self.seed);
            // In an ending of the tables, their move.
            let engine: Box<dyn Engine> = match &self.tables {
                Some(tables) => Box::new(femtochess_tablebase::WithTablebases::new(
                    engine,
                    tables.clone(),
                )),
                None => engine,
            };
            return Ok(Built {
                engine,
                elo: None,
                book: Some(book),
            });
        }
        let (engine, elo) = make_engine(self.choice.as_deref(), &self.sd, elo, self.seed)?;
        if elo.is_some() {
            return Ok(Built {
                engine,
                elo,
                book: None,
            });
        }
        let (engine, book) = with_book(engine, self.book.as_deref(), self.seed);
        Ok(Built {
            engine,
            elo,
            book: Some(book),
        })
    }
}

/// The programs on ROMs, by their MAME set's name: the vintage programs but the first two.
fn rom_programs() -> &'static [&'static str] {
    &preferences::VINTAGE[2..]
}

/// A machine's program from its MAME set on the card (`engines/retro/rebel5.zip`…), its files
/// found by their CRC-32.
fn machine_rom(sd: &std::path::Path, set: &str) -> Option<Vec<u8>> {
    if !rom_programs().contains(&set) {
        return None;
    }
    card_set(sd, set)
}

/// A MAME set on the card (`engines/retro/<set>.zip`), its files one after the other.
fn card_set(sd: &std::path::Path, set: &str) -> Option<Vec<u8>> {
    let zip = std::fs::read(sd.join("engines/retro").join(format!("{set}.zip"))).ok()?;
    let rom = femtochess_retro::rom::load_set(&zip, set);
    if rom.is_none() {
        eprintln!("engines/retro/{set}.zip: not MAME's set (a file is missing)");
    }
    rom
}

/// MM IV with its HG 440 opening library module, MM V with its HG 550, if on the card
/// (`engines/retro/hg440.zip`, `hg550.zip`).
fn with_module(machine: Mephisto, model: Machine, sd: &std::path::Path) -> Mephisto {
    let Some(set) = model.module() else {
        return machine;
    };
    if !sd.join("engines/retro").join(format!("{set}.zip")).exists() {
        return machine;
    }
    match card_set(sd, set) {
        Some(module) => {
            eprintln!("{} with its {set} opening library", model.name());
            machine.with_module(&module)
        }
        None => machine,
    }
}

/// The historical programs this card offers: Turochamp, MicroChess, and the machines whose
/// ROMs are there.
fn vintages(sd: &std::path::Path) -> Vec<String> {
    let mut names = vec!["turochamp".to_string(), "microchess".to_string()];
    for &set in rom_programs() {
        if machine_rom(sd, set).is_some() {
            names.push(set.to_string());
        }
    }
    names
}

/// The book the engine plays from, which the player can change between moves.
struct EngineBook {
    slot: SharedBook<Box<dyn ReadSeek>>,
    /// The file of `books/engine/` in the slot (none for `--book`, or no book).
    loaded: Option<String>,
    /// `--book` holds the slot until a book is chosen on the screen or on the board.
    fixed: bool,
}

/// A book from its file, if it can be read.
fn open_book(
    source: std::io::Result<Box<dyn ReadSeek>>,
    name: &str,
) -> Option<Book<Box<dyn ReadSeek>>> {
    match source.and_then(Book::new) {
        Ok(book) => {
            eprintln!("opening book {name}: {} entries", book.len());
            Some(book)
        }
        Err(e) => {
            eprintln!("opening book {name}: {e}");
            None
        }
    }
}

/// The engine with its opening book: `--book FILE`, else the preferences' (applied later).
fn with_book(
    engine: Box<dyn Engine>,
    file: Option<&std::path::Path>,
    seed: u64,
) -> (Box<dyn Engine>, EngineBook) {
    let fixed = file.and_then(|path| {
        open_book(
            std::fs::File::open(path)
                .map(|f| Box::new(std::io::BufReader::new(f)) as Box<dyn ReadSeek>),
            &path.display().to_string(),
        )
    });
    let book = EngineBook {
        fixed: fixed.is_some(),
        slot: Arc::new(Mutex::new(fixed)),
        loaded: None,
    };
    let engine = Box::new(WithBook::shared(engine, book.slot.clone(), seed));
    (engine, book)
}

/// The session's limits for the engine.
fn engine_limits(limits: SearchLimits) -> Limits {
    Limits {
        movetime: limits.movetime,
        depth: limits.depth,
        nodes: limits.nodes.map(u64::from),
        clock: limits.clock.map(|c| femtochess_engines::Clock {
            white: c.white,
            black: c.black,
            increment: c.increment,
            moves_to_go: c.moves_to_go,
        }),
        ..Limits::default()
    }
}

/// A voice of the card's `voices/`.
fn open_voice(
    files: &storage::FolderFiles,
    name: &str,
) -> std::io::Result<voice::Pack<Box<dyn ReadSeek>>> {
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

/// Converted Maia-3 weights named `name`: on the card, where the installer puts them
/// (`engines/maia3/`, as on the boards), else where tools/maia3 writes them
/// (`$FEMTOCHESS_MAIA3_DIR`, by default `~/.cache/femtochess`).
fn maia_weights(sd: &std::path::Path, name: &str) -> std::path::PathBuf {
    let file = format!("{name}.safetensors");
    let on_card = sd.join("engines/maia3").join(&file);
    if on_card.exists() {
        return on_card;
    }
    std::env::var_os("FEMTOCHESS_MAIA3_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache/femtochess"))
        })
        .unwrap_or_default()
        .join(file)
}

type Error = Box<dyn std::error::Error>;

/// The engine asked for; by default Maia-3 5M when its weights are there, else the provisional one.
fn make_engine(
    choice: Option<&str>,
    sd: &std::path::Path,
    elo: u32,
    seed: u64,
) -> Result<(Box<dyn Engine>, Option<u32>), Error> {
    let path = match choice {
        Some("provisional") => return Ok((Box::new(Provisional::new(seed)), None)),
        Some(file) if file.ends_with(".safetensors") => std::path::PathBuf::from(file),
        Some(name) => maia_weights(sd, name),
        None => {
            let default = maia_weights(sd, "maia3-5m");
            if !default.exists() {
                eprintln!(
                    "{} not found: playing the provisional engine (see tools/installer or tools/maia3)",
                    default.display()
                );
                return Ok((Box::new(Provisional::new(seed)), None));
            }
            default
        }
    };
    let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let model = Model::read_from(&mut std::io::BufReader::new(file))?;
    let mut maia = Maia3::new(model, seed);
    maia.set_elo(elo);
    maia.set_opponent_elo(elo);
    Ok((Box::new(maia), Some(elo)))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Args {
        mode,
        sd,
        engine,
        elo,
        sounds,
        voice,
        book,
        ble,
    } = parse_args()?;
    let phone = match ble {
        Some(name) => {
            let uuids = ble::UartUuids {
                service: pegasus::SERVICE_UUID.parse()?,
                rx: pegasus::RX_UUID.parse()?,
                tx: pegasus::TX_UUID.parse()?,
            };
            match ble::BluezUart::start(&name, uuids) {
                Ok(uart) => {
                    eprintln!("advertising as {name}: connect a phone app to use the board");
                    Some((uart, PegasusBoard::new(*b"10001", *b"1000000001")))
                }
                Err(e) => {
                    eprintln!("no Bluetooth: {e}");
                    None
                }
            }
        }
        None => None,
    };
    let files = storage::FolderFiles::new(sd.clone());
    let mut prefs = match files.read(preferences::PATH) {
        Ok(bytes) => {
            let (prefs, problems) = Preferences::from_toml(&String::from_utf8_lossy(&bytes));
            problems.iter().for_each(|p| eprintln!("{p}"));
            prefs
        }
        Err(_) => Preferences::default(),
    };
    if let Some(elo) = elo {
        prefs.elo = elo.clamp(preferences::ELO_MIN, preferences::ELO_MAX);
    }
    // The scripted demo is silent unless asked; a missing sound card is not an error.
    let level_override = sounds.or(match mode {
        Mode::Snapshots(_) | Mode::LichessDemo(_) | Mode::VintageDemo(_) => Some(Level::Off),
        _ => None,
    });
    let level = level_override.unwrap_or(sound_level(prefs.sound));
    let speaker = match level {
        Level::Off => None,
        _ => speaker::Speaker::open()
            .map_err(|e| eprintln!("no sound: {e}"))
            .ok(),
    };
    let sounds_rendered = speaker
        .as_ref()
        .map(|s| {
            Cue::ALL
                .into_iter()
                .map(|cue| (cue, femtochess_audio::synth::render(cue, s.sample_rate())))
                .collect()
        })
        .unwrap_or_default();
    // The board's renderer: headless at scale 1 into RGB565 for the scripted runs, whose snapshots
    // are then the board's pixels; in windows on the desktop otherwise.
    let scripted = matches!(
        mode,
        Mode::Snapshots(_) | Mode::LichessDemo(_) | Mode::VintageDemo(_)
    );
    if scripted {
        headless::Headless::install()?;
    } else if let Err(e) = slint::BackendSelector::new()
        .renderer_name("software".into())
        .select()
    {
        eprintln!("software renderer: {e}; drawing with the default one");
    }
    let device = DeviceWindow::new()?;
    if scripted {
        headless::set_size(device.window(), 480, 480);
    }

    let (board_tx, board_events) = mpsc::channel();
    let mut demo = None;
    let mut lichess_demo = None;
    let mut vintage_demo = None;
    let eboard_window = match &mode {
        Mode::Serial(path) => {
            // Unplugged, the board is looked for again until it is back.
            let again = path.clone();
            reader::spawn_reconnecting(
                Box::new(links::SerialLink::open(path)?),
                move || {
                    links::SerialLink::open(&again)
                        .map(|link| Box::new(link) as Box<dyn BoardLink>)
                        .map_err(|e| LinkError::Io(e.into()))
                },
                board_tx,
            )?;
            None
        }
        Mode::Emulated | Mode::Snapshots(_) | Mode::LichessDemo(_) | Mode::VintageDemo(_) => {
            let emulator = Arc::new(Mutex::new(BoardEmulator::new()));
            let again = emulator.clone();
            reader::spawn_reconnecting(
                Box::new(links::EmulatedLink::new(emulator.clone())),
                move || links::EmulatedLink::open(again.clone()),
                board_tx,
            )?;
            if let Mode::Snapshots(dir) = &mode {
                std::fs::create_dir_all(dir)?;
                demo = Some(demo::Demo::new(dir.clone(), emulator.clone()));
            }
            if let Mode::VintageDemo(dir) = &mode {
                std::fs::create_dir_all(dir)?;
                vintage_demo = Some(vintage_demo::VintageDemo::new(dir.clone()));
            }
            if let Mode::LichessDemo(dir) = &mode {
                std::fs::create_dir_all(dir)?;
                lichess_demo = Some(lichess_demo::LichessDemo::new(
                    dir.clone(),
                    emulator.clone(),
                ));
            }
            let window = eboard::open(emulator)?;
            if scripted {
                headless::set_size(window.window(), 544, 652);
            }
            Some(window)
        }
    };

    let (reply_tx, replies) = mpsc::channel();
    let (infos_tx, infos) = mpsc::channel();
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    // `--engine turochamp`, `microchess`, `rebel5`, `mm4` or `mm5` chooses that vintage opponent
    // for this run.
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
    let tables = femtochess_tablebase::Tablebases::open(&sd.join(femtochess_tablebase::DIR));
    match &tables {
        Some(t) => eprintln!(
            "endgame tables: {} files, up to {} pieces",
            t.count(),
            t.max_pieces()
        ),
        None => eprintln!("endgame tables: none on the card"),
    }
    // The computers of the network, for their engines: never in the scripted runs.
    let network: Arc<dyn femtochess_platform::LocalNetwork> = Arc::new(localnet::PcNetwork::new());
    let board = femtochess_remote::service::board(&mut secrets::FileSecrets::new())?;
    if scripted {
        prefs.computer = None;
    }
    let computer = prefs.computer.as_ref().and_then(|(id, _)| {
        let token = secrets::FileSecrets::new().get(&femtochess_remote::service::token_key(id))?;
        Some((id.clone(), token))
    });
    let engines = Engines {
        tables: tables.map(Arc::new),
        choice,
        sd: sd.clone(),
        book,
        seed,
        computer,
        network: network.clone(),
        board,
    };
    // Gaia when its network is on the card, or a computer's engine in its place; else the
    // human-like opponent stands in.
    let strong = sd.join(femtochess_gaia::NETWORK).exists() || engines.computer.is_some();
    eprintln!(
        "strong opponent: {}",
        if strong {
            "Gaia"
        } else {
            "none (no Gaia network on the card)"
        }
    );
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
    let opponent_elo = built.elo;
    let maia = opponent_elo.is_some();
    let engine_book = built.book;
    let engine = EngineWorker::spawn(built.engine, reply_tx.clone(), MIN_THINKING)?;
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
            problems.iter().take(3).for_each(|p| eprintln!("{p}"));
            eprintln!("opening names: {}", openings.len());
            openings
        }
        Err(_) => Openings::default(),
    };
    if prefs.opponent == Opponent::Strong && !strong {
        prefs.opponent = Opponent::HumanLike;
    }
    let kind = (prefs.opponent, prefs.vintage.clone(), prefs.vintage_level);
    let mut available = vec![Opponent::HumanLike, Opponent::Vintage];
    if sd.join(femtochess_gaia::NETWORK).exists() {
        available.insert(1, Opponent::Strong);
    }
    let mut ui = Ui::new(prefs, available, seed);
    ui.set_openings(openings);
    // The opening tree, for the analysis: what players do in each position.
    match files
        .open(femtochess_otree::PATH)
        .and_then(femtochess_otree::Tree::open)
    {
        Ok(tree) => {
            let header = tree.header();
            eprintln!(
                "opening tree: {} positions from {} games ({})",
                header.positions, header.games, header.source
            );
            ui.set_tree(tree);
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => eprintln!("opening tree: {e}"),
    }
    let books = files
        .read(books::INI)
        .map(|bytes| Books::from_ini(&String::from_utf8_lossy(&bytes)))
        .unwrap_or_default();
    eprintln!("opening books: {}", books.len());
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
    let offered = vintages(&sd);
    eprintln!("vintage programs: {}", offered.join(", "));
    ui.set_vintages(offered);
    let app = Rc::new(RefCell::new(App {
        session,
        ui,
        phone,
        last_codes: None,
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
        store: store::FolderStore::new(),
        saved: std::collections::HashMap::new(),
        speaker,
        sounds: sounds_rendered,
        level,
        engine,
        started: Instant::now(),
        board_events,
        replies,
        link_status: match &mode {
            Mode::Serial(path) => format!("Waiting for the board on {path}…"),
            _ => String::new(),
        },
        shown: None,
        lichess: Service::start(
            Arc::new(net::UreqHttp::new()),
            Box::new(secrets::FileSecrets::new()),
            femtochess_lichess::signin::PORT,
        ),
        computers: femtochess_remote::service::Service::start(
            network,
            Box::new(secrets::FileSecrets::new()),
        ),
        // The scripted runs remember no network on the PC, and take any free port.
        wifi: femtochess_wifi::service::Service::start(
            Box::new(wifi::SimWifi),
            if scripted {
                Box::new(wifi::MemorySecrets::default())
            } else {
                Box::new(secrets::FileSecrets::new())
            },
            if scripted { 0 } else { WIFI_PORT },
        ),
        power: None,
    }));
    // Opens the voice of the preferences (or of --voice).
    app.borrow_mut().apply_preferences();
    // A game a power cut interrupted, offered before the board is read (not in the scripted
    // runs).
    if !scripted {
        let mut app = app.borrow_mut();
        let kept = app
            .store
            .get(interrupted::KEY)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .and_then(|text| Interrupted::parse(&text));
        if let Some(kept) = kept {
            eprintln!("an interrupted game: {} moves", kept.game.ply_count());
            app.session.offer_interrupted(kept);
        }
    }

    let on = |command: Command| {
        let app = app.clone();
        move || app.borrow_mut().command(command)
    };
    device.on_undo(on(Command::Undo));
    device.on_open_new_game(on(Command::OpenNewGame));
    device.on_close_new_game(on(Command::CloseNewGame));
    device.on_weaker(on(Command::Weaker));
    device.on_stronger(on(Command::Stronger));
    device.on_open_vintage_picker(on(Command::OpenVintagePicker));
    device.on_close_vintage_picker(on(Command::CloseVintagePicker));
    device.on_vintage_weaker(on(Command::VintageWeaker));
    device.on_vintage_stronger(on(Command::VintageStronger));
    {
        let app = app.clone();
        device.on_vintage_tab(move |i| {
            let tabs = [VintageTab::Recent, VintageTab::Strength, VintageTab::Maker];
            if let Some(&tab) = usize::try_from(i).ok().and_then(|i| tabs.get(i)) {
                app.borrow_mut().command(Command::VintageTab(tab));
            }
        });
    }
    {
        // A row of the picker's list, and its star, do what the view says.
        let row = |star: bool| {
            let app = app.clone();
            move |i: i32| {
                let command = match &app.borrow().shown {
                    Some(View::Vintage(v)) => usize::try_from(i)
                        .ok()
                        .and_then(|i| v.items.get(i))
                        .and_then(|item| match item {
                            VintageItem::Row(row) if !star => Some(row.command),
                            VintageItem::Row(VintageRow {
                                side: RowSide::Star { command, .. },
                                ..
                            }) => Some(*command),
                            _ => None,
                        }),
                    _ => None,
                };
                if let Some(command) = command {
                    app.borrow_mut().command(command);
                }
            }
        };
        device.on_vintage_row(row(false));
        device.on_vintage_side(row(true));
    }
    device.on_open_clock(on(Command::OpenClock));
    device.on_close_clock(on(Command::CloseClock));
    {
        let app = app.clone();
        device.on_clock_mode(move |i| {
            if let Ok(i) = usize::try_from(i) {
                app.borrow_mut().command(Command::ClockMode(i));
            }
        });
    }
    {
        let app = app.clone();
        device.on_pick_clock(move |i| {
            if let Ok(i) = usize::try_from(i) {
                app.borrow_mut().command(Command::PickClock(i));
            }
        });
    }
    device.on_start(on(Command::Start));
    device.on_open_setup(on(Command::OpenSetup));
    device.on_close_setup(on(Command::CloseSetup));
    device.on_flip_board(on(Command::FlipBoard));
    device.on_start_setup(on(Command::StartFromSetup));
    device.on_open_lichess(on(Command::OpenLichess));
    device.on_close_lichess(on(Command::CloseLichess));
    device.on_lichess_action(on(Command::LichessAction));
    device.on_open_lichess_account(on(Command::OpenLichessAccount));
    device.on_cancel_seek(on(Command::CancelSeek));
    device.on_toggle_rated(on(Command::ToggleRated));
    device.on_open_ai(on(Command::OpenAi));
    device.on_next_ai_time(on(Command::NextAiTime));
    device.on_start_ai(on(Command::StartAi));
    device.on_accept_challenge(on(Command::AcceptChallenge));
    device.on_decline_challenge(on(Command::DeclineChallenge));
    device.on_open_settings(on(Command::OpenSettings));
    device.on_close_settings(on(Command::CloseSettings));
    device.on_try_voice(on(Command::TryVoice));
    {
        // A Wi-Fi button does what its view says.
        let app = app.clone();
        device.on_wifi_action(move |i| {
            let command = match &app.borrow().shown {
                Some(View::Wifi(v)) => usize::try_from(i)
                    .ok()
                    .and_then(|i| v.actions.get(i))
                    .map(|a| a.command),
                _ => None,
            };
            if let Some(command) = command {
                app.borrow_mut().command(command);
            }
        });
    }
    {
        let app = app.clone();
        device.on_books_page(move |i| {
            if let Ok(i) = usize::try_from(i) {
                app.borrow_mut().command(Command::BooksPage(i));
            }
        });
    }
    {
        let app = app.clone();
        device.on_pick_book(move |i| {
            if let Ok(i) = usize::try_from(i) {
                app.borrow_mut().command(Command::PickBook(i));
            }
        });
    }
    {
        // A settings row does what its view says.
        let app = app.clone();
        device.on_settings_row(move |i| {
            let command = match &app.borrow().shown {
                Some(View::Settings(v)) => usize::try_from(i)
                    .ok()
                    .and_then(|i| v.rows.get(i))
                    .map(|r| r.command),
                _ => None,
            };
            if let Some(command) = command {
                app.borrow_mut().command(command);
            }
        });
    }
    {
        let app = app.clone();
        device.on_set_sound(move |i| {
            let levels = [SoundLevel::Off, SoundLevel::Essential, SoundLevel::All];
            if let Some(&level) = usize::try_from(i).ok().and_then(|i| levels.get(i)) {
                app.borrow_mut().command(Command::SetSound(level));
            }
        });
    }
    {
        let app = app.clone();
        device.on_set_voice_language(move |i| {
            let language = match usize::try_from(i) {
                Ok(0) => VoiceLanguage::Off,
                Ok(i) => VoiceLanguage::Language(i - 1),
                Err(_) => return,
            };
            app.borrow_mut()
                .command(Command::SetVoiceLanguage(language));
        });
    }
    {
        let app = app.clone();
        device.on_set_voice_gender(move |i| {
            let gender = if i == 0 {
                VoiceGender::Man
            } else {
                VoiceGender::Woman
            };
            app.borrow_mut().command(Command::SetVoiceGender(gender));
        });
    }
    {
        let app = app.clone();
        device.on_set_speak(move |i| {
            let speak = if i == 0 { Speak::Opponent } else { Speak::Both };
            app.borrow_mut().command(Command::SetSpeak(speak));
        });
    }
    {
        let app = app.clone();
        device.on_seek(move |i| {
            if let Ok(i) = usize::try_from(i) {
                app.borrow_mut().command(Command::Seek(i));
            }
        });
    }
    {
        let app = app.clone();
        device.on_ai_level(move |level| {
            if let Ok(level) = u8::try_from(level) {
                app.borrow_mut().command(Command::AiLevel(level));
            }
        });
    }
    {
        let app = app.clone();
        device.on_ai_color(move |i| {
            let colors = [ColorChoice::White, ColorChoice::Random, ColorChoice::Black];
            if let Some(&c) = usize::try_from(i).ok().and_then(|i| colors.get(i)) {
                app.borrow_mut().command(Command::AiColor(c));
            }
        });
    }
    {
        // The game screen's buttons do what its view says.
        let app = app.clone();
        let app2 = app.clone();
        device.on_analysis_action(move |i| {
            let command = match &app2.borrow().shown {
                Some(View::Analysis(a)) => usize::try_from(i)
                    .ok()
                    .and_then(|i| a.actions.get(i))
                    .map(|a| a.command),
                _ => None,
            };
            if let Some(command) = command {
                app2.borrow_mut().command(command);
            }
        });
        let app3 = app.clone();
        device.on_interrupted_action(move |i| {
            let command = match &app3.borrow().shown {
                Some(View::Interrupted(v)) => usize::try_from(i)
                    .ok()
                    .and_then(|i| v.actions.get(i))
                    .map(|a| a.command),
                _ => None,
            };
            if let Some(command) = command {
                app3.borrow_mut().command(command);
            }
        });
        device.on_game_action(move |i| {
            let command = match &app.borrow().shown {
                Some(View::Game(g)) => usize::try_from(i)
                    .ok()
                    .and_then(|i| g.actions.get(i))
                    .map(|a| a.command),
                _ => None,
            };
            if let Some(command) = command {
                app.borrow_mut().command(command);
            }
        });
    }
    {
        let app = app.clone();
        device.on_setup_turn(move |i| {
            let turn = if i == 0 { Color::White } else { Color::Black };
            app.borrow_mut().command(Command::SetupTurn(turn));
        });
    }
    {
        let app = app.clone();
        device.on_toggle_castling(move |i| {
            if let Ok(i) = usize::try_from(i) {
                app.borrow_mut().command(Command::ToggleCastling(i));
            }
        });
    }
    {
        let app = app.clone();
        device.on_pick_opponent(move |i| {
            let opponent = [Opponent::HumanLike, Opponent::Strong, Opponent::Vintage];
            if let Some(&o) = usize::try_from(i).ok().and_then(|i| opponent.get(i)) {
                app.borrow_mut().command(Command::Opponent(o));
            }
        });
    }
    {
        let app = app.clone();
        device.on_pick_color(move |i| {
            let colors = [ColorChoice::White, ColorChoice::Random, ColorChoice::Black];
            if let Some(&c) = usize::try_from(i).ok().and_then(|i| colors.get(i)) {
                app.borrow_mut().command(Command::Color(c));
            }
        });
    }
    {
        let app = app.clone();
        device.on_set_elo_fraction(move |fraction| {
            let span = (preferences::ELO_MAX - preferences::ELO_MIN) as f32;
            let elo = preferences::ELO_MIN as f32 + fraction.clamp(0.0, 1.0) * span;
            app.borrow_mut().command(Command::SetElo(elo as u32));
        });
    }

    let timer = slint::Timer::default();
    {
        let app = app.clone();
        let weak = device.as_weak();
        let eboard_weak = eboard_window.as_ref().map(|w| w.as_weak());
        timer.start(slint::TimerMode::Repeated, TICK, move || {
            let mut app = app.borrow_mut();
            app.tick();
            if app
                .power
                .is_some_and(|(_, at)| app.now().saturating_sub(at) >= POWER_DELAY)
            {
                let _ = slint::quit_event_loop();
            }
            let Some(device) = weak.upgrade() else {
                return;
            };
            app.draw(&device);
            if let (Some(demo), Some(eboard)) = (
                demo.as_mut(),
                eboard_weak.as_ref().and_then(|w| w.upgrade()),
            ) && !demo.advance(&app.session, &app.ui, app.now(), &device, &eboard)
            {
                let _ = slint::quit_event_loop();
            }
            if let Some(script) = lichess_demo.as_mut()
                && !script.advance(&app.session, app.now(), &device)
            {
                let _ = slint::quit_event_loop();
            }
            if let Some(script) = vintage_demo.as_mut()
                && !script.advance(app.now(), &device)
            {
                let _ = slint::quit_event_loop();
            }
        });
    }

    device.show()?;
    if let Some(w) = &eboard_window {
        w.show()?;
    }
    slint::run_event_loop()?;
    let mut app = app.borrow_mut();
    if let Some(game) = app.session.game_in_progress() {
        app.save(&game);
    }
    // Restarted from the board: the simulator starts again, with the same arguments.
    if let Some((Power::Restart, _)) = app.power {
        std::process::Command::new(std::env::current_exe()?)
            .args(std::env::args_os().skip(1))
            .spawn()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every program offered on a ROM is played by a machine of `femtochess_retro`.
    #[test]
    fn every_rom_program_is_played_by_a_machine() {
        for set in rom_programs() {
            assert!(femtochess_retro::machines::plays(set), "{set}");
        }
    }

    /// At each request, the wall clock's time and the live machine's (none before it is live).
    type Seen = Arc<Mutex<Vec<(f64, Option<f64>)>>>;

    /// The Stratos, its machine's time noted at each request with the wall clock's.
    struct Watched {
        machine: femtochess_retro::stratos::Stratos,
        started: Instant,
        seen: Seen,
    }

    impl Engine for Watched {
        fn name(&self) -> &str {
            self.machine.name()
        }

        fn set_option(&mut self, name: &str, value: &str) {
            self.machine.set_option(name, value);
        }

        fn new_game(&mut self) {
            self.machine.new_game();
        }

        fn idle(&mut self) -> Option<Duration> {
            self.machine.idle()
        }

        fn go(
            &mut self,
            position: &femtochess_core::shakmaty::Chess,
            history: &[femtochess_core::shakmaty::Chess],
            limits: &Limits,
        ) -> Option<femtochess_engines::SearchResult> {
            let seen = (
                self.started.elapsed().as_secs_f64(),
                self.machine.live_seconds(),
            );
            if let Ok(mut all) = self.seen.lock() {
                all.push(seen);
            }
            self.machine.go(position, history, limits)
        }
    }

    /// A vintage game in real time as the simulator plays it: the Stratos from the card at a
    /// five-minute game (its `c1`), live as the preferences have it by default, on an engine
    /// worker, against the session's clocks; the player moves after eight seconds each time
    /// (longer than the hands take on the machine's board). The machine's time keeps pace with
    /// the wall clock, so with the game's clocks, which count all of it, and its side's clock
    /// counts its thinking.
    #[test]
    #[ignore = "a minute of real time, with the Stratos's ROM on the card"]
    fn a_live_machine_keeps_time_with_the_games_clocks() {
        use femtochess_core::board::{Orientation, codes_from_board};
        use femtochess_core::shakmaty::uci::UciMove;
        use femtochess_core::shakmaty::{Board, Position};

        let Some(rom) = machine_rom(&storage::FolderFiles::default_root(), "stratos") else {
            eprintln!("no Stratos ROM on the card: skipped");
            return;
        };
        let level = preferences::vintage_levels("stratos")
            .iter()
            .position(|level| level.option == "c1")
            .expect("c1");
        let prefs = Preferences {
            opponent: Opponent::Vintage,
            vintage: "stratos".into(),
            vintage_level: u8::try_from(level + 1).expect("a level"),
            ..Preferences::default()
        };
        let started = Instant::now();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut machine = Watched {
            machine: femtochess_retro::stratos::Stratos::new(
                femtochess_retro::stratos::Model::Stratos,
                &rom,
                "c1",
            ),
            started,
            seen: seen.clone(),
        };
        machine.set_option(
            femtochess_retro::follow::REAL_TIME,
            prefs.vintage_speed.option(),
        );
        let (tx, replies) = mpsc::channel();
        let mut worker = EngineWorker::spawn(Box::new(machine), tx, MIN_THINKING).expect("thread");
        let mut session = Session::new(Settings {
            cadence: prefs.game_cadence(),
            ..Settings::default()
        });
        let game = prefs.game_cadence();
        let now = || started.elapsed();
        let board = |board: &Board| codes_from_board(board, Orientation::WhiteBottom);
        session.on_board(&board(&Board::new()), now());
        let mut took = Vec::new();
        for ply in 0..5 {
            std::thread::sleep(Duration::from_secs(8));
            // The player's move: the first legal one in UCI order, shifted by the ply.
            let position = session.game().current().clone();
            let mut moves: Vec<_> = position.legal_moves().into_iter().collect();
            moves.sort_by_key(|m| UciMove::from_standard(*m).to_string());
            let mut after = position.clone();
            after.play_unchecked(moves[(ply * 5) % moves.len()]);
            let effects = session.on_board(&board(after.board()), now());
            let Some(Effect::Search {
                id,
                position,
                history,
                limits,
            }) = effects
                .into_iter()
                .find(|e| matches!(e, Effect::Search { .. }))
            else {
                panic!("no search")
            };
            let asked = now();
            worker.search(id, position, history, engine_limits(limits));
            let reply = replies
                .recv_timeout(Duration::from_secs(120))
                .expect("the machine's move");
            took.push((now() - asked).as_secs_f64());
            let best = reply.result.expect("a move").best;
            session.on_engine_move(id, best, now());
            session.on_board(&board(&session.expected_board()), now());
        }
        let at = now();
        let left = |color| session.clock().remaining(color, at).as_secs_f64();
        let femtochess_core::clock::Cadence::Game(control) = game else {
            panic!("a game in five minutes")
        };
        let base = control.base.as_secs_f64();
        let seen = seen.lock().map(|s| s.clone()).unwrap_or_default();
        // The machine's time against the wall clock's at each move of the player, once live.
        let ahead: Vec<f64> = seen
            .iter()
            .filter_map(|&(wall, machine)| machine.map(|m| m - wall))
            .collect();
        let thought: f64 = took.iter().sum();
        eprintln!("the machine's moves took {took:.2?} s, its time ahead of the wall {ahead:.3?}");
        eprintln!(
            "clocks: White used {:.2} s, Black {:.2} s; {:.2} s since the game began",
            base - left(Color::White),
            base - left(Color::Black),
            at.as_secs_f64()
        );
        assert_eq!(ahead.len(), 4, "{seen:?}");
        let spread = ahead.iter().copied().fold(f64::MIN, f64::max)
            - ahead.iter().copied().fold(f64::MAX, f64::min);
        assert!(spread < 0.2, "{ahead:?}");
        assert!(((base - left(Color::Black)) - thought).abs() < 0.1);
    }
}
