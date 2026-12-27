//! The voice commands (#104): a phrase, "knight f3" or "take back", heard and understood on the
//! device, by a network of its own for each language (`tools/voice-commands/train.py`).
//!
//! - [`bands`]: the sound as the network hears it, 40 bands every 10 ms.
//! - [`Network`]: which word has just ended, every 30 ms.
//! - [`phrases`]: all that may be said now, the legal moves and the orders.
//! - [`Recogniser`]: which of them it was, or between which two to ask, or none.
//!
//! No microphone and no clock here: a phrase comes whole, its silences cut
//! (`femtochess_audio::listen`).

mod answer;
pub mod bands;
mod network;
pub mod phrases;
mod resample;
mod sayings;
mod words;

pub use answer::{Answer, Recogniser, Understood};
pub use network::{Error, Network};
pub use phrases::{Difference, Meaning, Order, Question};
pub use resample::resample;
pub use sayings::{castling_name, order_name, piece_name, radio_word};
pub use words::{LINES, words};

/// The rate the network hears at, speech recognition's.
pub const RATE: u32 = 16_000;
/// Where the languages' networks are on the card.
pub const DIR: &str = "voice-commands";

/// A language's network on the card.
pub fn path(language: femtochess_i18n::Language) -> String {
    format!("{DIR}/{}.bin", language.code())
}
