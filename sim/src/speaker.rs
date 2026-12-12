//! The PC's sound card as the board's loudspeaker.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use cpal::SampleFormat;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use femtochess_platform::AudioOut;

/// The default output, playing queued mono samples on every channel.
pub struct Speaker {
    _stream: cpal::Stream,
    queue: Arc<Mutex<VecDeque<i16>>>,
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

/// Fills an output buffer from the queue, the same sample on each channel, silence when empty.
fn fill<T: Copy + Default>(
    queue: &Mutex<VecDeque<i16>>,
    data: &mut [T],
    channels: usize,
    convert: fn(i16) -> T,
) {
    let mut queue = queue
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for frame in data.chunks_mut(channels.max(1)) {
        let value = queue.pop_front().map_or_else(T::default, convert);
        frame.fill(value);
    }
}

impl Speaker {
    pub fn open() -> Result<Speaker, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no sound output")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let config = supported.config();
        let channels = usize::from(config.channels);
        let rate = config.sample_rate;
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let shared = queue.clone();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => device.build_output_stream(
                config,
                move |data: &mut [f32], _| {
                    fill(&shared, data, channels, |s| f32::from(s) / 32768.0)
                },
                report,
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                config,
                move |data: &mut [i16], _| fill(&shared, data, channels, |s| s),
                report,
                None,
            ),
            other => return Err(format!("unsupported sample format {other:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Speaker {
            _stream: stream,
            queue,
            rate,
        })
    }
}

impl AudioOut for Speaker {
    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn play(&mut self, samples: &[i16]) {
        self.queue
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .extend(samples);
    }
}
