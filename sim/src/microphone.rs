//! The PC's microphone as the board's, for the voice commands: cpal's callback queues what it
//! hears, as one channel, until the application takes it. Or a recording heard in its place
//! (`--microphone`), from its start each time the microphone opens.

use std::path::{Path, PathBuf};
use std::time::Instant;

use cpal::SampleFormat;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use femtochess_platform::{AudioIn, Microphone};
use rtrb::{Consumer, RingBuffer};

/// What the queue holds, in seconds: the application takes it twenty times a second.
const QUEUE: u32 = 2;

/// Why the PC hears nothing.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum MicrophoneError {
    #[error("no sound input")]
    NoInput,
    #[error("unsupported sample format {0:?}")]
    Format(SampleFormat),
    #[error(transparent)]
    System(#[from] cpal::Error),
    #[error("{0}: not a WAV file of 16-bit samples")]
    Recording(PathBuf),
    #[error(transparent)]
    File(#[from] std::io::Error),
}

/// The PC's default input.
#[derive(Clone, Copy, Debug)]
pub struct PcMicrophone;

/// The input open: the callback's queue.
struct Input {
    _stream: cpal::Stream,
    heard: Consumer<f32>,
    rate: u32,
}

impl Input {
    fn open() -> Result<Input, MicrophoneError> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or(MicrophoneError::NoInput)?;
        let supported = device.default_input_config()?;
        let config = supported.config();
        let rate = config.sample_rate;
        let channels = usize::from(config.channels).max(1);
        let (mut queue, heard) = RingBuffer::new((rate * QUEUE) as usize);
        // The first channel; what the application did not take in time is lost.
        let report = |e| eprintln!("microphone: {e}");
        let stream = match supported.sample_format() {
            SampleFormat::F32 => device.build_input_stream(
                config,
                move |data: &[f32], _| {
                    for &sample in data.iter().step_by(channels) {
                        if queue.push(sample).is_err() {
                            return;
                        }
                    }
                },
                report,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                config,
                move |data: &[i16], _| {
                    for &sample in data.iter().step_by(channels) {
                        if queue.push(f32::from(sample) / 32768.0).is_err() {
                            return;
                        }
                    }
                },
                report,
                None,
            ),
            other => return Err(MicrophoneError::Format(other)),
        }?;
        stream.play()?;
        Ok(Input {
            _stream: stream,
            heard,
            rate,
        })
    }
}

impl AudioIn for Input {
    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn take(&mut self, sound: &mut Vec<f32>) {
        while let Ok(sample) = self.heard.pop() {
            sound.push(sample);
        }
    }
}

impl Microphone for PcMicrophone {
    fn open(&mut self) -> std::io::Result<Box<dyn AudioIn>> {
        let input = Input::open().map_err(std::io::Error::other)?;
        Ok(Box::new(input))
    }
}

/// A recording, heard as it was said.
#[derive(Clone, Debug)]
pub struct Recording {
    samples: Vec<f32>,
    rate: u32,
}

impl Recording {
    /// Reads a WAV file of 16-bit samples: its first channel.
    pub fn read(path: &Path) -> Result<Recording, MicrophoneError> {
        let file = std::fs::read(path)?;
        Recording::parse(&file).ok_or_else(|| MicrophoneError::Recording(path.into()))
    }

    fn parse(file: &[u8]) -> Option<Recording> {
        let mut rest = file
            .strip_prefix(b"RIFF")?
            .get(4..)?
            .strip_prefix(b"WAVE")?;
        let mut format = None;
        // The chunks: a name, a size, and so many bytes.
        while let Some((name, after)) = rest.split_first_chunk::<4>() {
            let (size, after) = after.split_first_chunk::<4>()?;
            // Some programs do not know the sound's length when they write it: all that is left.
            let size = (u32::from_le_bytes(*size) as usize).min(after.len());
            let (chunk, next) = after.split_at(size);
            match name {
                b"fmt " => {
                    let two =
                        |at: usize| Some(u16::from_le_bytes(*chunk.get(at..)?.first_chunk()?));
                    let rate = u32::from_le_bytes(*chunk.get(4..)?.first_chunk()?);
                    format = Some((two(2)?, rate, two(14)?));
                }
                b"data" => {
                    let (channels, rate, 16) = format? else {
                        return None;
                    };
                    let samples = chunk.as_chunks().0.iter().map(|&s| i16::from_le_bytes(s));
                    return Some(Recording {
                        samples: samples
                            .step_by(usize::from(channels.max(1)))
                            .map(|s| f32::from(s) / 32768.0)
                            .collect(),
                        rate,
                    });
                }
                _ => {}
            }
            rest = next.get(size % 2..)?;
        }
        None
    }
}

struct Playing {
    recording: Recording,
    since: Instant,
    taken: usize,
}

impl AudioIn for Playing {
    fn sample_rate(&self) -> u32 {
        self.recording.rate
    }

    fn take(&mut self, sound: &mut Vec<f32>) {
        let now = (self.since.elapsed().as_secs_f32() * self.recording.rate as f32) as usize;
        let samples = &self.recording.samples;
        // Silence once it is over.
        sound.extend((self.taken..now).map(|at| samples.get(at).copied().unwrap_or(0.0)));
        self.taken = now.max(self.taken);
    }
}

impl Microphone for Recording {
    fn open(&mut self) -> std::io::Result<Box<dyn AudioIn>> {
        Ok(Box::new(Playing {
            recording: self.clone(),
            since: Instant::now(),
            taken: 0,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(channels: u16, bits: u16, samples: &[i16]) -> Vec<u8> {
        let mut file = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0\x01\0".to_vec();
        file.extend(channels.to_le_bytes());
        file.extend(24_000u32.to_le_bytes());
        file.extend([0; 6]);
        file.extend(bits.to_le_bytes());
        file.extend(b"data\xff\xff\xff\xff");
        file.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        file
    }

    #[test]
    fn the_first_channel_of_a_recording() {
        let heard = Recording::parse(&wav(2, 16, &[16384, 1, -16384, 2])).expect("a recording");
        assert_eq!((heard.rate, &heard.samples[..]), (24_000, &[0.5, -0.5][..]));
        assert!(Recording::parse(&wav(1, 24, &[0; 6])).is_none());
        assert!(Recording::parse(b"RIFF").is_none());
    }
}
