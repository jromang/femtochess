//! What builds the engines: Maia from its weights, Gaia or a computer of the network in its
//! place, the vintage machines from their ROMs on the card, the provisional engine; their
//! opening books and the endgame tables.
//!
//! Maia and Gaia are the big engines (Maia some 21 MiB in f32, 6 in int8; Gaia some 16; a board's
//! PSRAM is 32): they are built on their own threads ([`Ready::Make`]), Gaia on a thread of its
//! own name ([`femtochess_platform::ThreadClass::Gaia`]) whose stack the board sizes for its
//! construction and its searches; the small ones by the caller ([`Ready::Built`]).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use femtochess_bounded::Source;
use femtochess_core::books;
use femtochess_core::preferences::{self, Opponent, Preferences};
use femtochess_core::session::SearchLimits;
use femtochess_engines::polyglot::{Book, SharedBook, WithBook};
use femtochess_engines::provisional::Provisional;
use femtochess_engines::worker::{BuildError, Make};
use femtochess_engines::{Engine, Limits};
use femtochess_platform::{Files as _, LocalNetwork, ReadSeek, ThreadClass};
use femtochess_retro::rom::VerifiedSet;
use femtochess_retro::{cartridge, machines, rom};
use femtochess_storage::FolderFiles;
use femtochess_ui_model::{VintageModule, text};
use log::{info, warn};

use crate::makers::{MaiaWeights, Makers};

/// The computers of the network, for Gaia's place: how to reach them, and who the board is to
/// them.
#[derive(Clone)]
pub(crate) struct Remote {
    pub network: Arc<dyn LocalNetwork>,
    pub board: femtochess_remote::client::Board,
}

/// A computer of the network whose engine plays in Gaia's place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Computer {
    /// Its bridge's id.
    pub id: String,
    /// The board's token for it.
    pub token: String,
}

impl Remote {
    pub(crate) fn connector(&self, computer: &Computer) -> femtochess_remote::client::Connect {
        femtochess_remote::service::connector(
            self.network.clone(),
            self.board.clone(),
            computer.id.clone(),
            computer.token.clone(),
        )
    }
}

/// What builds the engine for an opponent.
#[derive(Clone)]
pub(crate) struct Engines {
    /// The engine asked for (`--engine` on the PC): Maia's weights by name (`maia3-5m`, its int8
    /// network `maia3-5m-int8`) or file, or the provisional engine.
    pub choice: Option<String>,
    /// Where else Maia's weights may be, after the card.
    pub maia_dir: Option<PathBuf>,
    /// Maia's networks in int8, a network named in f32 too ([`crate::Config::maia_int8`]).
    pub int8: bool,
    /// The Syzygy tables on the card, for Gaia (never for Maia).
    pub tables: Option<Arc<femtochess_tablebase::Tablebases>>,
    pub card: FolderFiles,
    /// A book file over the preferences (`--book` on the PC).
    pub book: Option<PathBuf>,
    pub seed: u64,
    /// The computer in Gaia's place, when one is chosen.
    pub computer: Option<Computer>,
    /// The local network, when the board has one.
    pub remote: Option<Remote>,
    pub makers: Makers,
}

/// The opponent that the preferences choose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OpponentSpec {
    pub kind: Opponent,
    /// The vintage program, by its MAME set's name, its level from 1, and its cartridge.
    pub vintage: String,
    pub level: u8,
    pub module: String,
}

impl OpponentSpec {
    /// An opponent of this `kind`, the preferences' vintage program chosen for a vintage one.
    pub(crate) fn of(prefs: &Preferences, kind: Opponent) -> OpponentSpec {
        OpponentSpec {
            kind,
            vintage: prefs.vintage.clone(),
            level: prefs.vintage_level,
            module: prefs.vintage_module.clone(),
        }
    }
}

/// An engine to start: built already, or to be built on its thread.
pub(crate) enum Ready {
    /// A small engine, built by the caller (a vintage machine, its ROM unpacked; the provisional
    /// engine).
    Built(Box<dyn Engine>),
    /// A big one, built on its thread (`thread`, its class) once the engine before
    /// it is gone: Maia, its weights read there; Gaia, its per-thread data built on that
    /// thread's stack.
    Make { thread: ThreadClass, make: Make },
}

/// An opponent ready to start: who it is, before it is built; its book if it takes one.
pub(crate) struct Plan {
    pub ready: Ready,
    pub name: String,
    /// Its Elo if it is Maia.
    pub elo: Option<u32>,
    /// Its opening book, or the one of the provisional engine that takes its place if it cannot be
    /// built.
    pub book: Option<EngineBook>,
}

impl Engines {
    /// Gaia's place: the computer's engine while it answers, else Gaia on the card (`local`).
    /// `None` with neither.
    fn strong(
        computer: Option<&Computer>,
        remote: Option<&Remote>,
        local: Result<Box<dyn Engine>, BuildError>,
    ) -> Result<Box<dyn Engine>, BuildError> {
        match (computer, remote) {
            (Some(computer), Some(remote)) => {
                let connect = remote.connector(computer);
                // Whoever chose a computer may have no Gaia on the card.
                let local = local.inspect_err(|e| info!("none stands in for the computer: {e}"));
                Ok(Box::new(femtochess_remote::client::RemoteOrLocal::new(
                    connect,
                    local.ok(),
                )))
            }
            _ => local,
        }
    }

    /// Gaia's network on the card.
    pub(crate) fn gaia_network(&self) -> PathBuf {
        self.card.root().join(femtochess_gaia::NETWORK)
    }

    /// Gaia can be built: its network is on the card, and is one (not another network's file,
    /// nor one cut short).
    pub(crate) fn has_gaia(&self) -> bool {
        (self.makers.is_network)(&self.gaia_network())
    }

    /// Gaia's place can be played: Gaia's network on the card, or a computer of the network.
    pub(crate) fn has_strong(&self) -> bool {
        self.computer.is_some() || self.has_gaia()
    }

    /// The opponent that plays for the preferences' `opponent`: the human-like one in place of
    /// the strong one the device cannot offer now.
    pub(crate) fn plays(&self, opponent: Opponent) -> Opponent {
        if opponent == Opponent::Strong && !self.has_strong() {
            Opponent::HumanLike
        } else {
            opponent
        }
    }

    /// Gaia's place (its own, or a computer's in its place, Gaia then standing in when the
    /// computer does not answer), with the endgame tables, built on Gaia's thread; with the
    /// opening book in `book` when it plays. The analyst keeps an empty slot so
    /// it can take up the opponent's book without rebuilding the search pool.
    pub(crate) fn gaia(&self, book: &EngineBook) -> Ready {
        let slot = book.slot.clone();
        let (computer, remote) = (self.computer.clone(), self.remote.clone());
        let (tables, seed) = (self.tables.clone(), self.seed);
        let gaia = (self.makers.gaia)(self.gaia_network());
        let make: Make = Box::new(move |stop| {
            let engine = Engines::strong(computer.as_ref(), remote.as_ref(), gaia(stop))?;
            let engine: Box<dyn Engine> = Box::new(WithBook::shared(engine, slot, seed));
            // In an ending of the tables, their move.
            Ok(match tables {
                Some(tables) => Box::new(femtochess_tablebase::WithTablebases::new(engine, tables)),
                None => engine,
            })
        });
        Ready::Make {
            thread: ThreadClass::Gaia,
            make,
        }
    }

    /// The tutor's judge beside Maia where Gaia does not fit: the computer of the network alone,
    /// none without one (#90). Small: built by the caller.
    pub(crate) fn computer_judge(&self) -> Option<Ready> {
        let computer = self.computer.as_ref()?;
        let remote = self.remote.as_ref()?;
        let connect = remote.connector(computer);
        Some(Ready::Built(Box::new(
            femtochess_remote::client::RemoteOrLocal::new(connect, None),
        )))
    }

    /// Maia's weights are there: the human-like opponent is Maia.
    pub(crate) fn has_maia(&self) -> bool {
        self.maia_file().is_some()
    }

    /// A Maia of the tutor's own, for the players' share beside another opponent (#90): where
    /// Maia and Gaia fit together (the PC, the CoreP4X). Built on its thread.
    pub(crate) fn tutor_maia(&self, elo: u32) -> Option<Ready> {
        let weights = self.maia_file()?;
        Some(Ready::Make {
            thread: ThreadClass::Engine,
            make: (self.makers.maia)(weights, elo, self.seed),
        })
    }

    /// Whether the opponent built for `opponent` is a big engine: Maia, or Gaia (with its
    /// network on the card: a computer of the network alone is small, but Gaia's place is built
    /// as Gaia's all the same).
    pub(crate) fn big(&self, opponent: Opponent) -> bool {
        match opponent {
            Opponent::Vintage => false,
            Opponent::Strong => true,
            Opponent::HumanLike => self.maia_file().is_some(),
        }
    }

    /// The vintage opponent is one of the historical programs, as they were (their own book, or
    /// none); the human-like one Maia (its own
    /// openings), or the provisional engine with a book when Maia's weights are missing.
    pub(crate) fn build(&self, spec: &OpponentSpec, elo: u32) -> Plan {
        if spec.kind == Opponent::Vintage {
            let vintage = spec.vintage.as_str();
            let (mut engine, program): (Box<dyn Engine>, &str) = match vintage {
                "microchess" => (
                    Box::new(femtochess_retro::microchess::MicroChess::default()),
                    vintage,
                ),
                name => match machine_rom(&self.card, name) {
                    Some(program)
                        if let Some(engine) =
                            vintage_engine(&self.card, &program, &spec.module) =>
                    {
                        (engine, vintage)
                    }
                    Some(_) => {
                        warn!("{name}: no machine plays this set, Turochamp plays");
                        (
                            Box::new(femtochess_retro::turochamp::Turochamp::default()),
                            "turochamp",
                        )
                    }
                    None => {
                        if name != "turochamp" {
                            let archive = femtochess_retro::rom::archive_set(name);
                            warn!(
                                "engines/retro/{archive}.zip: no ROM on the card, Turochamp plays"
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
                let n = usize::from(spec.level.clamp(1, levels.len() as u8)) - 1;
                engine.set_option("Level", levels[n].option);
            }
            return Plan {
                name: engine.name().to_string(),
                ready: Ready::Built(engine),
                elo: None,
                book: None,
            };
        }
        // Gaia at full strength, its openings from the Polyglot book as the other engines'.
        if spec.kind == Opponent::Strong {
            let book = book_slot(self.book.as_deref());
            let name = match (&self.computer, self.has_gaia()) {
                (Some(_), false) => femtochess_remote::client::UNNAMED,
                _ => text::GAIA,
            };
            return Plan {
                ready: self.or_provisional(self.gaia(&book), &book),
                name: name.to_string(),
                elo: None,
                book: Some(book),
            };
        }
        // Maia at its level, read on its thread; else the provisional engine with a book.
        if let Some(weights) = self.maia_file() {
            let mut book = book_slot(self.book.as_deref());
            let maia = Ready::Make {
                thread: ThreadClass::Engine,
                make: (self.makers.maia)(weights, elo, self.seed),
            };
            let ready = self.or_provisional(maia, &book);
            book.spare = true;
            return Plan {
                ready,
                name: format!("Maia {elo}"),
                elo: Some(elo),
                book: Some(book),
            };
        }
        if self.choice.is_none() {
            let mut files = vec![self.maia_weights(DEFAULT_MAIA)];
            if self.int8 {
                files.insert(
                    0,
                    self.maia_weights(&format!("{DEFAULT_MAIA}{INT8_SUFFIX}")),
                );
            }
            let files: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
            warn!(
                "{} not found: playing the provisional engine (see tools/installer or tools/maia3)",
                files.join(" nor ")
            );
        }
        self.provisional()
    }

    /// The provisional engine, with a book.
    pub(crate) fn provisional(&self) -> Plan {
        let book = book_slot(self.book.as_deref());
        Plan {
            ready: Ready::Built(provisional(self.seed, book.slot.clone())),
            name: Provisional::NAME.to_string(),
            elo: None,
            book: Some(book),
        }
    }

    /// `ready`, with the provisional engine in its place if it cannot be built (Maia's weights
    /// gone from the card), playing from `book`: nobody waits for an opponent to be built, and one
    /// always plays.
    fn or_provisional(&self, ready: Ready, book: &EngineBook) -> Ready {
        let (seed, slot) = (self.seed, book.slot.clone());
        match ready {
            Ready::Make { thread, make } => Ready::Make {
                thread,
                make: Box::new(move |stop| {
                    make(stop).or_else(|e| {
                        if stop.is_stopped() || matches!(e, BuildError::GivenUp) {
                            return Err(e);
                        }
                        warn!("engine: {e}; the provisional engine plays");
                        Ok(provisional(seed, slot))
                    })
                }),
            },
            built @ Ready::Built(_) => built,
        }
    }

    /// Converted Maia-3 weights named `name`: on the card, where the installer puts them
    /// (`engines/maia3/`), else in [`Engines::maia_dir`] when there is one.
    fn maia_weights(&self, name: &str) -> PathBuf {
        let file = format!("{name}.safetensors");
        let on_card = self.card.root().join("engines/maia3").join(&file);
        match &self.maia_dir {
            Some(dir) if !on_card.exists() => dir.join(file),
            _ => on_card,
        }
    }

    /// Maia's weights for the engine asked for; by default Maia-3 5M's when they are there (in
    /// int8 where Maia runs in int8: its int8 file, or its f32 file to quantize). `None`: the
    /// provisional engine plays.
    fn maia_file(&self) -> Option<MaiaWeights> {
        match self.choice.as_deref() {
            Some("provisional") => None,
            Some(file) if file.ends_with(".safetensors") => {
                Some(MaiaWeights::file(PathBuf::from(file)))
            }
            Some(name) => Some(self.network(name)),
            None => Some(self.network(DEFAULT_MAIA)).filter(|default| default.path.exists()),
        }
    }

    /// Maia's network `name` as this device reads it: a name in f32 (`maia3-5m`) is its int8
    /// network's (`maia3-5m-int8`) where Maia runs in int8 ([`Engines::int8`]); an int8 network
    /// is its own file, else its f32 network's file, quantized while it is read.
    fn network(&self, name: &str) -> MaiaWeights {
        let name = match name.strip_suffix(INT8_SUFFIX) {
            None if self.int8 => format!("{name}{INT8_SUFFIX}"),
            _ => name.to_string(),
        };
        let path = self.maia_weights(&name);
        match name.strip_suffix(INT8_SUFFIX) {
            Some(f32_name) if !path.exists() => MaiaWeights {
                path: self.maia_weights(f32_name),
                quantize: true,
            },
            _ => MaiaWeights::file(path),
        }
    }
}

/// The provisional engine, playing from the book in `slot`.
fn provisional(seed: u64, slot: SharedBook<Box<dyn ReadSeek>>) -> Box<dyn Engine> {
    Box::new(WithBook::shared(Provisional::new(seed), slot, seed))
}

/// Maia-3 5M: the human-like opponent's network by default.
const DEFAULT_MAIA: &str = "maia3-5m";

/// The name of Maia's int8 network after its f32 one's: `maia3-5m-int8`.
pub(crate) const INT8_SUFFIX: &str = "-int8";

/// The programs on ROMs, by their MAME set's name: the vintage programs but the first two.
pub(crate) fn rom_programs() -> &'static [&'static str] {
    &preferences::VINTAGE[2..]
}

/// A machine's program from its MAME set on the card (`engines/retro/rebel5.zip`…), its files
/// found by their CRC-32.
pub(crate) fn machine_rom(card: &FolderFiles, set: &str) -> Option<VerifiedSet> {
    if !rom_programs().contains(&set) {
        return None;
    }
    card_set(card, set)
}

/// A DOS archive may include several builds in addition to the selected program.
const LONGEST_SET: usize = 16 * 1024 * 1024;

/// A machine's or a cartridge's MAME set on the card, in `engines/retro/<set>.zip` or the archive
/// it shares.
pub(crate) fn card_set(card: &FolderFiles, set: &str) -> Option<VerifiedSet> {
    with_archive(
        card,
        set,
        |mut input| rom::read_set(&mut input, set),
        std::convert::identity,
    )
}

/// During start-up the chosen opponent can already occupy most of PSRAM.
pub(crate) fn card_set_present(card: &FolderFiles, set: &str) -> bool {
    with_archive(card, set, |mut input| rom::check_set(&mut input, set), drop).is_some()
}

fn with_archive<T>(
    card: &FolderFiles,
    set: &str,
    streamed: impl FnOnce(Box<dyn ReadSeek>) -> Result<T, rom::ReadError>,
    buffered: impl FnOnce(VerifiedSet) -> T,
) -> Option<T> {
    let archive = rom::archive_set(set);
    let path = format!("engines/retro/{archive}.zip");
    let mut input = match card.open(&path) {
        Ok(input) => input,
        Err(e) => {
            // Most sets are not on the card.
            if e.kind() != std::io::ErrorKind::NotFound {
                warn!("{path}: {e}");
            }
            return None;
        }
    };
    let verify = || -> Result<T, rom::ReadError> {
        let mut source = Source::new(&mut input)?;
        // The compressed archive and verified bytes coexist on the fast
        // hardware SHA path. Stream sets too large to fit twice in PSRAM.
        if source.len() <= LONGEST_SET as u64
            && rom::set_files(set).any(|file| file.size > LONGEST_SET / 2)
        {
            return streamed(input);
        }
        let zip = source.bytes("an archive", source.len(), LONGEST_SET)?;
        let program = rom::load_set_with(&zip, set, femtochess_sdpack::hash::Sha256::digest)?;
        Ok(buffered(program))
    };
    match verify() {
        Ok(rom) => Some(rom),
        Err(e) => {
            warn!("{path}: {e}");
            None
        }
    }
}

/// The cartridges of the machines on the card, among those whose archive verified
/// (`rom_cache`). Several machines can share a socket type.
pub(crate) fn vintage_modules(offered: &crate::rom_cache::Offered) -> Vec<VintageModule> {
    let mut modules = Vec::new();
    for &host in rom_programs() {
        let options = cartridge::options(host);
        if options.is_empty() || !offered.programs.iter().any(|s| s == host) {
            continue;
        }
        for &set in options {
            if offered.modules.contains(set)
                && let Some(name) = cartridge::name(set)
            {
                modules.push(VintageModule {
                    host,
                    set,
                    name,
                    automatic: cartridge::selected(host, "auto") == Some(set),
                });
            }
        }
    }
    modules
}

/// Recheck at insertion in case the card changed after startup. A missing
/// cartridge still leaves the original machine playable.
fn vintage_engine(
    card: &FolderFiles,
    program: &VerifiedSet,
    choice: &str,
) -> Option<Box<dyn Engine>> {
    if let Some(set) = cartridge::selected(program.set(), choice)
        && let Some(inserted) = card_set(card, set)
        && let Some(engine) = cartridge::engine(program, &inserted)
    {
        info!("{} with cartridge {set}", program.set());
        return Some(engine);
    }
    machines::engine_on_card(program, card.clone())
}

/// The book the engine plays from, which the player can change between moves.
pub(crate) struct EngineBook {
    pub slot: SharedBook<Box<dyn ReadSeek>>,
    /// The file of `books/engine/` in the slot (none for a book file given over the
    /// preferences, or no book).
    loaded: Option<String>,
    play: femtochess_core::books::BookPlay,
    /// A book file given over the preferences holds the slot until a book is chosen on the
    /// screen or on the board.
    fixed: bool,
    /// Nobody plays from it: Maia has its own openings. The provisional engine does in its place.
    spare: bool,
}

impl EngineBook {
    pub(crate) fn empty() -> Self {
        book_slot(None)
    }

    /// Hints must search even in a book position. Only lend a worker whose
    /// book can be detached without waiting for the card.
    pub(crate) fn detach(&mut self) -> bool {
        match self.slot.try_lock() {
            Ok(mut slot) => {
                *slot = None;
                self.loaded = None;
                true
            }
            Err(error) => {
                warn!("cannot detach the opening book: {error}");
                false
            }
        }
    }

    /// The provisional engine plays from it, in the place of the engine that could not be built.
    pub(crate) fn serve(&mut self) {
        self.spare = false;
    }

    /// The book of the preferences plays from now on, whatever file was given over them.
    pub(crate) fn unfix(&mut self) {
        self.fixed = false;
    }

    /// Puts the preferences' book in the slot, unless a file given over them holds it.
    pub(crate) fn follow(
        &mut self,
        preferred: Option<&str>,
        play: femtochess_core::books::BookPlay,
        files: &FolderFiles,
    ) {
        if self.fixed || self.spare || (self.loaded.as_deref() == preferred && self.play == play) {
            return;
        }
        // A search can hold the slot while reading from the card. Leave the old
        // selection in place until the application can update it without waiting.
        let mut slot = match self.slot.try_lock() {
            Ok(slot) => slot,
            Err(std::sync::TryLockError::WouldBlock) => return,
            Err(std::sync::TryLockError::Poisoned(error)) => {
                warn!("recovering the opening book after a failed search: {error}");
                error.into_inner()
            }
        };
        if self.loaded.as_deref() != preferred {
            *slot = preferred
                .and_then(|name| open_book(files.open(&format!("{}/{name}", books::DIR)), name));
            self.loaded = preferred.map(str::to_string);
        }
        if let Some(book) = slot.as_mut() {
            book.configure(play);
        }
        self.play = play;
    }
}

/// A book from its file, if it can be read.
pub(crate) fn open_book(
    source: std::io::Result<Box<dyn ReadSeek>>,
    name: &str,
) -> Option<Book<Box<dyn ReadSeek>>> {
    match source.and_then(Book::new) {
        Ok(book) => {
            info!("opening book {name}: {} entries", book.len());
            Some(book)
        }
        Err(e) => {
            warn!("opening book {name}: {e}");
            None
        }
    }
}

/// The slot of an engine's opening book: `file`, else the preferences' (put in later).
fn book_slot(file: Option<&Path>) -> EngineBook {
    let fixed = file
        .and_then(|path| open_book(femtochess_storage::open(path), &path.display().to_string()));
    EngineBook {
        fixed: fixed.is_some(),
        slot: Arc::new(Mutex::new(fixed)),
        loaded: None,
        play: femtochess_core::books::BookPlay::default(),
        spare: false,
    }
}

/// The session's limits for the engine.
pub fn engine_limits(limits: SearchLimits) -> Limits {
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

    /// The vintage cartridges `card` offers to the machines `installed`.
    fn cartridges(card: &Path, installed: &[&str]) -> Vec<(&'static str, &'static str, bool)> {
        let offered = crate::rom_cache::Offered {
            programs: installed.iter().map(ToString::to_string).collect(),
            modules: ["hg170", "hg240"]
                .into_iter()
                .filter(|set| card_set(&FolderFiles::new(card.to_path_buf()), set).is_some())
                .collect(),
            ..Default::default()
        };
        vintage_modules(&offered)
            .iter()
            .map(|m| (m.host, m.set, m.automatic))
            .collect()
    }

    fn card_with_machines(name: &str) -> PathBuf {
        let card = std::env::temp_dir().join(format!("femtochess-{name}-{}", std::process::id()));
        std::fs::create_dir_all(card.join("engines/retro")).expect("temporary card");
        card
    }

    #[test]
    fn a_damaged_cartridge_is_not_offered() {
        let card = card_with_machines("damaged-cartridge");
        std::fs::write(card.join("engines/retro/hg170.zip"), b"bad archive").expect("written");
        assert!(cartridges(&card, &["mm1", "mm2"]).is_empty());
        std::fs::remove_dir_all(&card).expect("temporary card");
    }

    #[test]
    #[ignore = "needs the ROMs"]
    fn only_verified_cartridges_for_installed_hosts_are_offered() {
        use femtochess_core::shakmaty::{Chess, Position, uci::UciMove};
        let card = card_with_machines("cartridges");
        let copy = |set: &str| {
            let to = card.join(format!("engines/retro/{set}.zip"));
            std::fs::write(&to, femtochess_test_support::rom_archive(set)).expect("written");
            to
        };
        let cartridge = copy("hg170");
        assert_eq!(
            cartridges(&card, &["mm1", "mm2"]),
            [("mm1", "hg170", false)]
        );
        assert!(cartridges(&card, &["mm2"]).is_empty());

        // The card's own scan finds the cartridge with its machine.
        copy("mm1");
        let found =
            crate::rom_cache::vintages(&FolderFiles::new(card.clone()), None, true, |_, _| {});
        assert!(found.programs.iter().any(|name| name == "mm1"));
        assert!(found.modules.contains("hg170"));

        // The cartridge changes the machine's reply; once gone, the machine plays without it.
        let engines = engines_on(&card, None, false);
        let start = Chess::default();
        let mut pos = start.clone();
        let e4 = "e2e4".parse::<UciMove>().expect("e4");
        pos.play_unchecked(e4.to_move(&start).expect("legal"));
        let history = [start, pos.clone()];
        let reply = |choice: &str| {
            let spec = OpponentSpec {
                kind: Opponent::Vintage,
                vintage: "mm1".into(),
                level: 1,
                module: choice.to_string(),
            };
            let plan = engines.build(&spec, 1500);
            let Ready::Built(mut engine) = plan.ready else {
                panic!("expected a local engine")
            };
            let found = engine.go(&pos, &history, &Limits::default());
            UciMove::from_standard(found.expect("reply").best).to_string()
        };
        assert_eq!(reply("none"), "c7c5");
        assert_eq!(reply("hg170"), "e7e5");
        std::fs::remove_file(&cartridge).expect("removed");
        assert_eq!(reply("hg170"), "c7c5");
        std::fs::remove_dir_all(&card).expect("temporary card");
    }

    /// Engines on `card`, `choice` asked for, Maia's networks in int8 or not.
    fn engines_on(card: &Path, choice: Option<&str>, int8: bool) -> Engines {
        Engines {
            choice: choice.map(str::to_string),
            maia_dir: None,
            int8,
            tables: None,
            card: FolderFiles::new(card.to_path_buf()),
            book: None,
            seed: 1,
            computer: None,
            remote: None,
            makers: Makers::default(),
        }
    }

    /// `maia3-5m-int8` (#155): its int8 file when it is on the card, else Maia-3 5M's f32 file
    /// quantized while it is read.
    #[test]
    fn an_int8_maia_is_its_file_or_the_f32_one_quantized() {
        let card = std::env::temp_dir().join(format!("femtochess-app-int8-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&card);
        let folder = card.join("engines/maia3");
        std::fs::create_dir_all(&folder).expect("a folder");
        std::fs::write(folder.join("maia3-5m.safetensors"), b"f32").expect("written");
        let engines = |choice: &str| engines_on(&card, Some(choice), false);
        let quantized = MaiaWeights {
            path: folder.join("maia3-5m.safetensors"),
            quantize: true,
        };
        assert_eq!(engines("maia3-5m-int8").maia_file(), Some(quantized));
        assert_eq!(
            engines("maia3-5m").maia_file(),
            Some(MaiaWeights::file(folder.join("maia3-5m.safetensors")))
        );
        std::fs::write(folder.join("maia3-5m-int8.safetensors"), b"int8").expect("written");
        assert_eq!(
            engines("maia3-5m-int8").maia_file(),
            Some(MaiaWeights::file(folder.join("maia3-5m-int8.safetensors")))
        );
        let _ = std::fs::remove_dir_all(card);
    }

    /// Where Maia runs in int8 (the CoreP4X, #155): Maia-3 5M by default, and by its f32 name
    /// too, is its int8 file; without it, its f32 file quantized while read; with neither, the
    /// provisional engine. A file named is read as it is. In f32 (the simulator), the f32 file.
    #[test]
    fn where_maia_runs_in_int8_its_names_are_its_int8_networks() {
        let card =
            std::env::temp_dir().join(format!("femtochess-app-board-int8-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&card);
        let folder = card.join("engines/maia3");
        std::fs::create_dir_all(&folder).expect("a folder");
        let (f32_file, int8_file) = (
            folder.join("maia3-5m.safetensors"),
            folder.join("maia3-5m-int8.safetensors"),
        );
        // Neither file: the provisional engine.
        assert_eq!(engines_on(&card, None, true).maia_file(), None);
        assert!(!engines_on(&card, None, true).has_maia());
        // The f32 file only: quantized while read, by default and by either name.
        std::fs::write(&f32_file, b"f32").expect("written");
        let quantized = MaiaWeights {
            path: f32_file.clone(),
            quantize: true,
        };
        for choice in [None, Some("maia3-5m"), Some("maia3-5m-int8")] {
            assert_eq!(
                engines_on(&card, choice, true).maia_file(),
                Some(quantized.clone()),
                "{choice:?}"
            );
        }
        // The int8 file too: read as it is.
        std::fs::write(&int8_file, b"int8").expect("written");
        for choice in [None, Some("maia3-5m"), Some("maia3-5m-int8")] {
            assert_eq!(
                engines_on(&card, choice, true).maia_file(),
                Some(MaiaWeights::file(int8_file.clone())),
                "{choice:?}"
            );
        }
        // A file named, and the simulator's default.
        let named = f32_file.display().to_string();
        assert_eq!(
            engines_on(&card, Some(&named), true).maia_file(),
            Some(MaiaWeights::file(f32_file.clone()))
        );
        assert_eq!(
            engines_on(&card, None, false).maia_file(),
            Some(MaiaWeights::file(f32_file))
        );
        let _ = std::fs::remove_dir_all(card);
    }
}
