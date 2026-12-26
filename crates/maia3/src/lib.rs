//! Maia-3, the human-like engine: the Chessformer network of CSSLab/maia3 in plain Rust.
//!
//! - [`encode`]: the network's inputs (square tokens with history) and move indices.
//! - [`model`]: weights loaded from safetensors (see `tools/maia3/convert.py`) and the forward
//!   pass, allocation-free once its [`model::Workspace`] exists; in f32 (the reference), or with
//!   int8 weights and products ([`model::Int8`], #155), from an int8 file or quantized at load.
//! - [`engine`]: [`engine::Maia3`], an [`femtochess_engines::Engine`] playing at a chosen Elo.
//!
//! The reference implementation is AGPL-3.0; this port follows its architecture closely and is
//! licensed the same way.

mod config;
pub mod encode;
pub mod engine;
mod forward;
mod layers;
mod layout;
pub mod model;
mod safetensors;

pub use engine::Maia3;
pub use model::{Config, Int8, LoadError, Model, Workspace};
