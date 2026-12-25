//! The sound kept: 16 kHz, speech recognition's rate, as FLAC, lossless and half a WAV's size.

/// The rate the recordings are kept at.
pub const RATE: u32 = 16_000;
/// The samples of a FLAC frame, and each side of the resampling filter.
const BLOCK: usize = 4096;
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
                .filter_map(|(tap, i)| Some(tap * samples.get(usize::try_from(i).ok()?)?))
                .sum()
        })
        .collect()
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Writes bits, the highest first.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    held: u64,
    count: u32,
}

impl Bits {
    /// The `count` low bits of `value`, 32 at most.
    fn put(&mut self, value: u32, count: u32) {
        let mask = (1u64 << count) - 1;
        self.held = self.held << count | u64::from(value) & mask;
        self.count += count;
        while self.count >= 8 {
            self.count -= 8;
            self.bytes.push((self.held >> self.count) as u8);
        }
    }

    fn rice(&mut self, value: i32, k: u32) {
        let folded = ((value << 1) ^ (value >> 31)) as u32;
        let mut zeros = folded >> k;
        while zeros >= 31 {
            self.put(0, 31);
            zeros -= 31;
        }
        self.put(1, zeros + 1);
        self.put(folded, k);
    }

    fn align(&mut self) {
        if self.count > 0 {
            self.put(0, 8 - self.count);
        }
    }
}

fn crc8(bytes: &[u8]) -> u32 {
    let crc = bytes.iter().fold(0u8, |crc, byte| {
        (0..8).fold(crc ^ byte, |c, _| {
            c << 1 ^ if c & 0x80 != 0 { 0x07 } else { 0 }
        })
    });
    u32::from(crc)
}

fn crc16(bytes: &[u8]) -> u32 {
    let crc = bytes.iter().fold(0u16, |crc, &byte| {
        (0..8).fold(crc ^ u16::from(byte) << 8, |c, _| {
            c << 1 ^ if c & 0x8000 != 0 { 0x8005 } else { 0 }
        })
    });
    u32::from(crc)
}

/// `samples` (−1 to 1, at [`RATE`]) as a FLAC file: 16 bits, mono; each frame with the best of
/// the format's five fixed predictors, as the web page writes them (`audio.js`).
pub fn flac(samples: &[f32]) -> Vec<u8> {
    let pcm: Vec<i32> = samples
        .iter()
        .map(|x| (x.clamp(-1.0, 1.0) * 32_767.0).round() as i32)
        .collect();
    let mut head = Bits::default();
    head.put(0x664c_6143, 32); // "fLaC"
    head.put(0x80, 8); // the only block of metadata: the stream's
    head.put(34, 24);
    head.put(BLOCK as u32, 16);
    head.put(BLOCK as u32, 16);
    head.put(0, 24);
    head.put(0, 24);
    head.put(RATE, 20);
    head.put(0, 3);
    head.put(15, 5);
    head.put(0, 4);
    head.put(pcm.len() as u32, 32);
    let mut out = head.bytes;
    out.extend([0; 16]); // its MD5: unknown
    for (index, block) in pcm.chunks(BLOCK).enumerate() {
        out.extend(frame(block, index as u32));
    }
    out
}

fn frame(samples: &[i32], index: u32) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.put(0xfff8, 16);
    bits.put(0x70, 8); // the block's size after the frame's number; the stream's rate
    bits.put(0x08, 8); // mono, 16 bits
    // Its number, as UTF-8 writes a character's.
    match index {
        0..0x80 => bits.put(index, 8),
        0x80..0x800 => bits.put(0xc080 | (index >> 6) << 8 | index & 63, 16),
        _ => bits.put(
            0xe0_8080 | (index >> 12) << 16 | (index >> 6 & 63) << 8 | index & 63,
            24,
        ),
    }
    bits.put(samples.len() as u32 - 1, 16);
    bits.put(crc8(&bits.bytes), 8);
    // The predictor whose differences are the smallest.
    let sum = |values: &[i32]| {
        values
            .iter()
            .map(|x| u64::from(x.unsigned_abs()))
            .sum::<u64>()
    };
    let mut differences = samples.to_vec();
    let (mut order, mut least, mut residual) = (0, sum(samples), samples.to_vec());
    for next in 1..=4.min(samples.len() - 1) {
        for i in (next..differences.len()).rev() {
            differences[i] -= differences[i - 1];
        }
        let total = sum(&differences[next..]);
        if total < least {
            (order, least) = (next, total);
            residual.copy_from_slice(&differences);
        }
    }
    bits.put((8 | order as u32) << 1, 8);
    for &sample in &samples[..order] {
        bits.put(sample as u32, 16);
    }
    // One Rice parameter for each 256 samples of a whole block.
    let split = if samples.len() == BLOCK { 4 } else { 0 };
    bits.put(split, 6);
    for (i, part) in residual.chunks(samples.len() >> split).enumerate() {
        let part = if i == 0 { &part[order..] } else { part };
        let mean = sum(part) / part.len().max(1) as u64;
        let k = (64 - mean.leading_zeros()).min(14);
        bits.put(k, 4);
        for &value in part {
            bits.rice(value, k);
        }
    }
    bits.align();
    bits.put(crc16(&bits.bytes), 16);
    bits.bytes
}

/// Reads bits, the highest first.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// The next `count` bits, 32 at most.
    fn get(&mut self, count: usize) -> Option<u32> {
        let mut value = 0;
        for _ in 0..count {
            let byte = self.bytes.get(self.at / 8)?;
            value = value << 1 | u32::from(byte >> (7 - self.at % 8) & 1);
            self.at += 1;
        }
        Some(value)
    }

    fn zeros(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.get(1)? == 0 {
            zeros += 1;
        }
        Some(zeros)
    }
}

/// The longest recording read: two minutes, for a line of a few words.
const LONGEST: usize = RATE as usize * 120;
/// The longest file of one: samples that no predictor makes shorter, and the frames' headers.
pub(crate) const LONGEST_FILE: usize = LONGEST * 2 + LONGEST / 8;

/// The samples of a file of [`flac`]'s; `None` for another one, one cut short, or one longer than
/// any line. The arithmetic wraps: samples that a damaged file makes up may be of any size.
pub fn unflac(bytes: &[u8]) -> Option<Vec<i16>> {
    let mut bits = Reader { bytes, at: 0 };
    if bits.get(32)? != 0x664c_6143 {
        return None;
    }
    bits.at += 140; // to the number of samples: 4 bits, then 32
    bits.get(4)?;
    let total = bits.get(32)? as usize;
    bits.at += 128;
    if total > LONGEST {
        return None;
    }
    let mut out: Vec<i32> = Vec::with_capacity(total);
    while out.len() < total {
        if bits.get(32)? != 0xfff8_7008 {
            return None;
        }
        let more = match bits.get(8)? {
            0..0x80 => 0,
            0x80..0xe0 => 8,
            _ => 16,
        };
        bits.get(more)?;
        let size = bits.get(16)? as usize + 1;
        bits.get(8)?;
        let order = (bits.get(8)? >> 1 & 7) as usize;
        let start = out.len();
        for _ in 0..order {
            out.push(i32::from(bits.get(16)? as u16 as i16));
        }
        let split = bits.get(6)?;
        // Beyond, another way to write the residuals.
        if split > 15 {
            return None;
        }
        for part in 0..1usize << split {
            let k = bits.get(4)?;
            for _ in if part == 0 { order } else { 0 }..size >> split {
                let folded = bits.zeros()? << k | bits.get(k as usize)?;
                let residual = (folded >> 1) as i32 ^ -((folded & 1) as i32);
                let p = |n: usize| out[out.len() - n];
                let times = |n: i32, sample: i32| sample.wrapping_mul(n);
                let guess = match order {
                    0 => 0,
                    1 => p(1),
                    2 => times(2, p(1)).wrapping_sub(p(2)),
                    3 => times(3, p(1).wrapping_sub(p(2))).wrapping_add(p(3)),
                    4 => times(4, p(1).wrapping_add(p(3)))
                        .wrapping_sub(times(6, p(2)))
                        .wrapping_sub(p(4)),
                    _ => return None,
                };
                out.push(guess.wrapping_add(residual));
            }
        }
        if out.len() != start + size {
            return None;
        }
        bits.at = bits.at.next_multiple_of(8) + 16;
    }
    Some(out.into_iter().map(|x| x as i16).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_recording_is_no_sound_and_no_panic() {
        let voice = tone(300.0, RATE, 0.4);
        let good = flac(&voice);
        assert!(unflac(&good).is_some());
        assert_eq!(unflac(&good[..good.len() - 3]), None, "cut short");
        // The number of samples, at its most: 2^32 of them.
        let mut long = good.clone();
        long[22..26].fill(0xff);
        assert_eq!(unflac(&long), None);
        // Any byte of the first frame, any way: what comes out is as long as the file says.
        for at in 42..200 {
            for bit in 0..8 {
                let mut damaged = good.clone();
                damaged[at] ^= 1 << bit;
                damaged[at + 1..at + 9].fill(0xff);
                let read = unflac(&damaged);
                assert!(read.is_none_or(|samples| samples.len() >= voice.len()));
            }
        }
    }

    fn tone(hz: f32, rate: u32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| 0.5 * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    fn level(samples: &[f32]) -> f32 {
        femtochess_audio::listen::level(samples)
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

    #[test]
    fn flac_gives_back_every_sample() {
        let mut seed = 1u32;
        let mut noise = |level: f32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            level * (seed as f32 / u32::MAX as f32 * 2.0 - 1.0)
        };
        let voice: Vec<f32> = tone(300.0, RATE, 1.3)
            .iter()
            .map(|x| x + noise(0.01))
            .collect();
        let loud: Vec<f32> = (0..5000)
            .map(|i| if i % 3 == 0 { -1.0 } else { 1.0 })
            .collect();
        let room: Vec<f32> = (0..600_000).map(|_| noise(0.001)).collect();
        for samples in [
            voice,
            loud,
            vec![0.0; 9000],
            vec![0.5],
            vec![0.1, -0.2, 0.3],
            room,
        ] {
            let pcm: Vec<i32> = samples
                .iter()
                .map(|x| (x * 32_767.0).round() as i32)
                .collect();
            let back = unflac(&flac(&samples)).expect("read back");
            assert_eq!(back.iter().map(|&x| i32::from(x)).collect::<Vec<_>>(), pcm);
        }
        let voice = tone(300.0, RATE, 5.0);
        assert!(
            flac(&voice).len() < voice.len() * 3 / 2,
            "smaller than a WAV"
        );
    }
}
