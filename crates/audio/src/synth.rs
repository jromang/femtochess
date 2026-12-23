//! The cues, synthesised: a few struck tones and filtered noise, 16-bit mono.

use std::f32::consts::TAU;

use crate::Cue;

/// Peak level of every cue (-6 dBFS), so that nothing clips and the cues sound alike in loudness.
const PEAK: f32 = 0.5;
/// Fade at both ends, against clicks.
const FADE_SECONDS: f32 = 0.003;
/// How many samples a tone goes on by rotation before its sines are computed again.
const EXACT_EVERY: usize = 64;

/// A struck tone: `partials` are (frequency multiple, amplitude); the sound dies with time
/// constant `decay` seconds.
struct Tone {
    freq: f32,
    start: f32,
    length: f32,
    decay: f32,
    partials: &'static [(f32, f32)],
}

const BELL: &[(f32, f32)] = &[(1.0, 1.0), (2.0, 0.45), (3.01, 0.2), (4.2, 0.12)];
const CHIME: &[(f32, f32)] = &[(1.0, 1.0), (2.0, 0.3), (3.0, 0.1)];
const SOFT: &[(f32, f32)] = &[(1.0, 1.0), (2.0, 0.15)];
const BUZZ: &[(f32, f32)] = &[
    (1.0, 1.0),
    (3.0, 0.33),
    (5.0, 0.2),
    (7.0, 0.14),
    (9.0, 0.11),
];

fn tones(cue: Cue) -> (Vec<Tone>, Vec<f32>) {
    let t = |freq, start, length, decay, partials| Tone {
        freq,
        start,
        length,
        decay,
        partials,
    };
    match cue {
        Cue::Move => (vec![t(950.0, 0.0, 0.06, 0.012, SOFT)], vec![0.0]),
        Cue::Capture => (
            vec![
                t(950.0, 0.0, 0.06, 0.012, SOFT),
                t(620.0, 0.075, 0.07, 0.016, SOFT),
            ],
            vec![0.0, 0.075],
        ),
        Cue::Check => (
            vec![
                t(988.0, 0.0, 0.18, 0.12, CHIME),
                t(1319.0, 0.16, 0.3, 0.14, CHIME),
            ],
            Vec::new(),
        ),
        Cue::EngineMove => (vec![t(784.0, 0.0, 0.8, 0.35, BELL)], Vec::new()),
        Cue::WrongBoard => (
            // Flat, not struck: the decay is long so that the buzz holds.
            vec![
                t(196.0, 0.0, 0.17, 10.0, BUZZ),
                t(196.0, 0.25, 0.17, 10.0, BUZZ),
            ],
            Vec::new(),
        ),
        Cue::BoardFixed => (
            vec![
                t(659.0, 0.0, 0.1, 0.06, CHIME),
                t(880.0, 0.09, 0.2, 0.08, CHIME),
            ],
            Vec::new(),
        ),
        Cue::GameEnd => (
            vec![
                t(523.0, 0.0, 0.3, 0.25, CHIME),
                t(659.0, 0.14, 0.3, 0.25, CHIME),
                t(784.0, 0.28, 0.3, 0.25, CHIME),
                t(1047.0, 0.42, 0.7, 0.4, BELL),
            ],
            Vec::new(),
        ),
        Cue::NewGame => (
            vec![
                t(392.0, 0.0, 0.14, 0.1, CHIME),
                t(523.0, 0.12, 0.3, 0.15, CHIME),
            ],
            Vec::new(),
        ),
        Cue::TakeBack => (
            vec![
                t(523.0, 0.0, 0.14, 0.1, CHIME),
                t(392.0, 0.12, 0.3, 0.15, CHIME),
            ],
            Vec::new(),
        ),
    }
}

/// The cue as 16-bit mono samples at `rate` Hz.
pub fn render(cue: Cue, rate: u32) -> Vec<i16> {
    let rate_f = rate as f32;
    let (tones, knocks) = tones(cue);
    let length = tones.iter().map(|t| t.start + t.length).fold(0.0, f32::max);
    let mut out = vec![0.0f32; (length * rate_f).ceil() as usize];
    for tone in &tones {
        let first = (tone.start * rate_f) as usize;
        let n = (tone.length * rate_f) as usize;
        // A sine for each partial of each sample took 2 s of the CoreP4X's start: each goes on by
        // rotating the one before, computed again every few samples.
        let dying = (-1.0 / (rate_f * tone.decay)).exp();
        let partials = tone
            .partials
            .iter()
            .filter(|(mult, _)| tone.freq * mult < rate_f / 2.0);
        for (mult, amp) in partials {
            let pulse = TAU * tone.freq * mult;
            let (turn_sin, turn_cos) = (pulse / rate_f).sin_cos();
            let samples = out[first..].iter_mut().take(n).enumerate();
            let (mut sin, mut cos, mut level) = (0.0f32, 1.0f32, 1.0f32);
            for (i, sample) in samples {
                if i % EXACT_EVERY == 0 {
                    let time = i as f32 / rate_f;
                    (sin, cos) = (pulse * time).sin_cos();
                    level = amp * (-time / tone.decay).exp();
                }
                *sample += sin * level * fade(i, n, rate_f);
                (sin, cos) = (
                    sin * turn_cos + cos * turn_sin,
                    cos * turn_cos - sin * turn_sin,
                );
                level *= dying;
            }
        }
    }
    // A wooden knock under each piece sound: low-passed noise, very short.
    let mut seed = 0x9E37_79B9u32;
    for &start in &knocks {
        let first = (start * rate_f) as usize;
        let n = (0.03 * rate_f) as usize;
        let mut low = 0.0;
        for (i, sample) in out[first..].iter_mut().take(n).enumerate() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let white = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            low += 0.25 * (white - low);
            let time = i as f32 / rate_f;
            *sample += 1.5 * low * (-time / 0.006).exp() * fade(i, n, rate_f);
        }
    }
    let peak = out
        .iter()
        .fold(0.0f32, |m, v| m.max(v.abs()))
        .max(f32::EPSILON);
    out.iter()
        .map(|v| (v / peak * PEAK * f32::from(i16::MAX)) as i16)
        .collect()
}

/// Linear fade-in and fade-out over a few milliseconds.
fn fade(i: usize, n: usize, rate: f32) -> f32 {
    let edge = (FADE_SECONDS * rate).max(1.0);
    let from_start = i as f32 / edge;
    let to_end = (n.saturating_sub(i + 1)) as f32 / edge;
    from_start.min(to_end).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tones by rotation sound as each sine computed: within a thousandth of the full scale.
    #[test]
    fn tones_by_rotation_are_the_sines() {
        let rate = 48_000.0f32;
        for cue in [Cue::EngineMove, Cue::WrongBoard, Cue::GameEnd] {
            let (tones, knocks) = tones(cue);
            assert!(knocks.is_empty());
            let length = tones.iter().map(|t| t.start + t.length).fold(0.0, f32::max);
            let mut sines = vec![0.0f32; (length * rate).ceil() as usize];
            for tone in &tones {
                let n = (tone.length * rate) as usize;
                let first = (tone.start * rate) as usize;
                for (i, sample) in sines[first..].iter_mut().take(n).enumerate() {
                    let time = i as f32 / rate;
                    let value: f32 = tone
                        .partials
                        .iter()
                        .map(|(mult, amp)| amp * (TAU * tone.freq * mult * time).sin())
                        .sum();
                    *sample += value * (-time / tone.decay).exp() * fade(i, n, rate);
                }
            }
            let peak = sines.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let rendered = render(cue, 48_000);
            assert_eq!(rendered.len(), sines.len());
            for (i, (r, s)) in rendered.iter().zip(&sines).enumerate() {
                let expected = s / peak * PEAK * f32::from(i16::MAX);
                let off = (f32::from(*r) - expected).abs();
                assert!(off < 33.0, "{cue:?}, sample {i}: {r} for {expected}");
            }
        }
    }

    #[test]
    fn every_cue_is_short_loud_enough_and_clean_at_its_ends() {
        for rate in [16_000, 44_100, 48_000] {
            for cue in Cue::ALL {
                let s = render(cue, rate);
                let seconds = s.len() as f32 / rate as f32;
                assert!((0.05..=1.5).contains(&seconds), "{cue:?} lasts {seconds} s");
                let peak = s.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
                assert!((15_000..=16_500).contains(&peak), "{cue:?} peaks at {peak}");
                let ends = [s[0], s[s.len() - 1]];
                assert!(
                    ends.iter().all(|v| v.unsigned_abs() < 500),
                    "{cue:?} clicks: {ends:?}"
                );
                assert_eq!(s, render(cue, rate), "{cue:?} is not deterministic");
            }
        }
    }
}
