//! A sound brought to another rate.

/// Each side of the filter, in samples of the lower rate.
const TAPS: isize = 24;

/// `samples` at `from` Hz, brought to `to`: a windowed sinc that keeps what is under 0.46 of the
/// lower rate, 7.4 kHz at 16. The two rates' ratio is simple (16, 24, 32, 48 kHz).
pub fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return samples.to_vec();
    }
    let divisor = gcd(from, to);
    let (up, down) = ((to / divisor) as usize, (from / divisor) as usize);
    // The filter at each of the places an output falls between two inputs.
    let width = TAPS as f32 * from as f32 / from.min(to) as f32;
    let reach = width.ceil() as isize;
    let cutoff = 0.925 * from.min(to) as f32 / from as f32;
    let phases: Vec<Vec<f32>> = (0..up)
        .map(|phase| {
            let offset = phase as f32 / up as f32;
            let taps: Vec<f32> = (-reach..=reach)
                .map(|k| {
                    let x = k as f32 - offset;
                    let window = if x.abs() < width {
                        (std::f32::consts::FRAC_PI_2 * x / width).cos().powi(2)
                    } else {
                        0.0
                    };
                    let angle = std::f32::consts::PI * cutoff * x;
                    let sinc = if angle.abs() < 1e-6 {
                        1.0
                    } else {
                        angle.sin() / angle
                    };
                    sinc * window
                })
                .collect();
            let sum: f32 = taps.iter().sum();
            taps.iter().map(|t| t / sum).collect()
        })
        .collect();
    (0..samples.len() * up / down)
        .map(|n| {
            let at = n * down;
            let (whole, phase) = ((at / up) as isize, at % up);
            phases[phase]
                .iter()
                .zip(whole - reach..)
                // Nothing before the first sample, nor after the last.
                .filter_map(|(tap, i)| {
                    let at = usize::try_from(i).unwrap_or(usize::MAX);
                    samples.get(at).map(|sample| tap * sample)
                })
                .sum()
        })
        .collect()
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RATE;

    fn tone(hz: f32, rate: u32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| 0.5 * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    /// In dBFS.
    fn level(samples: &[f32]) -> f32 {
        let power: f32 = samples.iter().map(|x| x * x).sum();
        10.0 * (power / samples.len() as f32 + 1e-12).log10()
    }

    #[test]
    fn resampling_keeps_the_voice_and_drops_what_is_above() {
        for from in [24_000, 48_000] {
            let low = resample(&tone(1000.0, from, 0.5), from, RATE);
            assert_eq!(low.len(), 8000);
            let expected = tone(1000.0, RATE, 0.5);
            for (a, b) in low.iter().zip(&expected).skip(100).take(7800) {
                assert!((a - b).abs() < 0.003, "{a} {b}");
            }
            let high = resample(&tone(10_000.0, from, 0.5), from, RATE);
            assert!(
                level(&high[100..7900]) < -60.0,
                "{}",
                level(&high[100..7900])
            );
        }
        assert_eq!(resample(&[0.1, 0.2], RATE, RATE), [0.1, 0.2]);
    }
}
