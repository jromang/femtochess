//! The PC's sound card as the board's loudspeaker: cpal's callback takes the samples it needs
//! from what it plays (`femtochess_audio::player`'s mixer), already decoded by the voice's
//! thread, as the board's sound thread does; it never decodes.

use std::sync::{Arc, Mutex, PoisonError};

use cpal::SampleFormat;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use femtochess_platform::{AudioOut, AudioSource};

/// What the loudspeaker plays, if anything yet.
type Playing = Arc<Mutex<Option<Arc<dyn AudioSource>>>>;

/// The default output, playing a mono source on every channel.
pub(crate) struct Speaker {
    _stream: cpal::Stream,
    playing: Playing,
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

/// Fills an output buffer from the source, the same sample on each channel, silence without
/// one. `mono` is the callback's own buffer, grown to the largest buffer asked.
fn fill<T: Copy + Default>(
    playing: &Mutex<Option<Arc<dyn AudioSource>>>,
    mono: &mut Vec<i16>,
    data: &mut [T],
    channels: usize,
    convert: fn(i16) -> T,
) {
    let frames = data.len() / channels.max(1);
    if mono.len() < frames {
        mono.resize(frames, 0);
    }
    let mono = &mut mono[..frames];
    let source = playing
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    match source {
        Some(source) => {
            source.fill(mono);
        }
        None => mono.fill(0),
    }
    for (frame, &sample) in data.chunks_mut(channels.max(1)).zip(mono.iter()) {
        frame.fill(convert(sample));
    }
}

impl Speaker {
    pub(crate) fn open() -> Result<Speaker, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no sound output")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let config = supported.config();
        let channels = usize::from(config.channels);
        let rate = config.sample_rate;
        let playing: Playing = Arc::new(Mutex::new(None));
        let shared = playing.clone();
        // Room for the callback's usual buffers, so that it does not allocate.
        let mut mono = vec![0i16; 8192];
        let stream = match supported.sample_format() {
            SampleFormat::F32 => device.build_output_stream(
                config,
                move |data: &mut [f32], _| {
                    fill(&shared, &mut mono, data, channels, |s| {
                        f32::from(s) / 32768.0
                    });
                },
                report,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                config,
                move |data: &mut [i16], _| fill(&shared, &mut mono, data, channels, |s| s),
                report,
                None,
            ),
            other => return Err(format!("unsupported sample format {other:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Speaker {
            _stream: stream,
            playing,
            rate,
        })
    }
}

impl AudioOut for Speaker {
    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn play(&mut self, source: Arc<dyn AudioSource>) {
        *self.playing.lock().unwrap_or_else(PoisonError::into_inner) = Some(source);
    }
}
