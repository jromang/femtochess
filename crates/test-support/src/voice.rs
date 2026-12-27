//! A voice commands' network made by hand, and the speech it understands: each word is two notes
//! together, like a telephone's keys.

use std::f32::consts::TAU;

/// The rate it hears at.
const RATE: usize = 16_000;
/// The network's bands, and the moments its first layer hears.
const BANDS: usize = 40;
const FIRST: usize = 5;
const KERNEL: usize = 9;
/// The words' notes: one of the lower bands, one of the higher ones.
const LOWER: usize = 8;

/// A language as the made-up network speaks it.
#[derive(Clone, Debug)]
pub struct Speech {
    language: String,
    words: Vec<String>,
}

impl Speech {
    /// The language of this code, made of these words.
    ///
    /// # Panics
    ///
    /// If there are too many of them to tell apart.
    pub fn new(language: &str, words: impl IntoIterator<Item = String>) -> Speech {
        let words: Vec<String> = words.into_iter().collect();
        assert!(words.len() <= LOWER * 10, "{} words", words.len());
        Speech {
            language: language.to_string(),
            words,
        }
    }

    /// The network's file (`crates/voice-commands/src/network.rs`).
    pub fn network(&self) -> Vec<u8> {
        let tokens = self.words.len() + 1;
        let mut file = b"FVC1".to_vec();
        text(&mut file, &self.language);
        file.push(tokens as u8);
        text(&mut file, "-");
        for word in &self.words {
            text(&mut file, word);
        }
        file.extend((tokens as u16).to_le_bytes());
        // One block, that adds nothing.
        file.extend([1, 1]);
        // A word is heard when both its notes are.
        product(
            &mut file,
            tokens,
            FIRST * BANDS,
            |out| if out == 0 { 0.0 } else { -16.0 },
            |out, input| {
                let now = input.checked_sub((FIRST - 1) * BANDS);
                let (low, high) = notes(out.wrapping_sub(1));
                if out != 0 && (now == Some(low) || now == Some(high)) {
                    10
                } else {
                    0
                }
            },
        );
        file.extend(vec![0; 4 * (KERNEL + 1) * tokens]);
        product(&mut file, tokens, tokens, |_| 0.0, |_, _| 0);
        // "None" is likelier than what is hardly heard.
        product(
            &mut file,
            tokens,
            tokens,
            |out| if out == 0 { 8.0 } else { 0.0 },
            |out, input| {
                if out == input { 4 } else { 0 }
            },
        );
        file
    }

    /// These words said, each for 0.15 s, a silence around each: samples at 16 kHz.
    ///
    /// # Panics
    ///
    /// If it is not one of the language's words.
    pub fn say<'a>(&self, words: impl IntoIterator<Item = &'a str>) -> Vec<f32> {
        let silence = [0.0; RATE / 10];
        let mut sound = silence.to_vec();
        for word in words {
            let place = self.words.iter().take_while(|known| *known != word).count();
            assert!(place < self.words.len(), "no word \"{word}\"");
            let (low, high) = notes(place);
            sound.extend((0..RATE * 15 / 100).map(|i| {
                let note = |band| (TAU * middle(band) * i as f32 / RATE as f32).sin();
                0.2 * (note(low) + note(high))
            }));
            sound.extend(silence);
        }
        sound
    }
}

fn text(file: &mut Vec<u8>, text: &str) {
    file.push(text.len() as u8);
    file.extend(text.as_bytes());
}

/// The two bands of a word.
fn notes(word: usize) -> (usize, usize) {
    (2 + 2 * (word % LOWER), 20 + 2 * (word / LOWER % 10))
}

/// The middle of a band, in Hz.
fn middle(band: usize) -> f32 {
    let mel = |hz: f32| 2595.0 * (1.0 + hz / 700.0).log10();
    let (low, high) = (mel(80.0), mel(7600.0));
    let at = low + (high - low) * (band + 1) as f32 / (BANDS + 1) as f32;
    700.0 * (10f32.powf(at / 2595.0) - 1.0)
}

/// A layer: its scales, its biases, its weights.
fn product(
    file: &mut Vec<u8>,
    out: usize,
    inputs: usize,
    bias: impl Fn(usize) -> f32,
    weight: impl Fn(usize, usize) -> i8,
) {
    file.extend((0..out).flat_map(|_| 1f32.to_le_bytes()));
    file.extend((0..out).flat_map(|o| bias(o).to_le_bytes()));
    file.extend((0..out * inputs).map(|i| weight(i / inputs, i % inputs).cast_unsigned()));
}
