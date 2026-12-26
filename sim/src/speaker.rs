//! The PC's sound card as the board's loudspeaker: cpal's callback takes the samples it needs
//! from what it plays (`femtochess_audio::mixer`), already decoded by the voice's thread, as the
//! board's sound thread does.

use cpal::SampleFormat;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use femtochess_platform::{AudioOut, AudioSource};
use rtrb::{Consumer, Producer, RingBuffer};

type Source = Box<dyn AudioSource>;

/// The sources on their way to the callback, or back from it.
const SOURCES: usize = 4;

/// The callback's own buffer, in samples.
const CHUNK: usize = 1024;

/// Why the PC plays nothing.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SpeakerError {
    #[error("no sound output")]
    NoOutput,
    #[error("unsupported sample format {0:?}")]
    Format(SampleFormat),
    #[error(transparent)]
    System(#[from] cpal::Error),
}

/// The default output, playing a mono source on every channel.
pub struct Speaker {
    _stream: cpal::Stream,
    /// What to play, for the callback; and what it does not play any more, freed here.
    sources: Producer<Source>,
    replaced: Consumer<Source>,
    rate: u32,
}

impl std::fmt::Debug for Speaker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Speaker")
            .field("rate", &self.rate)
            .finish_non_exhaustive()
    }
}

fn report(e: cpal::Error) {
    eprintln!("sound: {e}");
}

/// The callback's side: it takes no lock, and neither allocates nor frees.
struct Playing {
    sources: Consumer<Source>,
    replaced: Producer<Source>,
    source: Option<Source>,
    mono: [i16; CHUNK],
    channels: usize,
}

impl Playing {
    /// Fills an output buffer from the source, the same sample on each channel, silence without
    /// one.
    fn fill<T: Copy>(&mut self, data: &mut [T], convert: fn(i16) -> T) {
        while !self.replaced.is_full()
            && let Ok(newer) = self.sources.pop()
        {
            if let Some(before) = self.source.replace(newer) {
                // There is room for it: this side alone fills that queue.
                let _ = self.replaced.push(before);
            }
        }
        for data in data.chunks_mut(self.channels * CHUNK) {
            let mono = &mut self.mono[..data.len().div_ceil(self.channels)];
            match &mut self.source {
                Some(source) => {
                    source.fill(mono);
                }
                None => mono.fill(0),
            }
            for (frame, &sample) in data.chunks_mut(self.channels).zip(mono.iter()) {
                frame.fill(convert(sample));
            }
        }
    }
}

impl Speaker {
    pub fn open() -> Result<Speaker, SpeakerError> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or(SpeakerError::NoOutput)?;
        let supported = device.default_output_config()?;
        let config = supported.config();
        let rate = config.sample_rate;
        let (sources, to_play) = RingBuffer::new(SOURCES);
        let (give_back, replaced) = RingBuffer::new(SOURCES);
        let mut playing = Playing {
            sources: to_play,
            replaced: give_back,
            source: None,
            mono: [0; CHUNK],
            channels: usize::from(config.channels).max(1),
        };
        let stream = match supported.sample_format() {
            SampleFormat::F32 => device.build_output_stream(
                config,
                move |data: &mut [f32], _| playing.fill(data, |s| f32::from(s) / 32768.0),
                report,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                config,
                move |data: &mut [i16], _| playing.fill(data, |s| s),
                report,
                None,
            ),
            other => return Err(SpeakerError::Format(other)),
        }?;
        stream.play()?;
        Ok(Speaker {
            _stream: stream,
            sources,
            replaced,
            rate,
        })
    }
}

impl AudioOut for Speaker {
    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn play(&mut self, source: Source) {
        while self.replaced.pop().is_ok() {}
        if self.sources.push(source).is_err() {
            eprintln!("sound: the sound card takes nothing: what comes next is not heard");
        }
    }
}
