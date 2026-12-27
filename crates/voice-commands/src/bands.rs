//! The sound as the network hears it: 40 bands of the voice's spectrum every 10 ms, from 0 (too
//! faint beside the loudest of the phrase) to about 1 (the loudest). It is what the training's
//! `hear` computes (`tools/voice-commands/train.py`), and must stay so.

use std::f32::consts::{PI, TAU};

use crate::RATE;

/// The bands of a moment.
pub const BANDS: usize = 40;
/// Between two moments, and the sound that each hears, in samples.
const HOP: usize = 160;
const WINDOW: usize = 400;
/// The Fourier transform's length.
const SIZE: usize = 512;
/// What lies this far under the loudest of the phrase is not heard, in tens of dB.
const DEPTH: f32 = 3.5;
/// The bands' limits, in Hz.
const LOWEST: f32 = 80.0;
const HIGHEST: f32 = 7600.0;

/// The bands of a phrase at [`RATE`], [`BANDS`] values a moment.
pub fn hear(sound: &[f32]) -> Vec<f32> {
    let bands = Filters::new();
    let transform = Transform::new();
    // Each moment is in the middle of the sound that it hears.
    let moments = sound.len() / HOP + 1;
    let mut out = vec![0.0; moments * BANDS];
    let mut powers = [[0.0; SIZE / 2 + 1]; 2];
    for (pair, levels) in out.chunks_mut(2 * BANDS).enumerate() {
        let start = |n: usize| (2 * pair + n) * HOP;
        transform.powers(sound, [start(0), start(1)], &mut powers);
        for (level, power) in levels.as_chunks_mut::<BANDS>().0.iter_mut().zip(&powers) {
            bands.levels(power, level);
        }
    }
    level(&mut out);
    out
}

/// Brings levels to what the network hears, by the loudest of the phrase.
fn level(levels: &mut [f32]) {
    let mut loudest: Vec<f32> = levels
        .as_chunks::<BANDS>()
        .0
        .iter()
        .map(|bands| bands.iter().copied().fold(f32::MIN, f32::max))
        .collect();
    loudest.sort_by(f32::total_cmp);
    let loudest = percentile(&loudest, 0.98);
    for x in levels {
        *x = ((*x - loudest) / DEPTH + 1.0).clamp(0.0, 1.2);
    }
}

/// The value that `part` of these `sorted` ones are under, between the two nearest.
fn percentile(sorted: &[f32], part: f32) -> f32 {
    let at = part * sorted.len().saturating_sub(1) as f32;
    let (low, high) = (at.floor(), at.ceil());
    let value = |i: f32| sorted.get(i as usize).copied().unwrap_or(0.0);
    value(low) + (value(high) - value(low)) * (at - low)
}

/// The triangles that gather a spectrum into bands, evenly spread on the mel scale.
struct Filters {
    /// For each band, its first line of the spectrum and the weights from there.
    bands: Vec<(usize, Vec<f32>)>,
}

impl Filters {
    fn new() -> Filters {
        let mel = |hz: f32| 2595.0 * (1.0 + hz / 700.0).log10();
        let hz = |mel: f32| 700.0 * (10f32.powf(mel / 2595.0) - 1.0);
        let (low, high) = (mel(LOWEST), mel(HIGHEST));
        let edge = |i: usize| hz(low + (high - low) * i as f32 / (BANDS + 1) as f32);
        let line = |k: usize| k as f32 * RATE as f32 / SIZE as f32;
        let bands = (0..BANDS)
            .map(|band| {
                let (from, middle, to) = (edge(band), edge(band + 1), edge(band + 2));
                let first = (0..SIZE / 2).find(|&k| line(k) > from).unwrap_or(0);
                let weights = (first..=SIZE / 2)
                    .map(line)
                    .take_while(|&f| f < to)
                    .map(|f| ((f - from) / (middle - from)).min((to - f) / (to - middle)))
                    .collect();
                (first, weights)
            })
            .collect();
        Filters { bands }
    }

    /// The logarithm of what each band holds.
    fn levels(&self, power: &[f32; SIZE / 2 + 1], levels: &mut [f32]) {
        for (level, (first, weights)) in levels.iter_mut().zip(&self.bands) {
            let sum: f32 = weights
                .iter()
                .zip(&power[*first..])
                .map(|(w, p)| w * p)
                .sum();
            *level = (sum + 1e-10).log10();
        }
    }
}

/// A Fourier transform of [`SIZE`] complex numbers, by halves.
struct Transform {
    window: [f32; WINDOW],
    /// `exp(−2πik/SIZE)`, for the first half of the circle.
    turns: [(f32, f32); SIZE / 2],
}

impl Transform {
    fn new() -> Transform {
        Transform {
            window: std::array::from_fn(|i| {
                0.5 - 0.5 * (TAU * i as f32 / (WINDOW - 1) as f32).cos()
            }),
            turns: std::array::from_fn(|k| {
                let angle = -2.0 * PI * k as f32 / SIZE as f32;
                (angle.cos(), angle.sin())
            }),
        }
    }

    /// The spectra of the sound at two moments, given by their middles. One transform is enough
    /// for both, one as the real part and the other as the imaginary one: the spectrum of a real
    /// sound is symmetrical, which tells them apart.
    fn powers(&self, sound: &[f32], middles: [usize; 2], out: &mut [[f32; SIZE / 2 + 1]; 2]) {
        let sample = |middle: usize, i: usize| {
            let at = (middle + i).checked_sub(WINDOW / 2);
            at.and_then(|at| sound.get(at)).copied().unwrap_or(0.0)
        };
        let mut z = [(0.0, 0.0); SIZE];
        for (i, w) in self.window.iter().enumerate() {
            z[i] = (w * sample(middles[0], i), w * sample(middles[1], i));
        }
        self.run(&mut z);
        let [first, second] = out;
        for k in 0..=SIZE / 2 {
            let ((a, b), (c, d)) = (z[k], z[(SIZE - k) % SIZE]);
            first[k] = ((a + c).powi(2) + (b - d).powi(2)) / 4.0;
            second[k] = ((b + d).powi(2) + (c - a).powi(2)) / 4.0;
        }
    }

    fn run(&self, z: &mut [(f32, f32); SIZE]) {
        let bits = SIZE.trailing_zeros();
        for i in 0..SIZE {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                z.swap(i, j);
            }
        }
        let mut half = 1;
        while half < SIZE {
            let step = SIZE / 2 / half;
            for group in z.chunks_exact_mut(2 * half) {
                let (low, high) = group.split_at_mut(half);
                for (k, (a, b)) in low.iter_mut().zip(high).enumerate() {
                    let (c, s) = self.turns[k * step];
                    let turned = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                    *b = (a.0 - turned.0, a.1 - turned.1);
                    *a = (a.0 + turned.0, a.1 + turned.1);
                }
            }
            half *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, level: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|i| level * (TAU * hz * i as f32 / RATE as f32).sin())
            .collect()
    }

    /// The band where each moment is the loudest.
    fn loudest(bands: &[f32]) -> Vec<usize> {
        let place = |moment: &[f32]| {
            let best = moment.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1));
            best.expect("40 bands").0
        };
        bands
            .as_chunks::<BANDS>()
            .0
            .iter()
            .map(|m| place(m))
            .collect()
    }

    #[test]
    fn a_tone_is_heard_in_its_band() {
        for (hz, band) in [(300.0, 3), (1200.0, 14), (4000.0, 30)] {
            let heard = hear(&tone(hz, 0.3, 8000));
            assert_eq!(heard.len(), 51 * BANDS);
            let places = loudest(&heard);
            assert!(places[2..48].iter().all(|&p| p == band), "{hz}: {places:?}");
        }
    }

    #[test]
    fn how_loud_the_phrase_is_does_not_count() {
        let (loud, faint) = (
            hear(&tone(500.0, 0.5, 4000)),
            hear(&tone(500.0, 0.005, 4000)),
        );
        for (a, b) in loud.iter().zip(&faint) {
            assert!((a - b).abs() < 0.01, "{a} {b}");
        }
        assert!(hear(&[]).iter().all(|x| x.is_finite()));
    }

    /// Two moments share a transform: neither may leak into the other.
    #[test]
    fn a_silence_beside_a_voice_stays_silent() {
        let mut sound = vec![0.0; 1600];
        sound.extend(tone(700.0, 0.5, 1600));
        let heard = hear(&sound);
        // The seventh moment ends just before the tone does start.
        assert!(heard[..8 * BANDS].iter().all(|&x| x == 0.0));
        assert!(heard[12 * BANDS..13 * BANDS].iter().any(|&x| x > 0.9));
    }

    /// Made by the training's `hear` (`train.py`), from the same sound.
    #[test]
    fn the_same_as_in_the_training() {
        let sound: Vec<f32> = tone(220.0, 0.3, 3200)
            .iter()
            .zip(tone(1870.0, 0.05, 3200))
            .enumerate()
            .map(|(i, (a, b))| (a + b) * i as f32 / 3200.0)
            .collect();
        let expected: Vec<f32> = include_str!("../tests/bands.txt")
            .split_whitespace()
            .map(|x| x.parse().expect("a number"))
            .collect();
        let heard = hear(&sound);
        assert_eq!(heard.len(), expected.len());
        for (i, (a, b)) in heard.iter().zip(&expected).enumerate() {
            assert!(
                (a - b).abs() < 0.002,
                "moment {}, band {}: {a} {b}",
                i / BANDS,
                i % BANDS
            );
        }
    }
}
