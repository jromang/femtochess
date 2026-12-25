//! What builds the engines: Maia from its weights, Gaia or a computer of the network in its
//! place, the vintage machines from their ROMs on the card, the provisional engine; their
//! opening books and the endgame tables.
//!
//! Maia and Gaia are the big engines (Maia some 21 MiB in f32, 6 in int8; Gaia some 16; a board's
//! PSRAM is 32): they are built on their own threads ([`Ready::Make`]), Gaia on a thread of its
//! own name ([`femtochess_platform::GAIA_THREAD`]) whose stack the board sizes for its
//! construction and its searches; the small ones by the caller ([`Ready::Built`]).

use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use femtochess_bounded::read_whole;
use femtochess_core::preferences::{self, Opponent};
use femtochess_core::session::SearchLimits;
use femtochess_engines::polyglot::{Book, SharedBook, WithBook};
use femtochess_engines::provisional::Provisional;
use femtochess_engines::worker::Make;
use femtochess_engines::{Engine, Limits, StopFlag};
use femtochess_maia3::{Int8, Maia3, Model};
use femtochess_platform::{ENGINE_THREAD, GAIA_THREAD, LocalNetwork, ReadSeek};
use femtochess_retro::{cartridge, machines, rom};
use femtochess_ui_model::VintageModule;
use log::{info, warn};

pub(crate) type Error = Box<dyn std::error::Error>;

/// The computers of the network, for Gaia's place: how to reach them, and who the board is to
/// them.
#[derive(Clone)]
pub(crate) struct Remote {
    pub network: Arc<dyn LocalNetwork>,
    pub board: femtochess_remote::client::Board,
}

/// Builds Maia from its weights at an Elo, with a seed; the stop asks it to give up reading.
pub(crate) type MakeMaia =
    Arc<dyn Fn(&MaiaWeights, u32, u64, &StopFlag) -> Result<Box<dyn Engine>, String> + Send + Sync>;

/// Maia's weights: a file (f32, or int8 as `femtochess-maia3 quantize` writes it), or an f32
/// file to quantize to int8 while it is read (`quantize`: an int8 Maia asked for, `maia3-5m-int8`,
/// whose own file is not there; #155).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MaiaWeights {
    pub path: PathBuf,
    pub quantize: bool,
}

impl MaiaWeights {
    fn file(path: PathBuf) -> MaiaWeights {
        MaiaWeights {
            path,
            quantize: false,
        }
    }
}
/// Builds Gaia from its network.
pub(crate) type MakeGaia = Arc<dyn Fn(&Path) -> Result<Box<dyn Engine>, String> + Send + Sync>;

/// What builds Maia and Gaia on their threads, and tells Gaia's network: the engines themselves
/// from the card's files; in the tests, stand-ins that count what is built and dropped.
#[derive(Clone)]
pub(crate) struct Makers {
    pub maia: MakeMaia,
    pub gaia: MakeGaia,
    /// Whether a file is a network Gaia can load.
    pub is_network: Arc<dyn Fn(&Path) -> bool + Send + Sync>,
}

impl Default for Makers {
    fn default() -> Makers {
        Makers {
            maia: Arc::new(|weights, elo, seed, stop| {
                read_maia(weights, elo, seed, stop).map(|maia| Box::new(maia) as Box<dyn Engine>)
            }),
            gaia: Arc::new(|path| {
                femtochess_gaia::Gaia::new(path)
                    .map(|gaia| Box::new(gaia) as Box<dyn Engine>)
                    .map_err(|e| e.to_string())
            }),
            is_network: Arc::new(femtochess_gaia::is_network),
        }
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
    /// The card's root in the file system.
    pub sd: PathBuf,
    /// A book file over the preferences (`--book` on the PC).
    pub book: Option<PathBuf>,
    pub seed: u64,
    /// The computer of the network whose engine plays in Gaia's place: its bridge's id and the
    /// board's token for it.
    pub computer: Option<(String, String)>,
    /// The local network, when the board has one.
    pub remote: Option<Remote>,
    pub makers: Makers,
}

/// An engine to start: built already, or to be built on its thread.
pub(crate) enum Ready {
    /// A small engine, built by the caller (a vintage machine, its ROM unpacked; the provisional
    /// engine).
    Built(Box<dyn Engine>),
    /// A big one, built on its thread (`thread`, its name for the board) once the engine before
    /// it is gone: Maia, its weights read there; Gaia, its per-thread data built on that
    /// thread's stack.
    Make { thread: &'static str, make: Make },
}

/// An engine ready to start: its Elo if it is Maia, its book if it takes one.
pub(crate) struct Plan {
    pub ready: Ready,
    pub elo: Option<u32>,
    pub book: Option<EngineBook>,
}

impl Engines {
    /// Gaia's place: the computer's engine while it answers, else Gaia on the card (`local`).
    /// `None` with neither.
    fn strong(
        computer: Option<&(String, String)>,
        remote: Option<&Remote>,
        local: Result<Box<dyn Engine>, String>,
    ) -> Result<Box<dyn Engine>, String> {
        match (computer, remote) {
            (Some((id, token)), Some(remote)) => {
                let connect = femtochess_remote::service::connector(
                    remote.network.clone(),
                    remote.board.clone(),
                    id.clone(),
                    token.clone(),
                );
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
        self.sd.join(femtochess_gaia::NETWORK)
    }

    /// Gaia can be built: its network is on the card, and is one (not another network's file,
    /// nor one cut short).
    pub(crate) fn has_gaia(&self) -> bool {
        (self.makers.is_network)(&self.gaia_network())
    }

    /// Gaia's place (its own, or a computer's in its place, Gaia then standing in when the
    /// computer does not answer), with the endgame tables, built on Gaia's thread; with the
    /// opening book in `book` when it plays.
    fn gaia(&self, book: Option<SharedBook<Box<dyn ReadSeek>>>) -> Ready {
        let network = self.gaia_network();
        let (computer, remote) = (self.computer.clone(), self.remote.clone());
        let (tables, seed, gaia) = (self.tables.clone(), self.seed, self.makers.gaia.clone());
        let make: Make = Box::new(move |_stop| {
            let engine = Engines::strong(computer.as_ref(), remote.as_ref(), gaia(&network))?;
            let engine: Box<dyn Engine> = match book {
                Some(book) => Box::new(WithBook::shared(engine, book, seed)),
                None => engine,
            };
            // In an ending of the tables, their move.
            Ok(match tables {
                Some(tables) => Box::new(femtochess_tablebase::WithTablebases::new(engine, tables)),
                None => engine,
            })
        });
        Ready::Make {
            thread: GAIA_THREAD,
            make,
        }
    }

    /// Gaia for the analysis and the hints, when it is not the opponent: as [`Engines::build`]'s
    /// strong opponent, without a book.
    pub(crate) fn analyst(&self) -> Ready {
        self.gaia(None)
    }

    /// The tutor's judge beside Maia where Gaia does not fit: the computer of the network alone,
    /// none without one (#90). Small: built by the caller.
    pub(crate) fn computer_judge(&self) -> Option<Ready> {
        let ((id, token), remote) = (self.computer.as_ref()?, self.remote.as_ref()?);
        let connect = femtochess_remote::service::connector(
            remote.network.clone(),
            remote.board.clone(),
            id.clone(),
            token.clone(),
        );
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
        let (maia, seed) = (self.makers.maia.clone(), self.seed);
        Some(Ready::Make {
            thread: ENGINE_THREAD,
            make: Box::new(move |stop| maia(&weights, elo, seed, stop)),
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
    pub(crate) fn build(
        &self,
        opponent: Opponent,
        vintage: &str,
        level: u8,
        module: &str,
        elo: u32,
    ) -> Plan {
        if opponent == Opponent::Vintage {
            let (mut engine, program): (Box<dyn Engine>, &str) = match vintage {
                "microchess" => (
                    Box::new(femtochess_retro::microchess::MicroChess::default()),
                    vintage,
                ),
                name => match machine_rom(&self.sd, name) {
                    Some(rom)
                        if let Some(engine) = vintage_engine(&self.sd, name, &rom, module) =>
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
                let n = usize::from(level.clamp(1, levels.len() as u8)) - 1;
                engine.set_option("Level", levels[n].option);
            }
            return Plan {
                ready: Ready::Built(engine),
                elo: None,
                book: None,
            };
        }
        // Gaia at full strength, its openings from the Polyglot book as the other engines'.
        if opponent == Opponent::Strong {
            let book = book_slot(self.book.as_deref());
            return Plan {
                ready: self.gaia(Some(book.slot.clone())),
                elo: None,
                book: Some(book),
            };
        }
        // Maia at its level, read on its thread; else the provisional engine with a book.
        if let Some(weights) = self.maia_file() {
            let (maia, seed) = (self.makers.maia.clone(), self.seed);
            return Plan {
                ready: Ready::Make {
                    thread: ENGINE_THREAD,
                    make: Box::new(move |stop| maia(&weights, elo, seed, stop)),
                },
                elo: Some(elo),
                book: None,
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
        let engine = WithBook::shared(Provisional::new(self.seed), book.slot.clone(), self.seed);
        Plan {
            ready: Ready::Built(Box::new(engine)),
            elo: None,
            book: Some(book),
        }
    }

    /// Converted Maia-3 weights named `name`: on the card, where the installer puts them
    /// (`engines/maia3/`), else in [`Engines::maia_dir`] when there is one.
    fn maia_weights(&self, name: &str) -> PathBuf {
        let file = format!("{name}.safetensors");
        let on_card = self.sd.join("engines/maia3").join(&file);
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

/// Maia-3 5M: the human-like opponent's network by default.
const DEFAULT_MAIA: &str = "maia3-5m";

/// The name of Maia's int8 network after its f32 one's: `maia3-5m-int8`.
pub(crate) const INT8_SUFFIX: &str = "-int8";

/// Maia from its weights, tensor by tensor; `stop` makes it give up between two reads (an
/// engine put away while it is still being read).
fn read_maia(weights: &MaiaWeights, elo: u32, seed: u64, stop: &StopFlag) -> Result<Maia3, String> {
    let path = &weights.path;
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if weights.quantize {
        info!(
            "Maia: no int8 file, so {} is quantized to int8 while it is read",
            path.display()
        );
    }
    let mut source = Stoppable {
        inner: std::io::BufReader::new(file),
        stop,
    };
    let model = if weights.quantize {
        Model::read_quantized(&mut source, Int8::ALL)
    } else {
        Model::read_from(&mut source)
    }
    .map_err(|e| format!("{}: {e}", path.display()))?;
    if model.int8().any() {
        info!("Maia's network in int8 ({})", model.int8().to_names());
    }
    let mut maia = Maia3::new(model, seed);
    maia.set_elo(elo);
    maia.set_opponent_elo(elo);
    Ok(maia)
}

/// A file read until its reader is told to stop.
struct Stoppable<'a, R> {
    inner: R,
    stop: &'a StopFlag,
}

impl<R: Read> Read for Stoppable<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.stop.is_stopped() {
            return Err(std::io::Error::other("given up"));
        }
        self.inner.read(buf)
    }
}

impl<R: Seek> Seek for Stoppable<'_, R> {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(to)
    }
}

/// The programs on ROMs, by their MAME set's name: the vintage programs but the first two.
pub(crate) fn rom_programs() -> &'static [&'static str] {
    &preferences::VINTAGE[2..]
}

/// A machine's program from its MAME set on the card (`engines/retro/rebel5.zip`…), its files
/// found by their CRC-32.
pub(crate) fn machine_rom(sd: &Path, set: &str) -> Option<Vec<u8>> {
    if !rom_programs().contains(&set) {
        return None;
    }
    card_set(sd, femtochess_retro::rom::archive_set(set))
}

/// The longest archive read into memory: a set is 2 MB at most, with its clones some more.
const LONGEST_SET: usize = 16 * 1024 * 1024;

/// A MAME set on the card (`engines/retro/<set>.zip`), its files one after the other.
pub(crate) fn card_set(sd: &Path, set: &str) -> Option<Vec<u8>> {
    let zip = std::fs::File::open(sd.join("engines/retro").join(format!("{set}.zip")))
        .map_err(femtochess_bounded::Error::from)
        .and_then(|file| read_whole(file, "an archive", LONGEST_SET));
    let zip = match zip {
        Ok(zip) => zip,
        Err(e) => {
            // Most sets are not on the card.
            if !e.is_missing() {
                warn!("engines/retro/{set}.zip: {e}");
            }
            return None;
        }
    };
    let rom =
        femtochess_retro::rom::load_set_with(&zip, set, femtochess_sdpack::hash::Sha256::digest);
    if rom.is_none() {
        warn!("engines/retro/{set}.zip: missing or invalid ROM");
    }
    rom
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
                && let Some(file) = rom::set_files(set).next()
            {
                modules.push(VintageModule {
                    host,
                    set,
                    // Leave room for the localized label on the 480 px display.
                    name: match set {
                        "hg440" => "HG 440",
                        "hg550" => "HG 550",
                        "kso" => "Kasparov KSO (1)",
                        "ksoa" => "Kasparov KSO (2)",
                        _ => file.name,
                    },
                    automatic: cartridge::selected(host, "auto") == Some(set),
                });
            }
        }
    }
    modules
}

/// Recheck at insertion in case the card changed after startup. A missing
/// cartridge still leaves the original machine playable.
fn vintage_engine(sd: &Path, host: &str, program: &[u8], choice: &str) -> Option<Box<dyn Engine>> {
    if let Some(set) = cartridge::selected(host, choice)
        && let Some(bytes) = card_set(sd, set)
        && let Some(engine) = cartridge::engine(host, program, set, &bytes)
    {
        info!("{host} with cartridge {set}");
        return Some(engine);
    }
    machines::engine(host, program)
}

/// The book the engine plays from, which the player can change between moves.
pub(crate) struct EngineBook {
    pub slot: SharedBook<Box<dyn ReadSeek>>,
    /// The file of `books/engine/` in the slot (none for a book file given over the
    /// preferences, or no book).
    pub loaded: Option<String>,
    /// A book file given over the preferences holds the slot until a book is chosen on the
    /// screen or on the board.
    pub fixed: bool,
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
    let fixed = file.and_then(|path| {
        open_book(
            std::fs::File::open(path)
                .map(|f| Box::new(std::io::BufReader::new(f)) as Box<dyn ReadSeek>),
            &path.display().to_string(),
        )
    });
    EngineBook {
        fixed: fixed.is_some(),
        slot: Arc::new(Mutex::new(fixed)),
        loaded: None,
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

    /// The vintage cartridges `card` offers to the machines `installed`.
    fn cartridges(card: &Path, installed: &[&str]) -> Vec<(&'static str, &'static str, bool)> {
        let offered = crate::rom_cache::Offered {
            programs: installed.iter().map(ToString::to_string).collect(),
            modules: ["hg170", "hg240"]
                .into_iter()
                .filter(|set| card_set(card, set).is_some())
                .collect(),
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
        let found = crate::rom_cache::vintages(&card, None, true, |_, _| {});
        assert!(found.programs.contains(&"mm1".to_string()));
        assert!(found.modules.contains("hg170"));

        // The cartridge changes the machine's reply; once gone, the machine plays without it.
        let engines = engines_on(&card, None, false);
        let start = Chess::default();
        let mut pos = start.clone();
        let e4 = "e2e4".parse::<UciMove>().expect("e4");
        pos.play_unchecked(e4.to_move(&start).expect("legal"));
        let history = [start, pos.clone()];
        let reply = |choice| {
            let plan = engines.build(Opponent::Vintage, "mm1", 1, choice, 1500);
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
            sd: card.to_path_buf(),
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
