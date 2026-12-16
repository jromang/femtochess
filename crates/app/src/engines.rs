//! What builds the engines: Maia from its weights, Gaia or a computer of the network in its
//! place, the vintage machines from their ROMs on the card, the provisional engine; their
//! opening books and the endgame tables.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use femtochess_core::preferences::{self, Opponent};
use femtochess_core::session::SearchLimits;
use femtochess_engines::polyglot::{Book, SharedBook, WithBook};
use femtochess_engines::provisional::Provisional;
use femtochess_engines::{Engine, Limits};
use femtochess_maia3::{Maia3, Model};
use femtochess_platform::{LocalNetwork, ReadSeek};
use femtochess_retro::mephisto::{Level as MephistoLevel, Mephisto, Model as Machine};
use log::{info, warn};

pub(crate) type Error = Box<dyn std::error::Error>;

/// The computers of the network, for Gaia's place: how to reach them, and who the board is to
/// them.
pub(crate) struct Remote {
    pub network: Arc<dyn LocalNetwork>,
    pub board: femtochess_remote::client::Board,
}

/// What builds the engine for an opponent.
pub(crate) struct Engines {
    /// The engine asked for (`--engine` on the PC): Maia's weights by name or file, or the
    /// provisional engine.
    pub choice: Option<String>,
    /// Where else Maia's weights may be, after the card.
    pub maia_dir: Option<PathBuf>,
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
}

/// An engine ready to play: its Elo if it is Maia, its book if it takes one.
pub(crate) struct Built {
    pub engine: Box<dyn Engine>,
    pub elo: Option<u32>,
    pub book: Option<EngineBook>,
}

impl Engines {
    /// Gaia's place: the computer's engine while it answers, else Gaia on the card (`local`).
    /// `None` with neither.
    pub fn strong(
        &self,
        local: Result<femtochess_gaia::Gaia, String>,
    ) -> Result<Box<dyn Engine>, String> {
        let local = local.map(|g| Box::new(g) as Box<dyn Engine>);
        match (&self.computer, &self.remote) {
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
    pub fn gaia_network(&self) -> PathBuf {
        self.sd.join(femtochess_gaia::NETWORK)
    }

    /// Gaia can be built: its network is on the card, and is one (not another network's file,
    /// nor one cut short).
    pub fn has_gaia(&self) -> bool {
        femtochess_gaia::is_network(&self.gaia_network())
    }

    /// The vintage opponent is one of the historical programs, as they were (their own book, or
    /// none); the human-like one Maia (its own
    /// openings), or the provisional engine with a book when Maia's weights are missing.
    pub fn build(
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
                        warn!("{name}: no machine plays this set, Turochamp plays");
                        (
                            Box::new(femtochess_retro::turochamp::Turochamp::default()),
                            "turochamp",
                        )
                    }
                    None => {
                        if name != "turochamp" {
                            warn!("engines/retro/{name}.zip: no ROM on the card, Turochamp plays");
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
            let gaia = self.strong(femtochess_gaia::Gaia::new(&self.gaia_network()))?;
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
        let (engine, elo) = self.make_engine(elo)?;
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

    /// The engine asked for; by default Maia-3 5M when its weights are there, else the
    /// provisional one.
    fn make_engine(&self, elo: u32) -> Result<(Box<dyn Engine>, Option<u32>), Error> {
        let seed = self.seed;
        let path = match self.choice.as_deref() {
            Some("provisional") => return Ok((Box::new(Provisional::new(seed)), None)),
            Some(file) if file.ends_with(".safetensors") => PathBuf::from(file),
            Some(name) => self.maia_weights(name),
            None => {
                let default = self.maia_weights("maia3-5m");
                if !default.exists() {
                    warn!(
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
    card_set(sd, set)
}

/// A MAME set on the card (`engines/retro/<set>.zip`), its files one after the other.
fn card_set(sd: &Path, set: &str) -> Option<Vec<u8>> {
    let zip = std::fs::read(sd.join("engines/retro").join(format!("{set}.zip"))).ok()?;
    let rom = femtochess_retro::rom::load_set(&zip, set);
    if rom.is_none() {
        warn!("engines/retro/{set}.zip: not MAME's set (a file is missing)");
    }
    rom
}

/// MM IV with its HG 440 opening library module, MM V with its HG 550, if on the card
/// (`engines/retro/hg440.zip`, `hg550.zip`).
fn with_module(machine: Mephisto, model: Machine, sd: &Path) -> Mephisto {
    let Some(set) = model.module() else {
        return machine;
    };
    if !sd.join("engines/retro").join(format!("{set}.zip")).exists() {
        return machine;
    }
    match card_set(sd, set) {
        Some(module) => {
            info!("{} with its {set} opening library", model.name());
            machine.with_module(&module)
        }
        None => machine,
    }
}

/// The historical programs this card offers: Turochamp, MicroChess, and the machines whose
/// ROMs are there.
pub(crate) fn vintages(sd: &Path) -> Vec<String> {
    let mut names = vec!["turochamp".to_string(), "microchess".to_string()];
    for &set in rom_programs() {
        if machine_rom(sd, set).is_some() {
            names.push(set.to_string());
        }
    }
    names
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

/// The engine with its opening book: `file`, else the preferences' (applied later).
fn with_book(
    engine: Box<dyn Engine>,
    file: Option<&Path>,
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
