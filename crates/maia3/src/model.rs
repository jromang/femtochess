//! The Chessformer network: its weights, loaded from their file. The forward pass is in
//! `forward.rs`.
//!
//! In f32, the reference checked against PyTorch by the golden tests and the default; or with
//! int8 weights and products ([`Int8`], #155), the arithmetic of the ESP32-P4's PIE
//! ([`femtochess_nn::int8`]), its normalisations, activations, softmax and residuals in f32.

use std::collections::HashMap;
use std::fmt;
use std::io::{Read, Seek};

use crate::config::INT8_KEY;
pub use crate::config::{Config, Int8};
pub use crate::forward::Workspace;
use crate::layers::{Block, Gab, Layer, Norm, Token};
use crate::layout::{BlockAt, Layout};
pub use crate::safetensors::LoadError;
use crate::safetensors::Reader;
#[cfg(feature = "builder")]
pub use crate::safetensors::Tensor;

/// Maia-3 weights.
pub struct Model {
    pub(crate) cfg: Config,
    pub(crate) int8: Int8,
    /// The architecture's metadata, as read, to write it again in an int8 file.
    #[cfg(feature = "builder")]
    pub(crate) metadata: HashMap<String, String>,
    pub(crate) elo_low: Vec<f32>,
    pub(crate) elo_high: Vec<f32>,
    pub(crate) token: Token,
    /// The attention-bias matrix shared by all blocks, as a layer from the generated values
    /// to the 64 × 64 square pairs.
    pub(crate) gab_shared: Layer,
    pub(crate) blocks: Vec<Block>,
    pub(crate) final_norm: Norm,
    pub(crate) last_norm: Norm,
    pub(crate) value_hid: Layer,
    pub(crate) value: Layer,
    pub(crate) sq_from: Layer,
    pub(crate) sq_to: Layer,
    pub(crate) promo: Vec<f32>,
}

impl fmt::Debug for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Model")
            .field("cfg", &self.cfg)
            .field("int8", &self.int8)
            .finish_non_exhaustive()
    }
}

impl Model {
    /// Loads weights written by `tools/maia3/convert.py` (f32), or an int8 file written by
    /// `Model::write_safetensors` (the `builder` feature).
    pub fn from_safetensors(bytes: &[u8]) -> Result<Model, LoadError> {
        Model::read_from(&mut std::io::Cursor::new(bytes))
    }

    /// Loads weights from a file or any seekable stream, one tensor at a time: the peak memory
    /// is the weights plus the largest tensor, not twice the file. An f32 file gives the f32
    /// network; an int8 file the int8 one.
    pub fn read_from<R: Read + Seek>(source: &mut R) -> Result<Model, LoadError> {
        Model::load(source, None)
    }

    /// Loads an f32 file with the parts `int8` asks for quantized while reading, tensor by
    /// tensor (the same network as the int8 file written of it).
    pub fn read_quantized<R: Read + Seek>(source: &mut R, int8: Int8) -> Result<Model, LoadError> {
        Model::load(source, Some(int8))
    }

    fn load<R: Read + Seek>(source: &mut R, quantize: Option<Int8>) -> Result<Model, LoadError> {
        let (mut r, metadata) = Reader::open(source)?;
        let metadata: HashMap<String, String> = metadata
            .into_iter()
            .filter_map(|(k, v)| v.as_str().map(|v| (k, v.to_string())))
            .collect();
        let cfg = Config::from_metadata(&metadata)?;
        let int8 = match (metadata.get(INT8_KEY), quantize) {
            (Some(names), _) => Int8::from_names(names)
                .ok_or_else(|| LoadError::Format(format!("unknown int8 parts `{names}`")))?,
            (None, Some(int8)) => int8,
            (None, None) => Int8::NONE,
        };
        let at = Layout::of(&cfg, int8);
        Ok(Model {
            blocks: at
                .blocks
                .iter()
                .map(|at| Block::read(&mut r, at))
                .collect::<Result<_, _>>()?,
            elo_low: r.floats(&at.elo_low)?,
            elo_high: r.floats(&at.elo_high)?,
            token: r.token(&at.token)?,
            gab_shared: r.layer(&at.gab_shared)?,
            final_norm: r.norm(&at.final_norm)?,
            last_norm: r.norm(&at.last_norm)?,
            value_hid: r.layer(&at.value_hid)?,
            value: r.layer(&at.value)?,
            sq_from: r.layer(&at.sq_from)?,
            sq_to: r.layer(&at.sq_to)?,
            promo: r.floats(&at.promo)?,
            int8,
            #[cfg(feature = "builder")]
            metadata,
            cfg,
        })
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// The parts computed in int8 ([`Int8::NONE`] for the f32 network).
    pub fn int8(&self) -> Int8 {
        self.int8
    }

    /// Bytes taken by the weights (packed layers padded to whole panels).
    pub fn weight_bytes(&self) -> usize {
        self.weight_bytes_with_panel(femtochess_nn::PANEL)
    }

    /// Bytes the weights would take in panels of `panel` outputs: the board's are 6 wide
    /// ([`femtochess_nn::PANEL`] on its target). Int8 layers have their own panels (16).
    pub fn weight_bytes_with_panel(&self, panel: usize) -> usize {
        let token = match &self.token {
            Token::F32(layer) => layer.bytes_with_panel(panel),
            Token::I8 { planes, elo } => planes.bytes() + elo.bytes(),
        };
        let layers = [
            &self.gab_shared,
            &self.value_hid,
            &self.value,
            &self.sq_from,
            &self.sq_to,
        ];
        let floats = [&self.elo_low, &self.elo_high, &self.promo];
        self.blocks.iter().map(|b| b.bytes(panel)).sum::<usize>()
            + token
            + layers.iter().map(|l| l.bytes(panel)).sum::<usize>()
            + floats
                .iter()
                .map(|v| size_of_val(v.as_slice()))
                .sum::<usize>()
            + self.final_norm.bytes()
            + self.last_norm.bytes()
    }
}

impl Block {
    fn read<R: Read + Seek>(r: &mut Reader<R>, at: &BlockAt) -> Result<Block, LoadError> {
        let [q, k, v] = r.stacked(&at.qkv)?;
        Ok(Block {
            q,
            k,
            v,
            out_proj: r.layer(&at.out_proj)?,
            gab: Gab {
                per_square: at.per_square.as_ref().map(|at| r.layer(at)).transpose()?,
                sm2: r.layer(&at.sm2)?,
                ln1: r.norm(&at.ln1)?,
                sm3: r.layer(&at.sm3)?,
                ln2: r.norm(&at.ln2)?,
            },
            lin1: r.layer(&at.lin1)?,
            lin2: r.layer(&at.lin2)?,
            norm1: r.norm(&at.norm1)?,
            norm2: r.norm(&at.norm2)?,
        })
    }

    fn bytes(&self, panel: usize) -> usize {
        let gab = &self.gab;
        let layers = [
            &self.q,
            &self.k,
            &self.v,
            &self.out_proj,
            &self.lin1,
            &self.lin2,
            &gab.sm2,
            &gab.sm3,
        ];
        let norms = [&self.norm1, &self.norm2, &gab.ln1, &gab.ln2];
        let layers = layers.into_iter().chain(&gab.per_square);
        layers.map(|l| l.bytes(panel)).sum::<usize>()
            + norms.iter().map(|n| n.bytes()).sum::<usize>()
    }
}
