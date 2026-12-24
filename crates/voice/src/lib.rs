//! "Lend your voice" (#104): the recording page (`tools/installer/voice/`) on a board with
//! microphones. The same lines, the same questions, and in the end the same ZIP, on the card.
//!
//! - [`Recorder`]: the screens, the touches, the sound that comes, the files.
//! - [`lines`]: what is read, from the page's own `lines.json`.
//! - [`sound`]: 16 kHz, and FLAC.
//! - [`zip`]: the archive.

pub mod lines;
mod recorder;
pub mod sound;
pub mod zip;

pub use recorder::{Config, Recorder};
