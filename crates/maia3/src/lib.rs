//! Maia-3, the human-like engine: the Chessformer network of CSSLab/maia3 in plain Rust.
//!
//! - [`encode`]: the network's inputs (square tokens with history) and move indices.
//! - [`model`]: weights loaded from safetensors (see `tools/maia3/convert.py`) and the forward
//!   pass, allocation-free once its [`model::Workspace`] exists.
//! - [`engine`]: [`engine::Maia3`], an [`femtochess_engines::Engine`] playing at a chosen Elo.
//!
//! The reference implementation is AGPL-3.0; this port follows its architecture closely and is
//! licensed the same way.

pub mod encode;
pub mod engine;
pub mod model;

pub use engine::Maia3;
pub use model::{Config, LoadError, Model, Workspace};
