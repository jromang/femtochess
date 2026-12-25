//! The Chessformer network: weights and forward pass.
//!
//! In f32, the reference checked against PyTorch by the golden tests and the default; or with
//! int8 weights and products ([`Int8`], #155), the arithmetic of the ESP32-P4's PIE
//! ([`femtochess_nn::int8`]), its normalisations, activations, softmax and residuals in f32.

use std::collections::HashMap;
use std::fmt;

use femtochess_nn::int8::{self as q8, Activations, AttentionScratch, PackedI8, Sums};
use femtochess_nn::{self as nn, Packed};
use std::io::{Read, Seek, SeekFrom, Write};

use crate::encode::{PLANES, POLICY, SQUARES};

/// Epsilon of PyTorch's `LayerNorm`.
const LN_EPS: f32 = 1e-5;
/// Epsilon of PyTorch's `RMSNorm(eps=None)` in float32.
const RMS_EPS: f32 = f32::EPSILON;
/// Largest safetensors header accepted.
const MAX_HEADER: u64 = 1 << 20;
/// Elo is interpolated between two embeddings over this range.
const ELO_RANGE: f32 = 5000.0;
/// The metadata key of an int8 weights file: its [`Int8`] parts.
const INT8_KEY: &str = "int8";

/// Architecture, read from the weights file's metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Positions of history in the input.
    pub history: usize,
    /// Size of each Elo embedding.
    pub dim_emb: usize,
    /// Width of a square token.
    pub dim: usize,
    /// Width of the policy and value heads.
    pub head_dim: usize,
    pub blocks: usize,
    pub heads: usize,
    /// Hidden width of the feed-forward layers.
    pub mlp: usize,
    /// Attention-bias generator: values per head.
    pub gab_gen: usize,
    /// Attention-bias generator: values per square (0: use the mean of the squares).
    pub gab_per_square: usize,
    /// Attention-bias generator: hidden width.
    pub gab_inter: usize,
    /// RMSNorm (true) or LayerNorm (false) in the blocks.
    pub rms_norm: bool,
}

impl Config {
    /// Input width per square: history planes and two Elo embeddings.
    pub fn input_dim(&self) -> usize {
        PLANES * self.history + 2 * self.dim_emb
    }

    fn from_metadata(meta: &HashMap<String, String>) -> Result<Config, LoadError> {
        let get = |key: &str| {
            meta.get(key)
                .ok_or_else(|| LoadError::Format(format!("metadata `{key}` missing")))
        };
        let num = |key: &str| -> Result<usize, LoadError> {
            get(key)?
                .parse()
                .map_err(|_| LoadError::Format(format!("metadata `{key}` is not a number")))
        };
        if get("format")? != "femtochess-maia3" {
            return Err(LoadError::Format("not a FemtoChess Maia-3 file".into()));
        }
        if get("include_time_info")? != "false" || get("activation")? != "gelu" {
            return Err(LoadError::Format("unsupported architecture options".into()));
        }
        let dim = num("dim_vit")?;
        let ratio: f32 = get("mlp_ratio")?
            .parse()
            .map_err(|_| LoadError::Format("bad mlp_ratio".into()))?;
        Ok(Config {
            history: num("history")?,
            dim_emb: num("dim_emb")?,
            dim,
            head_dim: num("head_hid_dim")?,
            blocks: num("num_blocks")?,
            heads: num("num_heads")?,
            mlp: (dim as f32 * ratio) as usize,
            gab_gen: num("gab_gen_size")?,
            gab_per_square: num("gab_per_square_dim")?,
            gab_inter: num("gab_intermediate_dim")?,
            rms_norm: get("use_rms_norm")? == "true",
        })
    }
}

/// Which parts of the network compute in int8 ([`femtochess_nn::int8`]): the blocks' six
/// products (query, key, value, the attention's output, the two feed-forward layers) always,
/// these as chosen. All false: the f32 network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Int8 {
    /// The blocks' six products.
    pub blocks: bool,
    /// The token projection: the squares' planes (int8 rows of 0 and 127) and the two Elo
    /// embeddings (one row for every square, with the bias) as two products.
    pub token: bool,
    /// The attention-bias generator's layers and the shared bias matrix.
    pub gab: bool,
    /// The attention's two products: the scores and the values ([`q8::attention`]).
    pub attention: bool,
    /// The policy head's two projections (origin and destination squares).
    pub policy: bool,
    /// The policy head's origin–destination products.
    pub policy_products: bool,
    /// The value head's two layers.
    pub value: bool,
}

impl Int8 {
    /// The f32 network.
    pub const NONE: Int8 = Int8 {
        blocks: false,
        token: false,
        gab: false,
        attention: false,
        policy: false,
        policy_products: false,
        value: false,
    };

    /// Every part in int8.
    pub const ALL: Int8 = Int8 {
        blocks: true,
        token: true,
        gab: true,
        attention: true,
        policy: true,
        policy_products: true,
        value: true,
    };

    /// Whether any part is in int8.
    pub fn any(&self) -> bool {
        *self != Int8::NONE
    }

    fn parts(&self) -> [(&'static str, bool); 7] {
        [
            ("blocks", self.blocks),
            ("token", self.token),
            ("gab", self.gab),
            ("attention", self.attention),
            ("policy", self.policy),
            ("policy-products", self.policy_products),
            ("value", self.value),
        ]
    }

    /// The parts in int8, comma-separated (a weights file's metadata).
    pub fn to_names(&self) -> String {
        self.parts()
            .iter()
            .filter(|(_, on)| *on)
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
            .join(",")
    }

    /// The parts named (comma-separated), `None` if a name is unknown.
    pub fn from_names(names: &str) -> Option<Int8> {
        let mut int8 = Int8::NONE;
        for name in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            let part = match name {
                "blocks" => &mut int8.blocks,
                "token" => &mut int8.token,
                "gab" => &mut int8.gab,
                "attention" => &mut int8.attention,
                "policy" => &mut int8.policy,
                "policy-products" => &mut int8.policy_products,
                "value" => &mut int8.value,
                _ => return None,
            };
            *part = true;
        }
        Some(int8)
    }
}

/// Why weights could not be loaded.
#[derive(Debug)]
pub enum LoadError {
    Io(std::io::Error),
    Format(String),
    Missing(String),
    Shape {
        name: String,
        expected: Vec<usize>,
        found: Vec<usize>,
    },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(e) => write!(f, "Maia-3 weights: {e}"),
            LoadError::Format(why) => write!(f, "Maia-3 weights: {why}"),
            LoadError::Missing(name) => write!(f, "Maia-3 weights: tensor `{name}` missing"),
            LoadError::Shape {
                name,
                expected,
                found,
            } => {
                write!(
                    f,
                    "Maia-3 weights: `{name}` is {found:?}, expected {expected:?}"
                )
            }
        }
    }
}

impl std::error::Error for LoadError {}

impl From<std::io::Error> for LoadError {
    fn from(e: std::io::Error) -> LoadError {
        LoadError::Io(e)
    }
}

/// A fully connected layer: f32 weights in panels (the 4×6 kernel's), or int8 for the PIE.
#[derive(Debug)]
enum Layer {
    F32(Packed),
    I8(PackedI8),
}

impl Layer {
    /// `y = x · wᵀ + b`; an int8 layer quantizes `x` (each row with its scale) into `q` first.
    fn apply(&self, x: &[f32], y: &mut [f32], q: &mut Quantized) {
        match self {
            Layer::F32(layer) => layer.apply(x, y),
            Layer::I8(layer) => {
                let k = layer.inputs();
                q.x.quantize(x, x.len() / k, k, k, 0);
                layer.apply(&q.x, y, &mut q.sums);
            }
        }
    }

    /// As [`Layer::apply`] on the input the last call quantized: `x` again.
    fn apply_again(&self, x: &[f32], y: &mut [f32], q: &mut Quantized) {
        match self {
            Layer::F32(layer) => layer.apply(x, y),
            Layer::I8(layer) => layer.apply(&q.x, y, &mut q.sums),
        }
    }

    fn bytes_with_panel(&self, panel: usize) -> usize {
        match self {
            Layer::F32(layer) => layer.bytes_with_panel(panel),
            Layer::I8(layer) => layer.bytes(),
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Layer::F32(layer) => layer.bytes(),
            Layer::I8(layer) => layer.bytes(),
        }
    }

    /// Its weights as a weights file holds them, under `prefix` (`prefix.weight`, its scales
    /// `prefix.weight_scale` if int8, `prefix.bias`).
    fn tensors(&self, prefix: &str, out: &mut Vec<(String, Tensor)>) {
        let bias = match self {
            Layer::F32(layer) => {
                let (o, k) = (layer.out(), layer.inputs());
                let w = (0..o * k).map(|i| layer.weight(i / k, i % k)).collect();
                out.push((format!("{prefix}.weight"), Tensor::F32(vec![o, k], w)));
                layer.bias()
            }
            Layer::I8(layer) => {
                int8_tensors(layer, &format!("{prefix}.weight"), out);
                layer.bias()
            }
        };
        if let Some(b) = bias {
            out.push((
                format!("{prefix}.bias"),
                Tensor::F32(vec![b.len()], b.to_vec()),
            ));
        }
    }
}

/// An int8 layer's weights and scales, as `name` (`I8`) and `name_scale` (`F32`).
fn int8_tensors(layer: &PackedI8, name: &str, out: &mut Vec<(String, Tensor)>) {
    let (o, k) = (layer.out(), layer.inputs());
    let w = (0..o * k).map(|i| layer.weight(i / k, i % k)).collect();
    out.push((name.to_string(), Tensor::I8(vec![o, k], w)));
    out.push((
        format!("{name}_scale"),
        Tensor::F32(vec![o], layer.scales().to_vec()),
    ));
}

/// The token projection.
#[derive(Debug)]
enum Token {
    /// One product over the squares' planes and the two Elo embeddings, as PyTorch's.
    F32(Packed),
    /// In int8, two products: the squares' planes (`planes`, rows of 0 and 1), and the two Elo
    /// embeddings with the bias (`elo`, the same row for every square: computed once, 1.6 M
    /// multiply-adds in all instead of 5.8 M). A row with both would share one scale: the planes'
    /// 1 would leave the embeddings (about 0.2) some 25 steps of int8, one for some 100 Elo
    /// (measured on the golden positions: three times the divergence from PyTorch).
    I8 { planes: PackedI8, elo: PackedI8 },
}

/// A block's normalisation: RMSNorm (weight) or LayerNorm (weight, bias).
#[derive(Debug)]
struct Norm {
    weight: Vec<f32>,
    bias: Option<Vec<f32>>,
}

impl Norm {
    fn apply(&self, x: &mut [f32]) {
        match &self.bias {
            None => nn::rms_norm(x, &self.weight, RMS_EPS),
            Some(bias) => nn::layer_norm(x, &self.weight, bias, LN_EPS),
        }
    }
}

/// The attention-bias generator of one block.
#[derive(Debug)]
struct Gab {
    per_square: Option<Layer>,
    sm2: Layer,
    ln1_w: Vec<f32>,
    ln1_b: Vec<f32>,
    sm3: Layer,
    ln2_w: Vec<f32>,
    ln2_b: Vec<f32>,
}

#[derive(Debug)]
struct Block {
    q: Layer,
    k: Layer,
    v: Layer,
    out_proj: Layer,
    gab: Gab,
    lin1: Layer,
    lin2: Layer,
    norm1: Norm,
    norm2: Norm,
}

/// Maia-3 weights.
pub struct Model {
    cfg: Config,
    int8: Int8,
    /// The architecture's metadata, as read (written again in an int8 file).
    metadata: HashMap<String, String>,
    elo_low: Vec<f32>,
    elo_high: Vec<f32>,
    token: Token,
    /// The attention-bias matrix shared by all blocks, as a layer from the generated values
    /// to the 64 × 64 square pairs.
    gab_shared: Layer,
    blocks: Vec<Block>,
    final_w: Vec<f32>,
    final_b: Vec<f32>,
    last_w: Vec<f32>,
    last_b: Vec<f32>,
    value_hid: Layer,
    value: Layer,
    sq_from: Layer,
    sq_to: Layer,
    promo: Vec<f32>,
}

/// A tensor of a weights file.
#[derive(Clone, Debug, PartialEq)]
pub enum Tensor {
    F32(Vec<usize>, Vec<f32>),
    I8(Vec<usize>, Vec<i8>),
}

impl Tensor {
    fn dtype(&self) -> &'static str {
        match self {
            Tensor::F32(..) => "F32",
            Tensor::I8(..) => "I8",
        }
    }

    fn shape(&self) -> &[usize] {
        match self {
            Tensor::F32(shape, _) | Tensor::I8(shape, _) => shape,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        match self {
            Tensor::F32(_, v) => v.iter().flat_map(|x| x.to_le_bytes()).collect(),
            Tensor::I8(_, v) => v.iter().map(|&x| x as u8).collect(),
        }
    }
}

/// Reads tensors one by one from a safetensors stream, so that loading never holds more than
/// the weights plus one tensor's bytes (the board has 32 MB of PSRAM).
struct Reader<'r, R> {
    source: &'r mut R,
    header: serde_json::Map<String, serde_json::Value>,
    data_start: u64,
    bytes: Vec<u8>,
}

impl<R: Read + Seek> Reader<'_, R> {
    fn get(&mut self, name: &str, shape: &[usize]) -> Result<Vec<f32>, LoadError> {
        self.read(name, shape)?;
        Ok(self.floats())
    }

    fn floats(&self) -> Vec<f32> {
        self.bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect()
    }

    /// The f32 at `i` in the last tensor read.
    fn float(&self, i: usize) -> f32 {
        f32::from_le_bytes(self.bytes.as_chunks::<4>().0[i])
    }

    /// The type of a tensor (`F32`, `I8`).
    fn dtype(&self, name: &str) -> Result<&str, LoadError> {
        self.header
            .get(name)
            .and_then(|info| info["dtype"].as_str())
            .ok_or_else(|| LoadError::Missing(name.to_string()))
    }

    /// Reads a float32 tensor's bytes into `self.bytes`, after checking its type and shape.
    fn read(&mut self, name: &str, shape: &[usize]) -> Result<(), LoadError> {
        self.read_typed(name, shape, "F32", 4)
    }

    /// Reads a tensor's bytes into `self.bytes`, after checking its type and shape.
    fn read_typed(
        &mut self,
        name: &str,
        shape: &[usize],
        dtype: &str,
        size: usize,
    ) -> Result<(), LoadError> {
        let info = self
            .header
            .get(name)
            .ok_or_else(|| LoadError::Missing(name.to_string()))?;
        if info["dtype"] != dtype {
            return Err(LoadError::Format(format!("`{name}` is not {dtype}")));
        }
        let found: Vec<usize> = info["shape"]
            .as_array()
            .map(|dims| {
                dims.iter()
                    .filter_map(|d| d.as_u64().map(|d| d as usize))
                    .collect()
            })
            .unwrap_or_default();
        if found != shape {
            return Err(LoadError::Shape {
                name: name.into(),
                expected: shape.into(),
                found,
            });
        }
        let offsets = info["data_offsets"].as_array();
        let (Some(begin), Some(end)) = (
            offsets
                .and_then(|o| o.first())
                .and_then(serde_json::Value::as_u64),
            offsets
                .and_then(|o| o.get(1))
                .and_then(serde_json::Value::as_u64),
        ) else {
            return Err(LoadError::Format(format!("`{name}` has no offsets")));
        };
        let len = usize::try_from(end.saturating_sub(begin)).unwrap_or(usize::MAX);
        if len != shape.iter().product::<usize>() * size {
            return Err(LoadError::Format(format!("`{name}` has a wrong size")));
        }
        self.source.seek(SeekFrom::Start(self.data_start + begin))?;
        self.bytes.resize(len, 0);
        self.source.read_exact(&mut self.bytes)?;
        Ok(())
    }

    /// An int8 layer from a file: its weights `name` (int8, `out × inputs`) and their scales
    /// `name_scale`, the bias given.
    fn int8(
        &mut self,
        name: &str,
        out: usize,
        inputs: usize,
        bias: Option<Vec<f32>>,
    ) -> Result<PackedI8, LoadError> {
        let scales = self.get(&format!("{name}_scale"), &[out])?;
        self.read_typed(name, &[out, inputs], "I8", 1)?;
        let bytes = &self.bytes;
        Ok(PackedI8::from_quantized(
            out,
            inputs,
            |o, k| bytes[o * inputs + k] as i8,
            scales,
            bias,
        ))
    }

    /// A layer `prefix.weight` of `out × inputs`, with `prefix.bias` if `bias`: int8 when the
    /// file's is, quantized when `int8` asks for it, else f32 in panels.
    fn layer(
        &mut self,
        prefix: &str,
        out: usize,
        inputs: usize,
        bias: bool,
        int8: bool,
    ) -> Result<Layer, LoadError> {
        let b = if bias {
            Some(self.get(&format!("{prefix}.bias"), &[out])?)
        } else {
            None
        };
        let name = format!("{prefix}.weight");
        if self.dtype(&name)? == "I8" {
            return Ok(Layer::I8(self.int8(&name, out, inputs, b)?));
        }
        self.read(&name, &[out, inputs])?;
        Ok(if int8 {
            Layer::I8(PackedI8::quantize(out, inputs, b, |o, k| {
                self.float(o * inputs + k)
            }))
        } else {
            Layer::F32(Packed::from_le_bytes(&self.bytes, out, b))
        })
    }

    fn norm(&mut self, prefix: &str, dim: usize, rms: bool) -> Result<Norm, LoadError> {
        Ok(Norm {
            weight: self.get(&format!("{prefix}.weight"), &[dim])?,
            bias: if rms {
                None
            } else {
                Some(self.get(&format!("{prefix}.bias"), &[dim])?)
            },
        })
    }

    /// The query, key and value layers, from the attention's `in_proj_weight` (`3d × d`).
    fn qkv(&mut self, prefix: &str, d: usize, int8: bool) -> Result<[Layer; 3], LoadError> {
        let name = format!("{prefix}.in_proj_weight");
        if self.dtype(&name)? == "I8" {
            let scales = self.get(&format!("{name}_scale"), &[3 * d])?;
            self.read_typed(&name, &[3 * d, d], "I8", 1)?;
            let bytes = &self.bytes;
            return Ok([0, 1, 2].map(|i| {
                Layer::I8(PackedI8::from_quantized(
                    d,
                    d,
                    |o, k| bytes[(i * d + o) * d + k] as i8,
                    scales[i * d..][..d].to_vec(),
                    None,
                ))
            }));
        }
        self.read(&name, &[3 * d, d])?;
        Ok([0, 1, 2].map(|i| {
            if int8 {
                Layer::I8(PackedI8::quantize(d, d, None, |o, k| {
                    self.float((i * d + o) * d + k)
                }))
            } else {
                Layer::F32(Packed::from_le_bytes(
                    &self.bytes[i * d * d * 4..][..d * d * 4],
                    d,
                    None,
                ))
            }
        }))
    }

    /// The token projection (`out × inputs`, the planes' `width` inputs first).
    fn token(
        &mut self,
        out: usize,
        inputs: usize,
        width: usize,
        int8: bool,
    ) -> Result<Token, LoadError> {
        let bias = self.get("token_projection.bias", &[out])?;
        if self.dtype("token_projection.planes.weight").is_ok() {
            let planes = self.int8("token_projection.planes.weight", out, width, None)?;
            let elo = self.int8(
                "token_projection.elo.weight",
                out,
                inputs - width,
                Some(bias),
            )?;
            return Ok(Token::I8 { planes, elo });
        }
        self.read("token_projection.weight", &[out, inputs])?;
        Ok(if int8 {
            let planes = PackedI8::quantize(out, width, None, |o, k| self.float(o * inputs + k));
            let elo = PackedI8::quantize(out, inputs - width, Some(bias), |o, k| {
                self.float(o * inputs + width + k)
            });
            Token::I8 { planes, elo }
        } else {
            Token::F32(Packed::from_le_bytes(&self.bytes, out, Some(bias)))
        })
    }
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
    /// [`Model::write_safetensors`].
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
    /// tensor (the same network as the int8 file [`Model::write_safetensors`] makes of it).
    pub fn read_quantized<R: Read + Seek>(source: &mut R, int8: Int8) -> Result<Model, LoadError> {
        Model::load(source, Some(int8))
    }

    fn load<R: Read + Seek>(source: &mut R, quantize: Option<Int8>) -> Result<Model, LoadError> {
        let mut len = [0u8; 8];
        source.read_exact(&mut len)?;
        let header_len = u64::from_le_bytes(len);
        if header_len > MAX_HEADER {
            return Err(LoadError::Format("header too large".into()));
        }
        let mut header = vec![0u8; header_len as usize];
        source.read_exact(&mut header)?;
        let mut header: serde_json::Map<String, serde_json::Value> =
            serde_json::from_slice(&header).map_err(|e| LoadError::Format(e.to_string()))?;
        let meta: HashMap<String, String> = header
            .remove("__metadata__")
            .and_then(|m| m.as_object().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(k, v)| v.as_str().map(|v| (k, v.to_string())))
            .collect();
        let cfg = Config::from_metadata(&meta)?;
        let int8 = match (meta.get(INT8_KEY), quantize) {
            (Some(names), _) => Int8::from_names(names)
                .ok_or_else(|| LoadError::Format(format!("unknown int8 parts `{names}`")))?,
            (None, Some(int8)) => int8,
            (None, None) => Int8::NONE,
        };
        let mut r = Reader {
            source,
            header,
            data_start: 8 + header_len,
            bytes: Vec::new(),
        };
        let q = int8;
        let (d, h, e) = (cfg.dim, cfg.head_dim, cfg.dim_emb);

        let mut blocks = Vec::with_capacity(cfg.blocks);
        for i in 0..cfg.blocks {
            let p = format!("transformer.layers.{i}");
            let a = format!("{p}.self_attn");
            let (sm2_in, per_square) = match cfg.gab_per_square {
                0 => (d, None),
                ps => (
                    SQUARES * ps,
                    Some(r.layer(&format!("{a}.sm1"), ps, d, true, q.gab)?),
                ),
            };
            let generated = cfg.heads * cfg.gab_gen;
            let [q_layer, k, v] = r.qkv(&format!("{a}.mha"), d, q.blocks)?;
            blocks.push(Block {
                q: q_layer,
                k,
                v,
                out_proj: r.layer(&format!("{a}.mha.out_proj"), d, d, false, q.blocks)?,
                gab: Gab {
                    per_square,
                    sm2: r.layer(&format!("{a}.sm2"), cfg.gab_inter, sm2_in, true, q.gab)?,
                    ln1_w: r.get(&format!("{a}.ln1.weight"), &[cfg.gab_inter])?,
                    ln1_b: r.get(&format!("{a}.ln1.bias"), &[cfg.gab_inter])?,
                    sm3: r.layer(&format!("{a}.sm3"), generated, cfg.gab_inter, true, q.gab)?,
                    ln2_w: r.get(&format!("{a}.ln2.weight"), &[generated])?,
                    ln2_b: r.get(&format!("{a}.ln2.bias"), &[generated])?,
                },
                lin1: r.layer(&format!("{p}.linear1"), cfg.mlp, d, true, q.blocks)?,
                lin2: r.layer(&format!("{p}.linear2"), d, cfg.mlp, true, q.blocks)?,
                norm1: r.norm(&format!("{p}.norm1"), d, cfg.rms_norm)?,
                norm2: r.norm(&format!("{p}.norm2"), d, cfg.rms_norm)?,
            });
        }

        Ok(Model {
            elo_low: r.get("elo_embedding_low.weight", &[1, e])?,
            elo_high: r.get("elo_embedding_high.weight", &[1, e])?,
            token: r.token(d, cfg.input_dim(), PLANES * cfg.history, q.token)?,
            gab_shared: {
                let name = "gab_shared_weight";
                let rows = SQUARES * SQUARES;
                if r.dtype(name)? == "I8" {
                    Layer::I8(r.int8(name, rows, cfg.gab_gen, None)?)
                } else {
                    r.read(name, &[rows, cfg.gab_gen])?;
                    if q.gab {
                        let g = cfg.gab_gen;
                        Layer::I8(PackedI8::quantize(rows, g, None, |o, k| r.float(o * g + k)))
                    } else {
                        Layer::F32(Packed::from_le_bytes(&r.bytes, rows, None))
                    }
                }
            },
            blocks,
            final_w: r.get("transformer.norm.weight", &[d])?,
            final_b: r.get("transformer.norm.bias", &[d])?,
            last_w: r.get("last_ln.weight", &[d])?,
            last_b: r.get("last_ln.bias", &[d])?,
            value_hid: r.layer("fc_value_hid", h, d, true, q.value)?,
            value: r.layer("fc_value", 3, h, true, q.value)?,
            sq_from: r.layer("proj_sq_from", h, d, false, q.policy)?,
            sq_to: r.layer("proj_sq_to", h, d, false, q.policy)?,
            promo: r.get("promo_bias_proj.weight", &[4, h])?,
            int8,
            metadata: meta,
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

    /// The tensors of the network as a weights file holds them, under PyTorch's names: an int8
    /// layer's weights as `I8`, with their scales as `F32` under the same name and `_scale`
    /// (`….weight_scale`), the rest `F32`. The token projection in int8 is two layers,
    /// `token_projection.planes` and `token_projection.elo`; the ponder head, which FemtoChess
    /// does not read, is left out.
    pub fn tensors(&self) -> Vec<(String, Tensor)> {
        let mut out = Vec::new();
        let f32s = |v: &[f32], shape: Vec<usize>| Tensor::F32(shape, v.to_vec());
        let (d, e) = (self.cfg.dim, self.cfg.dim_emb);
        out.push((
            "elo_embedding_low.weight".into(),
            f32s(&self.elo_low, vec![1, e]),
        ));
        out.push((
            "elo_embedding_high.weight".into(),
            f32s(&self.elo_high, vec![1, e]),
        ));
        match &self.token {
            Token::F32(layer) => Layer::F32(layer.clone()).tensors("token_projection", &mut out),
            Token::I8 { planes, elo } => {
                int8_tensors(planes, "token_projection.planes.weight", &mut out);
                int8_tensors(elo, "token_projection.elo.weight", &mut out);
                if let Some(b) = elo.bias() {
                    out.push(("token_projection.bias".into(), f32s(b, vec![b.len()])));
                }
            }
        }
        match &self.gab_shared {
            Layer::F32(layer) => {
                let (o, k) = (layer.out(), layer.inputs());
                let w = (0..o * k).map(|i| layer.weight(i / k, i % k)).collect();
                out.push(("gab_shared_weight".into(), Tensor::F32(vec![o, k], w)));
            }
            Layer::I8(layer) => int8_tensors(layer, "gab_shared_weight", &mut out),
        }
        for (i, b) in self.blocks.iter().enumerate() {
            let p = format!("transformer.layers.{i}");
            let a = format!("{p}.self_attn");
            match (&b.q, &b.k, &b.v) {
                (Layer::I8(q), Layer::I8(k), Layer::I8(v)) => {
                    let whole = PackedI8::from_quantized(
                        3 * d,
                        d,
                        |o, c| [q, k, v][o / d].weight(o % d, c),
                        [q, k, v].iter().flat_map(|l| l.scales().to_vec()).collect(),
                        None,
                    );
                    int8_tensors(&whole, &format!("{a}.mha.in_proj_weight"), &mut out);
                }
                (Layer::F32(q), Layer::F32(k), Layer::F32(v)) => {
                    let w = [q, k, v]
                        .iter()
                        .flat_map(|l| (0..d * d).map(|i| l.weight(i / d, i % d)))
                        .collect();
                    out.push((
                        format!("{a}.mha.in_proj_weight"),
                        Tensor::F32(vec![3 * d, d], w),
                    ));
                }
                _ => unreachable!("the query, key and value layers share their type"),
            }
            b.out_proj.tensors(&format!("{a}.mha.out_proj"), &mut out);
            if let Some(sm1) = &b.gab.per_square {
                sm1.tensors(&format!("{a}.sm1"), &mut out);
            }
            b.gab.sm2.tensors(&format!("{a}.sm2"), &mut out);
            b.gab.sm3.tensors(&format!("{a}.sm3"), &mut out);
            for (name, v) in [
                ("ln1.weight", &b.gab.ln1_w),
                ("ln1.bias", &b.gab.ln1_b),
                ("ln2.weight", &b.gab.ln2_w),
                ("ln2.bias", &b.gab.ln2_b),
            ] {
                out.push((format!("{a}.{name}"), f32s(v, vec![v.len()])));
            }
            b.lin1.tensors(&format!("{p}.linear1"), &mut out);
            b.lin2.tensors(&format!("{p}.linear2"), &mut out);
            for (name, norm) in [("norm1", &b.norm1), ("norm2", &b.norm2)] {
                out.push((
                    format!("{p}.{name}.weight"),
                    f32s(&norm.weight, vec![norm.weight.len()]),
                ));
                if let Some(bias) = &norm.bias {
                    out.push((format!("{p}.{name}.bias"), f32s(bias, vec![bias.len()])));
                }
            }
        }
        for (name, v) in [
            ("transformer.norm.weight", &self.final_w),
            ("transformer.norm.bias", &self.final_b),
            ("last_ln.weight", &self.last_w),
            ("last_ln.bias", &self.last_b),
        ] {
            out.push((name.into(), f32s(v, vec![v.len()])));
        }
        self.value_hid.tensors("fc_value_hid", &mut out);
        self.value.tensors("fc_value", &mut out);
        self.sq_from.tensors("proj_sq_from", &mut out);
        self.sq_to.tensors("proj_sq_to", &mut out);
        let h = self.cfg.head_dim;
        out.push((
            "promo_bias_proj.weight".into(),
            f32s(&self.promo, vec![4, h]),
        ));
        out
    }

    /// Writes the network as a safetensors file (the int8 network: an int8 weights file, some
    /// 5 MB for Maia-3 5M), its architecture and its int8 parts in the metadata.
    pub fn write_safetensors<W: Write>(&self, dest: &mut W) -> std::io::Result<()> {
        let mut tensors = self.tensors();
        tensors.sort_by(|a, b| a.0.cmp(&b.0));
        // Sorted, so that the same network always makes the same file.
        let mut sorted: std::collections::BTreeMap<String, String> = self
            .metadata
            .iter()
            .filter(|(k, _)| k.as_str() != INT8_KEY)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if self.int8.any() {
            sorted.insert(INT8_KEY.into(), self.int8.to_names());
            sorted.insert(
                "quantization".into(),
                "int8 weights per output channel, symmetric (scale = absmax / 127)".into(),
            );
        }
        let meta: serde_json::Map<String, serde_json::Value> =
            sorted.into_iter().map(|(k, v)| (k, v.into())).collect();
        let mut header = serde_json::Map::new();
        header.insert("__metadata__".into(), meta.into());
        let mut offset = 0usize;
        let data: Vec<Vec<u8>> = tensors.iter().map(|(_, t)| t.bytes()).collect();
        for ((name, tensor), bytes) in tensors.iter().zip(&data) {
            header.insert(
                name.clone(),
                serde_json::json!({
                    "dtype": tensor.dtype(),
                    "shape": tensor.shape(),
                    "data_offsets": [offset, offset + bytes.len()],
                }),
            );
            offset += bytes.len();
        }
        let mut header = serde_json::to_vec(&header).map_err(std::io::Error::other)?;
        // The data 8-byte aligned, as safetensors recommends.
        header.resize(header.len().next_multiple_of(8), b' ');
        dest.write_all(&(header.len() as u64).to_le_bytes())?;
        dest.write_all(&header)?;
        for bytes in &data {
            dest.write_all(bytes)?;
        }
        Ok(())
    }

    /// Bytes taken by the weights (packed layers padded to whole panels).
    pub fn weight_bytes(&self) -> usize {
        self.weight_bytes_by(Layer::bytes, Packed::bytes)
    }

    /// Bytes the weights would take in panels of `panel` outputs: the board's are 6 wide
    /// ([`femtochess_nn::PANEL`] on its target). Int8 layers have their own panels (16).
    pub fn weight_bytes_with_panel(&self, panel: usize) -> usize {
        self.weight_bytes_by(|l| l.bytes_with_panel(panel), |l| l.bytes_with_panel(panel))
    }

    fn weight_bytes_by(
        &self,
        layer: impl Fn(&Layer) -> usize,
        packed: impl Fn(&Packed) -> usize,
    ) -> usize {
        let floats = |v: &[&Vec<f32>]| v.iter().map(|v| v.len()).sum::<usize>() * 4;
        let norm = |n: &Norm| (n.weight.len() + n.bias.as_ref().map_or(0, Vec::len)) * 4;
        let blocks: usize = self
            .blocks
            .iter()
            .map(|b| {
                let g = &b.gab;
                [
                    &b.q,
                    &b.k,
                    &b.v,
                    &b.out_proj,
                    &b.lin1,
                    &b.lin2,
                    &g.sm2,
                    &g.sm3,
                ]
                .iter()
                .map(|l| layer(l))
                .sum::<usize>()
                    + g.per_square.as_ref().map_or(0, &layer)
                    + floats(&[&g.ln1_w, &g.ln1_b, &g.ln2_w, &g.ln2_b])
                    + norm(&b.norm1)
                    + norm(&b.norm2)
            })
            .sum();
        let token = match &self.token {
            Token::F32(l) => packed(l),
            Token::I8 { planes, elo } => planes.bytes() + elo.bytes(),
        };
        let layers: usize = [
            &self.gab_shared,
            &self.value_hid,
            &self.value,
            &self.sq_from,
            &self.sq_to,
        ]
        .iter()
        .map(|l| layer(l))
        .sum();
        blocks
            + token
            + layers
            + floats(&[
                &self.elo_low,
                &self.elo_high,
                &self.final_w,
                &self.final_b,
                &self.last_w,
                &self.last_b,
                &self.promo,
            ])
    }

    /// Scratch memory for [`Model::forward`], allocated once.
    pub fn workspace(&self) -> Workspace {
        let c = &self.cfg;
        let rows = |w: usize| vec![0.0; SQUARES * w];
        let int8 = self.int8;
        let width = PLANES * c.history;
        let input = match self.token {
            Token::F32(_) => rows(c.input_dim()),
            Token::I8 { .. } => Vec::new(),
        };
        let quantized = if int8.any() {
            // The largest quantized input of a product: rows × values, padded to 16.
            let padded = |n: usize| n.div_ceil(q8::LANES) * q8::LANES;
            let largest = [
                SQUARES * padded(c.dim.max(c.mlp).max(width)),
                padded(2 * c.dim_emb),
                padded(SQUARES * c.gab_per_square.max(1)),
                c.heads * padded(c.gab_gen),
                padded(c.gab_inter),
                SQUARES * padded(c.head_dim),
            ]
            .into_iter()
            .max()
            .unwrap_or(0);
            Quantized {
                x: Activations::with_capacity(1, largest),
                sums: vec![Sums::default(); SQUARES],
                attention: if int8.attention {
                    AttentionScratch::new(SQUARES, c.dim / c.heads)
                } else {
                    AttentionScratch::default()
                },
                to: if int8.policy_products {
                    PackedI8::with_capacity(SQUARES, c.head_dim)
                } else {
                    PackedI8::default()
                },
                elo_in: vec![0.0; 2 * c.dim_emb],
                elo_out: vec![0.0; c.dim],
            }
        } else {
            Quantized::default()
        };
        Workspace {
            self_emb: vec![0.0; c.dim_emb],
            oppo_emb: vec![0.0; c.dim_emb],
            input,
            x: rows(c.dim),
            q: rows(c.dim),
            k: rows(c.dim),
            v: rows(c.dim),
            attn: rows(c.dim),
            tmp: rows(c.dim),
            ff: rows(c.mlp),
            scores: vec![0.0; SQUARES],
            mean: vec![0.0; c.dim],
            per_square: rows(c.gab_per_square),
            gab_inter: vec![0.0; c.gab_inter],
            gab_gen: vec![0.0; c.heads * c.gab_gen],
            bias: vec![0.0; c.heads * SQUARES * SQUARES],
            from: rows(c.head_dim),
            to: rows(c.head_dim),
            pooled: vec![0.0; c.dim],
            value_hid: vec![0.0; c.head_dim],
            quantized,
            policy: vec![0.0; POLICY],
            value: [0.0; 3],
        }
    }

    fn elo_embedding(&self, elo: f32, out: &mut [f32]) {
        let low = elo.clamp(0.0, ELO_RANGE) / ELO_RANGE;
        for ((o, a), b) in out.iter_mut().zip(&self.elo_low).zip(&self.elo_high) {
            *o = low * a + (1.0 - low) * b;
        }
    }

    /// Runs the network on `tokens` (from [`crate::encode::encode`]) for a side to move rated
    /// `self_elo` against `oppo_elo`. The policy logits (4352) and the loss/draw/win logits are
    /// left in `ws.policy` and `ws.value`.
    pub fn forward(&self, tokens: &[f32], self_elo: f32, oppo_elo: f32, ws: &mut Workspace) {
        self.forward_until(tokens, self_elo, oppo_elo, ws, &|| false);
    }

    /// As [`Model::forward`], giving up when `stop` says so: it is asked between two of the
    /// network's products, so that a pass given up ends within one of them (the largest, each of
    /// a block's two feed-forward products: 64 × 256 × 512 = 8.4 M multiply-adds for Maia-3 5M,
    /// some 30 to 40 ms on one of the ESP32-P4's cores at the 0.5 to 0.7 multiply-adds a cycle
    /// its kernel is estimated to reach). Whether it went to its end; if not, `ws` holds nothing
    /// of use.
    #[expect(clippy::too_many_lines, reason = "to be split by #302")]
    pub fn forward_until(
        &self,
        tokens: &[f32],
        self_elo: f32,
        oppo_elo: f32,
        ws: &mut Workspace,
        stop: &dyn Fn() -> bool,
    ) -> bool {
        let c = &self.cfg;
        let (width, e) = (PLANES * c.history, c.dim_emb);
        let input_dim = c.input_dim();
        debug_assert_eq!(tokens.len(), SQUARES * width);

        self.elo_embedding(self_elo, &mut ws.self_emb);
        self.elo_embedding(oppo_elo, &mut ws.oppo_emb);
        match &self.token {
            Token::F32(token) => {
                for (row, t) in ws
                    .input
                    .chunks_exact_mut(input_dim)
                    .zip(tokens.chunks_exact(width))
                {
                    row[..width].copy_from_slice(t);
                    row[width..width + e].copy_from_slice(&ws.self_emb);
                    row[width + e..].copy_from_slice(&ws.oppo_emb);
                }
                token.apply(&ws.input, &mut ws.x);
            }
            Token::I8 { planes, elo } => {
                let q = &mut ws.quantized;
                q.x.quantize(tokens, SQUARES, width, width, 0);
                planes.apply(&q.x, &mut ws.x, &mut q.sums);
                q.elo_in[..e].copy_from_slice(&ws.self_emb);
                q.elo_in[e..].copy_from_slice(&ws.oppo_emb);
                q.x.quantize(&q.elo_in, 1, 2 * e, 2 * e, 0);
                elo.apply(&q.x, &mut q.elo_out, &mut q.sums);
                for row in ws.x.chunks_exact_mut(c.dim) {
                    nn::add_assign(row, &q.elo_out);
                }
            }
        }

        for block in &self.blocks {
            if stop() {
                return false;
            }
            self.attention_bias(&block.gab, ws);
            if stop() {
                return false;
            }
            block.q.apply(&ws.x, &mut ws.q, &mut ws.quantized);
            if stop() {
                return false;
            }
            block.k.apply_again(&ws.x, &mut ws.k, &mut ws.quantized);
            if stop() {
                return false;
            }
            block.v.apply_again(&ws.x, &mut ws.v, &mut ws.quantized);
            if stop() {
                return false;
            }
            if self.int8.attention {
                q8::attention(
                    &ws.q,
                    &ws.k,
                    &ws.v,
                    &ws.bias,
                    c.heads,
                    SQUARES,
                    &mut ws.quantized.attention,
                    &mut ws.attn,
                );
            } else {
                nn::attention(
                    &ws.q,
                    &ws.k,
                    &ws.v,
                    &ws.bias,
                    c.heads,
                    SQUARES,
                    &mut ws.scores,
                    &mut ws.attn,
                );
            }
            block
                .out_proj
                .apply(&ws.attn, &mut ws.tmp, &mut ws.quantized);
            nn::add_assign(&mut ws.x, &ws.tmp);
            block.norm1.apply(&mut ws.x);

            if stop() {
                return false;
            }
            block.lin1.apply(&ws.x, &mut ws.ff, &mut ws.quantized);
            nn::gelu(&mut ws.ff);
            if stop() {
                return false;
            }
            block.lin2.apply(&ws.ff, &mut ws.tmp, &mut ws.quantized);
            nn::add_assign(&mut ws.x, &ws.tmp);
            block.norm2.apply(&mut ws.x);
        }
        nn::layer_norm(&mut ws.x, &self.final_w, &self.final_b, LN_EPS);

        self.policy_head(ws);

        nn::mean_rows(&ws.x, &mut ws.pooled);
        nn::layer_norm(&mut ws.pooled, &self.last_w, &self.last_b, LN_EPS);
        self.value_hid
            .apply(&ws.pooled, &mut ws.value_hid, &mut ws.quantized);
        nn::relu(&mut ws.value_hid);
        self.value
            .apply(&ws.value_hid, &mut ws.value, &mut ws.quantized);
        true
    }

    /// The geometric attention bias of a block, from the block's input `ws.x`, into `ws.bias`.
    fn attention_bias(&self, gab: &Gab, ws: &mut Workspace) {
        let q = &mut ws.quantized;
        match &gab.per_square {
            None => {
                nn::mean_rows(&ws.x, &mut ws.mean);
                gab.sm2.apply(&ws.mean, &mut ws.gab_inter, q);
            }
            Some(sm1) => {
                sm1.apply(&ws.x, &mut ws.per_square, q);
                gab.sm2.apply(&ws.per_square, &mut ws.gab_inter, q);
            }
        }
        nn::gelu(&mut ws.gab_inter);
        nn::layer_norm(&mut ws.gab_inter, &gab.ln1_w, &gab.ln1_b, LN_EPS);
        gab.sm3.apply(&ws.gab_inter, &mut ws.gab_gen, q);
        nn::gelu(&mut ws.gab_gen);
        nn::layer_norm(&mut ws.gab_gen, &gab.ln2_w, &gab.ln2_b, LN_EPS);
        // One row of generated values per head, to 64 × 64 biases per head.
        self.gab_shared.apply(&ws.gab_gen, &mut ws.bias, q);
    }

    /// Source–destination scores for every pair, then the promotions.
    fn policy_head(&self, ws: &mut Workspace) {
        let h = self.cfg.head_dim;
        self.sq_from.apply(&ws.x, &mut ws.from, &mut ws.quantized);
        self.sq_to.apply_again(&ws.x, &mut ws.to, &mut ws.quantized);
        let scale = 1.0 / (h as f32).sqrt();
        if self.int8.policy_products {
            let q = &mut ws.quantized;
            q.x.quantize(&ws.from, SQUARES, h, h, 0);
            q.to.quantize_into(SQUARES, h, |j, k| ws.to[j * h + k]);
            let (to, from, policy) = (&q.to, &q.x, &mut ws.policy);
            to.for_each_sum(from, &mut q.sums, |i, j, sum| {
                policy[i * SQUARES + j] =
                    q8::dequantize(sum, to.scales()[j], from.scale(i), 0.0) * scale;
            });
        } else {
            for (i, from) in ws.from.chunks_exact(h).enumerate() {
                for (j, to) in ws.to.chunks_exact(h).enumerate() {
                    ws.policy[i * SQUARES + j] = nn::dot(from, to) * scale;
                }
            }
        }
        let mut promo_bias = [[0.0f32; 4]; 8];
        for (to_file, biases) in promo_bias.iter_mut().enumerate() {
            let to = &ws.to[(56 + to_file) * h..][..h];
            for (piece, b) in biases.iter_mut().enumerate() {
                *b = nn::dot(to, &self.promo[piece * h..][..h]) * (h as f32).sqrt();
            }
        }
        for from_file in 0..8 {
            for (to_file, biases) in promo_bias.iter().enumerate() {
                let base = ws.policy[(48 + from_file) * SQUARES + 56 + to_file];
                for (piece, b) in biases.iter().enumerate() {
                    ws.policy[4096 + (from_file * 8 + to_file) * 4 + piece] = base + b;
                }
            }
        }
    }
}

/// The int8 network's scratch: a product's quantized input and its sums, the attention's, the
/// policy head's destination squares as a product's right operand, the token projection's Elo
/// row. Empty for the f32 network.
#[derive(Clone, Debug, Default)]
struct Quantized {
    x: Activations,
    sums: Vec<Sums>,
    attention: AttentionScratch,
    to: PackedI8,
    elo_in: Vec<f32>,
    elo_out: Vec<f32>,
}

impl Quantized {
    fn bytes(&self) -> usize {
        self.x.bytes()
            + self.sums.capacity() * std::mem::size_of::<Sums>()
            + self.attention.bytes()
            + self.to.bytes()
            + (self.elo_in.capacity() + self.elo_out.capacity()) * 4
    }
}

/// Scratch memory for one forward pass at a time.
#[derive(Clone)]
pub struct Workspace {
    self_emb: Vec<f32>,
    oppo_emb: Vec<f32>,
    input: Vec<f32>,
    x: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    attn: Vec<f32>,
    tmp: Vec<f32>,
    ff: Vec<f32>,
    scores: Vec<f32>,
    mean: Vec<f32>,
    per_square: Vec<f32>,
    gab_inter: Vec<f32>,
    gab_gen: Vec<f32>,
    bias: Vec<f32>,
    from: Vec<f32>,
    to: Vec<f32>,
    pooled: Vec<f32>,
    value_hid: Vec<f32>,
    quantized: Quantized,
    /// Policy logits after [`Model::forward`], indexed as [`crate::encode::move_index`].
    pub policy: Vec<f32>,
    /// Loss, draw and win logits for the side to move, after [`Model::forward`].
    pub value: [f32; 3],
}

impl Workspace {
    /// Bytes taken by the scratch buffers.
    pub fn bytes(&self) -> usize {
        let vecs = [
            &self.self_emb,
            &self.oppo_emb,
            &self.input,
            &self.x,
            &self.q,
            &self.k,
            &self.v,
            &self.attn,
            &self.tmp,
            &self.ff,
            &self.scores,
            &self.mean,
            &self.per_square,
            &self.gab_inter,
            &self.gab_gen,
            &self.bias,
            &self.from,
            &self.to,
            &self.pooled,
            &self.value_hid,
            &self.policy,
        ];
        (vecs.iter().map(|v| v.len()).sum::<usize>() + self.value.len())
            * std::mem::size_of::<f32>()
            + self.quantized.bytes()
    }
}

impl fmt::Debug for Workspace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Workspace")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}
