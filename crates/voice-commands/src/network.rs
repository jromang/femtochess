//! The network: which word has just ended, every 30 ms. Causal convolutions, one weight a channel
//! along time and full products across the channels, these in int8 by the kernels of
//! [`femtochess_nn::int8`]. `tools/voice-commands/train.py` trains it and writes its file.

use std::io::Read;

use femtochess_bounded::{Bytes, read_whole};
use femtochess_nn::Matrix;
use femtochess_nn::int8::{Activations, Kernels, PackedI8, Sums, kernels};

use crate::bands::BANDS;

/// The first bytes of a network's file, with its version.
const MAGIC: [u8; 4] = *b"FVC1";
/// The largest file, and the largest shapes, that are read.
const LARGEST: usize = 2 << 20;
const WIDEST: usize = 512;
const DEEPEST: usize = 32;
/// The moments that a layer hears along time, and the first one, of which one in [`STRIDE`] goes on.
const KERNEL: usize = 9;
const FIRST: usize = 5;
const STRIDE: usize = 3;
/// After the phrase, in moments: the network answers a little late.
const TAIL: usize = 30;

/// Why a network's file is refused.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error(transparent)]
    Data(#[from] femtochess_bounded::Error),
    #[error("not a voice commands' network of this version")]
    Format,
    /// Its language, by its code.
    #[error("the network of another language: {0}")]
    Language(String),
    #[error("a shape out of range: {what} {size}")]
    Shape { what: &'static str, size: usize },
    /// The network was not taught a word that the phrases need.
    #[error("the network does not know \"{0}\"")]
    Word(String),
}

/// A layer along time: each channel hears its own past.
struct Along {
    dilation: usize,
    /// [`KERNEL`] rows of a weight a channel, the oldest moment first.
    weights: Vec<f32>,
    bias: Vec<f32>,
}

struct Block {
    along: Along,
    across: PackedI8,
}

/// A language's network.
pub struct Network {
    language: String,
    /// What it tells apart; the first is "none".
    tokens: Vec<String>,
    first: PackedI8,
    blocks: Vec<Block>,
    last: PackedI8,
}

impl std::fmt::Debug for Network {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Network")
            .field("language", &self.language)
            .field("tokens", &self.tokens.len())
            .field("blocks", &self.blocks.len())
            .finish_non_exhaustive()
    }
}

/// What the network told of a phrase: for each step, how likely each token is.
#[derive(Clone, Debug)]
pub struct Told {
    pub(crate) tokens: usize,
    pub(crate) likely: Vec<f32>,
}

impl Told {
    /// The steps, each with its tokens' probabilities.
    pub(crate) fn steps(&self) -> impl Iterator<Item = &[f32]> {
        self.likely.chunks_exact(self.tokens)
    }
}

impl Network {
    /// Reads a network's file.
    pub fn read(source: impl Read) -> Result<Network, Error> {
        let file = read_whole(source, "a voice commands' network", LARGEST)?;
        let mut file = Bytes::new(&file);
        if file.array()? != MAGIC {
            return Err(Error::Format);
        }
        let language = text(&mut file)?;
        let count = within("tokens", file.u8()?.into(), 2, 255)?;
        let tokens = (0..count)
            .map(|_| text(&mut file))
            .collect::<Result<Vec<_>, _>>()?;
        let width = within("width", file.u16()?.into(), 1, WIDEST)?;
        let depth = within("depth", file.u8()?.into(), 1, DEEPEST)?;
        let dilations = file.take(depth)?;
        let first = product(&mut file, width, FIRST * BANDS)?;
        let mut blocks = Vec::with_capacity(depth);
        for &dilation in dilations {
            let along = Along {
                dilation: within("dilation", dilation.into(), 1, 16)?,
                weights: numbers(&mut file, KERNEL * width)?,
                bias: numbers(&mut file, width)?,
            };
            blocks.push(Block {
                along,
                across: product(&mut file, width, width)?,
            });
        }
        let last = product(&mut file, count, width)?;
        if !file.is_empty() {
            return Err(Error::Format);
        }
        Ok(Network {
            language,
            tokens,
            first,
            blocks,
            last,
        })
    }

    /// Its language's code.
    pub fn language(&self) -> &str {
        &self.language
    }

    pub(crate) fn tokens(&self) -> &[String] {
        &self.tokens
    }

    /// Listens to a phrase's `bands` ([`crate::bands::hear`]).
    pub fn listen(&self, bands: &[f32]) -> Told {
        let kernels = kernels();
        let steps = (bands.len() / BANDS + TAIL - 1) / STRIDE + 1;
        let width = self.first.out();
        let mut pass = Pass {
            kernels: &kernels,
            quantized: Activations::with_capacity(steps, self.first.inputs()),
            sums: vec![Sums::default(); steps],
        };
        let mut x = vec![0.0; steps * width];
        pass.product(&self.first, &windows(bands, steps), &mut x);
        positive(&mut x);
        let (mut heard, mut mixed) = (x.clone(), x.clone());
        for block in &self.blocks {
            block.along.hear(&x, &mut heard);
            pass.product(&block.across, &heard, &mut mixed);
            for (x, mixed) in x.iter_mut().zip(&mixed) {
                *x += mixed.max(0.0);
            }
        }
        let tokens = self.last.out();
        let mut likely = vec![0.0; steps * tokens];
        pass.product(&self.last, &x, &mut likely);
        likely.chunks_exact_mut(tokens).for_each(softmax);
        Told { tokens, likely }
    }
}

/// What the products of a pass share.
struct Pass<'a> {
    kernels: &'a Kernels,
    quantized: Activations,
    sums: Vec<Sums>,
}

impl Pass<'_> {
    fn product(&mut self, layer: &PackedI8, x: &[f32], y: &mut [f32]) {
        self.quantized
            .quantize(self.kernels, Matrix::new(x, layer.inputs()));
        layer.apply(self.kernels, &self.quantized, y, &mut self.sums);
    }
}

/// For each step, the moments that the first layer hears, the last of them now; nothing before the
/// phrase nor after it.
fn windows(bands: &[f32], steps: usize) -> Vec<f32> {
    let mut out = vec![0.0; steps * FIRST * BANDS];
    for (step, window) in out
        .as_chunks_mut::<{ FIRST * BANDS }>()
        .0
        .iter_mut()
        .enumerate()
    {
        for (k, moment) in window.as_chunks_mut::<BANDS>().0.iter_mut().enumerate() {
            let at = (step * STRIDE + k + 1).checked_sub(FIRST);
            if let Some(heard) = at.and_then(|at| bands.get(at * BANDS..(at + 1) * BANDS)) {
                moment.copy_from_slice(heard);
            }
        }
    }
    out
}

impl Along {
    /// `y`: what each channel hears of its past in `x`, what is under zero left out.
    fn hear(&self, x: &[f32], y: &mut [f32]) {
        let width = self.bias.len();
        for (step, y) in y.chunks_exact_mut(width).enumerate() {
            y.copy_from_slice(&self.bias);
            for (k, weights) in self.weights.chunks_exact(width).enumerate() {
                let Some(at) = step.checked_sub((KERNEL - 1 - k) * self.dilation) else {
                    continue;
                };
                for ((y, w), x) in y.iter_mut().zip(weights).zip(&x[at * width..]) {
                    *y += w * x;
                }
            }
            positive(y);
        }
    }
}

fn softmax(x: &mut [f32]) {
    let most = x.iter().copied().fold(f32::MIN, f32::max);
    let mut sum = 0.0;
    for x in &mut *x {
        *x = (*x - most).exp();
        sum += *x;
    }
    for x in x {
        *x /= sum;
    }
}

/// What is under zero brought to it.
fn positive(x: &mut [f32]) {
    for x in x {
        *x = x.max(0.0);
    }
}

/// `size`, when it is between `least` and `most`.
fn within(what: &'static str, size: usize, least: usize, most: usize) -> Result<usize, Error> {
    if (least..=most).contains(&size) {
        Ok(size)
    } else {
        Err(Error::Shape { what, size })
    }
}

fn text(file: &mut Bytes) -> Result<String, Error> {
    let size = file.u8()?;
    let text = file.take(size.into())?;
    String::from_utf8(text.to_vec()).map_err(|_| Error::Format)
}

fn numbers(file: &mut Bytes, count: usize) -> Result<Vec<f32>, Error> {
    let numbers: Vec<f32> = file
        .take(count * 4)?
        .as_chunks()
        .0
        .iter()
        .map(|&bytes| f32::from_le_bytes(bytes))
        .collect();
    if numbers.iter().all(|x| x.is_finite()) {
        Ok(numbers)
    } else {
        Err(Error::Format)
    }
}

/// A product's layer: a scale and a bias an output, then the weights, output by output.
fn product(file: &mut Bytes, out: usize, inputs: usize) -> Result<PackedI8, Error> {
    let scales = numbers(file, out)?;
    let bias = numbers(file, out)?;
    let weights = file.take(out * inputs)?;
    Ok(PackedI8::from_quantized(
        out,
        inputs,
        |o, k| weights[o * inputs + k].cast_signed(),
        scales,
        Some(bias),
    ))
}
