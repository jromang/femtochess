//! The network's architecture, and which of its parts compute in int8.

use std::collections::HashMap;

use crate::encode::PLANES;
use crate::safetensors::LoadError;

/// The metadata key of an int8 weights file: its [`Int8`] parts.
pub(crate) const INT8_KEY: &str = "int8";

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

    /// Whether a network may have these sizes: what the passes divide by is never 0, the heads
    /// share a token evenly, and no product of two sizes comes near 32 bits. Maia-3 5M has 8
    /// blocks of 256 values a square: the limits leave ample room for 79M parameters.
    pub fn validate(&self) -> Result<(), LoadError> {
        let sizes = [
            ("a history", self.history, 1..=64),
            ("Elo embeddings", self.dim_emb, 1..=4096),
            ("tokens", self.dim, 1..=4096),
            ("policy and value heads", self.head_dim, 1..=4096),
            ("a number of blocks", self.blocks, 1..=64),
            ("a number of heads", self.heads, 1..=256),
            ("feed-forward layers", self.mlp, 1..=16_384),
            ("generated biases", self.gab_gen, 1..=1024),
            ("generated biases a square", self.gab_per_square, 0..=1024),
            ("a generator's layer", self.gab_inter, 1..=4096),
        ];
        for (what, value, range) in sizes {
            if !range.contains(&value) {
                return Err(LoadError::Size { what, value });
            }
        }
        if !self.dim.is_multiple_of(self.heads) {
            return Err(LoadError::Heads {
                dim: self.dim,
                heads: self.heads,
            });
        }
        Ok(())
    }

    pub(crate) fn from_metadata(meta: &HashMap<String, String>) -> Result<Config, LoadError> {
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
        let config = Config {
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
        };
        config.validate()?;
        Ok(config)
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
    /// The attention's two products: the scores and the values ([`femtochess_nn::int8::attention()`]).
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
