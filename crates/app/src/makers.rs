//! What builds the big engines, Maia and Gaia, from the card's files.

use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use femtochess_engines::worker::{BuildError, Make};
use femtochess_engines::{Engine, StopFlag};
use femtochess_gaia::{Gaia, GaiaError};
use femtochess_maia3::{Int8, LoadError, Maia3, Model};
use femtochess_platform::{EngineLoad, EngineMemory, GaiaNetwork, Shortage};
use log::{info, warn};

/// Why the card's files gave no Maia or no Gaia.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EngineBuildError {
    #[error("insufficient memory for {load:?}: {space:?}")]
    Memory { load: EngineLoad, space: Shortage },
    #[error("{}: {source}", path.display())]
    Maia { path: PathBuf, source: LoadError },
    #[error(transparent)]
    Gaia(#[from] GaiaError),
}

/// What reads Maia from its weights, at an Elo, with a seed: called as the application asks for a
/// Maia, it returns what the engine's thread runs.
pub type MakeMaia = Arc<dyn Fn(MaiaWeights, u32, u64) -> Make + Send + Sync>;

/// Maia's weights: a file (f32, or int8 as `femtochess-maia3 quantize` writes it), or an f32
/// file to quantize to int8 while it is read (`quantize`: an int8 Maia asked for, `maia3-5m-int8`,
/// whose own file is not there; #155).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaiaWeights {
    pub path: PathBuf,
    pub quantize: bool,
}

impl MaiaWeights {
    pub(crate) fn file(path: PathBuf) -> MaiaWeights {
        MaiaWeights {
            path,
            quantize: false,
        }
    }
}

/// The same for Gaia, from its network.
pub type MakeGaia = Arc<dyn Fn(PathBuf) -> Make + Send + Sync>;

/// What builds Maia and Gaia on their threads, and tells Gaia's network: the engines themselves
/// from the card's files, unless the host has others in their place.
#[derive(Clone)]
pub struct Makers {
    pub maia: MakeMaia,
    pub gaia: MakeGaia,
    /// Whether a file is a network Gaia can load.
    pub is_network: Arc<dyn Fn(&Path) -> bool + Send + Sync>,
}

/// The two workers must not both count the same free space. Only the workers
/// take this lock, from the heap measurement through construction.
struct Admission<M> {
    heap: M,
    gaia: Mutex<GaiaNetwork>,
}

impl<M: EngineMemory + 'static> Admission<M> {
    fn guard(self: &Arc<Self>, request: EngineLoad, build: Make) -> Make {
        let admission = self.clone();
        Box::new(move |stop| {
            let mut gaia = admission.gaia.lock().map_err(|_| BuildError::Ended)?;
            if stop.is_stopped() {
                return Err(BuildError::GivenUp);
            }
            let load = match request {
                EngineLoad::Gaia(_) => EngineLoad::Gaia(*gaia),
                maia => maia,
            };
            admission
                .heap
                .admit(load)
                .map_err(|space| BuildError::engine(EngineBuildError::Memory { load, space }))?;
            let engine = build(stop)?;
            if matches!(load, EngineLoad::Gaia(_)) {
                *gaia = GaiaNetwork::Resident;
            }
            Ok(engine)
        })
    }
}

impl Makers {
    /// Guard both opponent and tutor builds on a board that runs Maia in int8.
    #[must_use]
    pub fn with_memory(self, heap: impl EngineMemory + 'static) -> Self {
        let gate = Arc::new(Admission {
            heap,
            gaia: Mutex::new(GaiaNetwork::Cold),
        });
        let other = gate.clone();
        Self {
            maia: Arc::new(move |weights, elo, seed| {
                let load = if weights.quantize {
                    EngineLoad::QuantiseMaia
                } else {
                    EngineLoad::MaiaInt8
                };
                gate.guard(load, (self.maia)(weights, elo, seed))
            }),
            gaia: Arc::new(move |path| {
                other.guard(EngineLoad::Gaia(GaiaNetwork::Cold), (self.gaia)(path))
            }),
            is_network: self.is_network,
        }
    }
}

impl std::fmt::Debug for Makers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Makers").finish_non_exhaustive()
    }
}

impl Default for Makers {
    fn default() -> Makers {
        Makers {
            maia: Arc::new(|weights, elo, seed| {
                Box::new(move |stop| {
                    let maia = read_maia(&weights, elo, seed, stop).map_err(|e| {
                        if stop.is_stopped() {
                            BuildError::GivenUp
                        } else {
                            BuildError::engine(e)
                        }
                    })?;
                    Ok(Box::new(maia) as Box<dyn Engine>)
                })
            }),
            gaia: Arc::new(|network| {
                Box::new(move |_stop| {
                    let gaia = Gaia::new(&network)
                        .map_err(|e| BuildError::engine(EngineBuildError::from(e)))?;
                    Ok(Box::new(gaia) as Box<dyn Engine>)
                })
            }),
            is_network: Arc::new(|path| match femtochess_storage::open(path) {
                Ok(file) => femtochess_gaia::is_network(file),
                Err(e) => {
                    // Most cards have none.
                    if e.kind() != std::io::ErrorKind::NotFound {
                        warn!("Gaia's network: {}: {e}", path.display());
                    }
                    false
                }
            }),
        }
    }
}

/// Maia from its weights, tensor by tensor; `stop` makes it give up between two reads (an
/// engine put away while it is still being read).
fn read_maia(
    weights: &MaiaWeights,
    elo: u32,
    seed: u64,
    stop: &StopFlag,
) -> Result<Maia3, EngineBuildError> {
    let path = &weights.path;
    let unread = |source: LoadError| EngineBuildError::Maia {
        path: path.clone(),
        source,
    };
    let file = femtochess_storage::open(path).map_err(|e| unread(LoadError::Read(e.into())))?;
    if weights.quantize {
        info!(
            "Maia: no int8 file, so {} is quantized to int8 while it is read",
            path.display()
        );
    }
    let mut source = Stoppable { inner: file, stop };
    let model = if weights.quantize {
        Model::read_quantized(&mut source, Int8::ALL)
    } else {
        Model::read_from(&mut source)
    }
    .map_err(unread)?;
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
