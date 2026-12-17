//! The Chessformer network: weights and forward pass.

use std::collections::HashMap;
use std::fmt;

use femtochess_nn::{self as nn, Packed};
use std::io::{Read, Seek, SeekFrom};

use crate::encode::{PLANES, POLICY, SQUARES};

/// Epsilon of PyTorch's `LayerNorm`.
const LN_EPS: f32 = 1e-5;
/// Epsilon of PyTorch's `RMSNorm(eps=None)` in float32.
const RMS_EPS: f32 = f32::EPSILON;
/// Largest safetensors header accepted.
const MAX_HEADER: u64 = 1 << 20;
/// Elo is interpolated between two embeddings over this range.
const ELO_RANGE: f32 = 5000.0;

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
    per_square: Option<Packed>,
    sm2: Packed,
    ln1_w: Vec<f32>,
    ln1_b: Vec<f32>,
    sm3: Packed,
    ln2_w: Vec<f32>,
    ln2_b: Vec<f32>,
}

#[derive(Debug)]
struct Block {
    q: Packed,
    k: Packed,
    v: Packed,
    out_proj: Packed,
    gab: Gab,
    lin1: Packed,
    lin2: Packed,
    norm1: Norm,
    norm2: Norm,
}

/// Maia-3 weights.
pub struct Model {
    cfg: Config,
    elo_low: Vec<f32>,
    elo_high: Vec<f32>,
    token: Packed,
    /// The attention-bias matrix shared by all blocks, as a layer from the generated values
    /// to the 64 × 64 square pairs.
    gab_shared: Packed,
    blocks: Vec<Block>,
    final_w: Vec<f32>,
    final_b: Vec<f32>,
    last_w: Vec<f32>,
    last_b: Vec<f32>,
    value_hid: Packed,
    value: Packed,
    sq_from: Packed,
    sq_to: Packed,
    promo: Vec<f32>,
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
        Ok(self
            .bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect())
    }

    /// Reads a tensor's bytes into `self.bytes`, after checking its type and shape.
    fn read(&mut self, name: &str, shape: &[usize]) -> Result<(), LoadError> {
        let info = self
            .header
            .get(name)
            .ok_or_else(|| LoadError::Missing(name.to_string()))?;
        if info["dtype"] != "F32" {
            return Err(LoadError::Format(format!("`{name}` is not float32")));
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
        if len != shape.iter().product::<usize>() * 4 {
            return Err(LoadError::Format(format!("`{name}` has a wrong size")));
        }
        self.source.seek(SeekFrom::Start(self.data_start + begin))?;
        self.bytes.resize(len, 0);
        self.source.read_exact(&mut self.bytes)?;
        Ok(())
    }

    /// A layer `prefix.weight` of `out × inputs`, with `prefix.bias` if `bias`, packed.
    fn layer(
        &mut self,
        prefix: &str,
        out: usize,
        inputs: usize,
        bias: bool,
    ) -> Result<Packed, LoadError> {
        let b = if bias {
            Some(self.get(&format!("{prefix}.bias"), &[out])?)
        } else {
            None
        };
        self.read(&format!("{prefix}.weight"), &[out, inputs])?;
        Ok(Packed::from_le_bytes(&self.bytes, out, b))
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
}

impl fmt::Debug for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Model")
            .field("cfg", &self.cfg)
            .finish_non_exhaustive()
    }
}

impl Model {
    /// Loads weights written by `tools/maia3/convert.py`.
    pub fn from_safetensors(bytes: &[u8]) -> Result<Model, LoadError> {
        Model::read_from(&mut std::io::Cursor::new(bytes))
    }

    /// Loads weights from a file or any seekable stream, one tensor at a time: the peak memory
    /// is the weights plus the largest tensor, not twice the file.
    pub fn read_from<R: Read + Seek>(source: &mut R) -> Result<Model, LoadError> {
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
        let mut r = Reader {
            source,
            header,
            data_start: 8 + header_len,
            bytes: Vec::new(),
        };
        let (d, h, e) = (cfg.dim, cfg.head_dim, cfg.dim_emb);

        let mut blocks = Vec::with_capacity(cfg.blocks);
        for i in 0..cfg.blocks {
            let p = format!("transformer.layers.{i}");
            let a = format!("{p}.self_attn");
            let (sm2_in, per_square) = match cfg.gab_per_square {
                0 => (d, None),
                ps => (
                    SQUARES * ps,
                    Some(r.layer(&format!("{a}.sm1"), ps, d, true)?),
                ),
            };
            let generated = cfg.heads * cfg.gab_gen;
            r.read(&format!("{a}.mha.in_proj_weight"), &[3 * d, d])?;
            let [q, k, v] = [0, 1, 2]
                .map(|i| Packed::from_le_bytes(&r.bytes[i * d * d * 4..][..d * d * 4], d, None));
            blocks.push(Block {
                q,
                k,
                v,
                out_proj: r.layer(&format!("{a}.mha.out_proj"), d, d, false)?,
                gab: Gab {
                    per_square,
                    sm2: r.layer(&format!("{a}.sm2"), cfg.gab_inter, sm2_in, true)?,
                    ln1_w: r.get(&format!("{a}.ln1.weight"), &[cfg.gab_inter])?,
                    ln1_b: r.get(&format!("{a}.ln1.bias"), &[cfg.gab_inter])?,
                    sm3: r.layer(&format!("{a}.sm3"), generated, cfg.gab_inter, true)?,
                    ln2_w: r.get(&format!("{a}.ln2.weight"), &[generated])?,
                    ln2_b: r.get(&format!("{a}.ln2.bias"), &[generated])?,
                },
                lin1: r.layer(&format!("{p}.linear1"), cfg.mlp, d, true)?,
                lin2: r.layer(&format!("{p}.linear2"), d, cfg.mlp, true)?,
                norm1: r.norm(&format!("{p}.norm1"), d, cfg.rms_norm)?,
                norm2: r.norm(&format!("{p}.norm2"), d, cfg.rms_norm)?,
            });
        }

        Ok(Model {
            elo_low: r.get("elo_embedding_low.weight", &[1, e])?,
            elo_high: r.get("elo_embedding_high.weight", &[1, e])?,
            token: r.layer("token_projection", d, cfg.input_dim(), true)?,
            gab_shared: {
                r.read("gab_shared_weight", &[SQUARES * SQUARES, cfg.gab_gen])?;
                Packed::from_le_bytes(&r.bytes, SQUARES * SQUARES, None)
            },
            blocks,
            final_w: r.get("transformer.norm.weight", &[d])?,
            final_b: r.get("transformer.norm.bias", &[d])?,
            last_w: r.get("last_ln.weight", &[d])?,
            last_b: r.get("last_ln.bias", &[d])?,
            value_hid: r.layer("fc_value_hid", h, d, true)?,
            value: r.layer("fc_value", 3, h, true)?,
            sq_from: r.layer("proj_sq_from", h, d, false)?,
            sq_to: r.layer("proj_sq_to", h, d, false)?,
            promo: r.get("promo_bias_proj.weight", &[4, h])?,
            cfg,
        })
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// Bytes taken by the weights (packed layers padded to whole panels).
    pub fn weight_bytes(&self) -> usize {
        self.weight_bytes_by(Packed::bytes)
    }

    /// Bytes the weights would take in panels of `panel` outputs: the board's are 6 wide
    /// ([`femtochess_nn::PANEL`] on its target).
    pub fn weight_bytes_with_panel(&self, panel: usize) -> usize {
        self.weight_bytes_by(|l| l.bytes_with_panel(panel))
    }

    fn weight_bytes_by(&self, layer: impl Fn(&Packed) -> usize) -> usize {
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
        let layers: usize = [
            &self.token,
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
        Workspace {
            self_emb: vec![0.0; c.dim_emb],
            oppo_emb: vec![0.0; c.dim_emb],
            input: rows(c.input_dim()),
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
        for (row, t) in ws
            .input
            .chunks_exact_mut(input_dim)
            .zip(tokens.chunks_exact(width))
        {
            row[..width].copy_from_slice(t);
            row[width..width + e].copy_from_slice(&ws.self_emb);
            row[width + e..].copy_from_slice(&ws.oppo_emb);
        }
        self.token.apply(&ws.input, &mut ws.x);

        for block in &self.blocks {
            if stop() {
                return false;
            }
            self.attention_bias(&block.gab, ws);
            if stop() {
                return false;
            }
            block.q.apply(&ws.x, &mut ws.q);
            if stop() {
                return false;
            }
            block.k.apply(&ws.x, &mut ws.k);
            if stop() {
                return false;
            }
            block.v.apply(&ws.x, &mut ws.v);
            if stop() {
                return false;
            }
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
            block.out_proj.apply(&ws.attn, &mut ws.tmp);
            nn::add_assign(&mut ws.x, &ws.tmp);
            block.norm1.apply(&mut ws.x);

            if stop() {
                return false;
            }
            block.lin1.apply(&ws.x, &mut ws.ff);
            nn::gelu(&mut ws.ff);
            if stop() {
                return false;
            }
            block.lin2.apply(&ws.ff, &mut ws.tmp);
            nn::add_assign(&mut ws.x, &ws.tmp);
            block.norm2.apply(&mut ws.x);
        }
        nn::layer_norm(&mut ws.x, &self.final_w, &self.final_b, LN_EPS);

        self.policy_head(ws);

        nn::mean_rows(&ws.x, &mut ws.pooled);
        nn::layer_norm(&mut ws.pooled, &self.last_w, &self.last_b, LN_EPS);
        self.value_hid.apply(&ws.pooled, &mut ws.value_hid);
        nn::relu(&mut ws.value_hid);
        self.value.apply(&ws.value_hid, &mut ws.value);
        true
    }

    /// The geometric attention bias of a block, from the block's input `ws.x`, into `ws.bias`.
    fn attention_bias(&self, gab: &Gab, ws: &mut Workspace) {
        match &gab.per_square {
            None => {
                nn::mean_rows(&ws.x, &mut ws.mean);
                gab.sm2.apply(&ws.mean, &mut ws.gab_inter);
            }
            Some(sm1) => {
                sm1.apply(&ws.x, &mut ws.per_square);
                gab.sm2.apply(&ws.per_square, &mut ws.gab_inter);
            }
        }
        nn::gelu(&mut ws.gab_inter);
        nn::layer_norm(&mut ws.gab_inter, &gab.ln1_w, &gab.ln1_b, LN_EPS);
        gab.sm3.apply(&ws.gab_inter, &mut ws.gab_gen);
        nn::gelu(&mut ws.gab_gen);
        nn::layer_norm(&mut ws.gab_gen, &gab.ln2_w, &gab.ln2_b, LN_EPS);
        // One row of generated values per head, to 64 × 64 biases per head.
        self.gab_shared.apply(&ws.gab_gen, &mut ws.bias);
    }

    /// Source–destination scores for every pair, then the promotions.
    fn policy_head(&self, ws: &mut Workspace) {
        let h = self.cfg.head_dim;
        self.sq_from.apply(&ws.x, &mut ws.from);
        self.sq_to.apply(&ws.x, &mut ws.to);
        let scale = 1.0 / (h as f32).sqrt();
        for (i, from) in ws.from.chunks_exact(h).enumerate() {
            for (j, to) in ws.to.chunks_exact(h).enumerate() {
                ws.policy[i * SQUARES + j] = nn::dot(from, to) * scale;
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
    }
}

impl fmt::Debug for Workspace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Workspace")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}
