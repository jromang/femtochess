//! The sound (#49): the ES8311 codec's DAC fed over I2S, the AW8737A amplifier and the 1 W
//! loudspeaker, set up as M5Stack's factory firmware sets them up, with Espressif's
//! `esp_codec_dev` (from Espressif's registry, Apache-2.0), through [`crate::ffi::audio`].
//!
//! - **The codec** ([`Codec::start`], the bring-up's step 17): I2S port 0, master, standard
//!   (Philips) format, 32-bit stereo slots, MCLK 256 × the rate; the ES8311 at 0x18 on the shared
//!   I2C bus, a slave using MCLK, its DAC only, at the factory firmware's volume. The rate is
//!   [`RATE`], 24 kHz, where the factory firmware runs at 16 kHz: the voices are Opus streams of
//!   12 kHz bandwidth (super-wideband), which `femtochess-audio` decodes straight at the
//!   speaker's rate when Opus gives it (8, 12, 16, 24 or 48 kHz); at 24 kHz nothing is resampled
//!   and nothing of the voices is lost, and the cues are rendered at it.
//! - **The loudspeaker** ([`Speaker`], the platform's [`AudioOut`]): the sound's thread takes
//!   16-bit mono samples from what the application gives it to play ([`AudioOut::play`], an
//!   [`AudioSource`]: `femtochess_audio::mixer`, the cues and the sentences the voice's
//!   thread decodes, on the second core), 256 at a time, and writes them to the codec, each sample
//!   on both channels (the ES8311 plays the left one) in the top half of a 32-bit slot, waiting
//!   while the I2S driver's DMA buffers (6 × 256 frames, 64 ms) are full: the DMA sets the pace,
//!   and a cue handed over is heard within 64 ms. When nothing is written, the DMA sends silence
//!   (its buffers cleared once sent).
//! - **The amplifier**, its enable on the I/O expander: off at the boot (step 7); switched on by
//!   the thread before a sound, never earlier than 500 ms after the codec's DAC started (the
//!   factory firmware's delay, against the noise of a DAC still settling) and [`AMPLIFIER_START`]
//!   before the sound's first sample (the AW8737A's start-up time, 40 ms by its datasheet); off
//!   after [`SILENCE_OFF`] without sound, the DAC sending silence all along, so that it neither
//!   hisses while idle nor pops (the factory firmware leaves it on once started).

use std::ffi::c_int;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use esp_idf_svc::sys::EspError;
use femtochess_platform::{AudioIn, AudioOut, AudioSource, Microphone};
use log::{debug, info, warn};

use crate::board::{self, Board};
use crate::ffi::audio;
use crate::ffi::chips::Output;
use crate::ffi::i2c::Bus;
use crate::tasks::{self, Driver};

/// The rate of the samples, in Hz: the voices' own (see the module's documentation).
pub(crate) const RATE: u32 = 24_000;
/// The output volume, 0 to 100 on `esp_codec_dev`'s default curve (−50 to 0 dB): the factory
/// firmware's (`set_volume(80.0)`).
const VOLUME: c_int = 80;
/// The microphones' gain, in dB: about the factory firmware's (27 to 33). A voice at 40 cm is
/// then some 40 dB over the room, with 7 dB to spare at its loudest (measured, #104).
pub(crate) const GAIN: f32 = 30.0;
/// The codec's I2C address (`ES8311_CODEC_DEFAULT_ADDR`, 0x30 in 8 bits).
const ADDRESS: u8 = 0x18;
/// The time between the DAC's start and the amplifier's first switching on (the factory
/// firmware's `enable_pa_after_delay(500)`).
const DAC_SETTLE: Duration = Duration::from_millis(500);
/// The time between the amplifier switched on and a sound (its start-up time, 40 ms by the
/// AW8737A's datasheet, and a margin).
const AMPLIFIER_START: Duration = Duration::from_millis(50);
/// The silence after which the amplifier is switched off.
const SILENCE_OFF: Duration = Duration::from_secs(2);
/// The frames written at a time: one DMA buffer's.
const CHUNK: usize = 256;
/// Their time, at [`RATE`].
const CHUNK_TIME: Duration = Duration::from_micros(CHUNK as u64 * 1_000_000 / RATE as u64);
/// How long the thread waits for a sound at a time, silent, before it looks again at the
/// amplifier and for a newer source.
const LOOK: Duration = Duration::from_millis(250);

/// A step of the set-up: what it does, and what to suspect when it fails (`shim.c`'s order).
const STEPS: [(&str, &str); 10] = [
    (
        "the I2S channel",
        "I2S port 0 taken, or no internal RAM for its DMA (12 KB)",
    ),
    (
        "the I2S standard mode",
        "the pins (MCLK 2, BCLK 6, WS 4, data 3) or the clock for 256 × the rate",
    ),
    ("the I2S channel's start", "the I2S driver's state"),
    ("esp_codec_dev's I2S interface", "out of memory"),
    (
        "esp_codec_dev's I2C interface",
        "the codec's device on the bus (the bus's handle)",
    ),
    (
        "the codec's identity (registers 0xFD to 0xFF)",
        "the codec does not answer at 0x18: the audio chips' power (the expander's IO1, step 7), \
         the L3B rail (step 3), its address",
    ),
    (
        "the ES8311's driver, which writes its registers",
        "the codec's I2C link (it answered its identity)",
    ),
    ("the codec device", "out of memory"),
    ("the output volume", "the codec's I2C link"),
    (
        "the codec's opening at the rate",
        "the I2S clock's reconfiguration, the ES8311's registers (its clock dividers for MCLK = \
         256 × the rate)",
    ),
];

/// Why the sound did not start, at which step (`shim.c`'s order).
#[derive(Debug)]
pub(crate) struct AudioError {
    pub step: usize,
    pub error: EspError,
}

impl std::fmt::Display for AudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match STEPS.get(self.step.wrapping_sub(1)) {
            Some((what, suspect)) => write!(f, "{what}: {} (suspect {suspect})", self.error),
            None => write!(f, "step {}: {}", self.step, self.error),
        }
    }
}

impl std::error::Error for AudioError {}

/// The codec, set up and playing silence.
#[derive(Debug)]
pub(crate) struct Codec {
    info: audio::Info,
    /// Its I2S port receives the microphones too.
    hears: bool,
    /// When its DAC started.
    started: Instant,
}

impl Codec {
    /// Whether it started with the microphones.
    pub(crate) fn hears(&self) -> bool {
        self.hears
    }

    /// Sets the codec and its I2S up (the factory firmware's `audio_system_init()` and
    /// `es8311_init()`): the I2S channel, the ES8311 on `bus`, its volume, its opening at
    /// [`RATE`]. The DMA sends silence from then on; the amplifier is left as it is (off). Call it
    /// once.
    pub(crate) fn start(bus: &Bus, microphones: bool) -> Result<Codec, AudioError> {
        let info = audio::start(bus, RATE, VOLUME, microphones).map_err(|e| AudioError {
            step: e.step as usize,
            error: e.error,
        })?;
        Ok(Codec {
            info,
            hears: microphones,
            started: Instant::now(),
        })
    }

    /// What the set-up did, for the log.
    pub(crate) fn describe(&self) -> String {
        let i = &self.info;
        let identity = if i.chip_id == [0x83, 0x11] {
            String::new()
        } else {
            " (an ES8311 reads 0x83 0x11)".to_string()
        };
        let registers = i
            .register_numbers
            .iter()
            .zip(&i.registers)
            .map(|(n, v)| format!("{n:02X}={v:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "ES8311 at 0x{:02X}, chip 0x{:02X} 0x{:02X} version 0x{:02X}{identity}; I2S 0 at {} Hz, \
             {}-bit stereo slots (Philips), MCLK {:.3} MHz (256 ×), BCLK {:.3} MHz, pins MCLK {}, \
             BCLK {}, WS {}, data {}; DMA {} × {} frames ({} ms); volume {}; registers {registers}; \
             the amplifier off until the first sound",
            i.address,
            i.chip_id[0],
            i.chip_id[1],
            i.chip_version,
            i.rate,
            i.bits,
            f64::from(i.mclk_hz) / 1e6,
            f64::from(i.bclk_hz) / 1e6,
            i.mclk_pin,
            i.bclk_pin,
            i.ws_pin,
            i.dout_pin,
            i.dma_buffers,
            i.dma_frames,
            u64::from(i.dma_buffers * i.dma_frames) * 1000 / u64::from(i.rate.max(1)),
            i.volume,
        )
    }
}

/// The microphones (#104): the ES7210's MIC1 and MIC2, read by a thread of their own until they
/// are dropped.
#[derive(Debug)]
pub(crate) struct Microphones {
    /// The frames as they come, MIC1 then MIC2, 256 at a time.
    pub blocks: Receiver<Vec<[i32; 2]>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Switched off as the last to have them goes: here, once the thread has ended.
    _port: Arc<audio::Microphones>,
}

impl Microphones {
    /// Switches them on, at [`GAIN`]; an error if the codec was not started with them.
    pub(crate) fn start(bus: &Bus) -> Result<Microphones, crate::Error> {
        let port = Arc::new(audio::Microphones::start(bus, RATE, GAIN)?);
        let read = Arc::clone(&port);
        let (sent, blocks) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = tasks::spawn(
            Driver::Microphones,
            Box::new(move || {
                let mut failed = false;
                while !stopped.load(Ordering::Relaxed) {
                    let mut block = vec![[0i32; 2]; CHUNK];
                    match read.read(&mut block) {
                        Ok(()) if sent.send(block).is_err() => break,
                        Ok(()) => failed = false,
                        Err(e) => {
                            if !std::mem::replace(&mut failed, true) {
                                warn!("microphones: a read failed ({e})");
                            }
                            std::thread::sleep(CHUNK_TIME);
                        }
                    }
                }
            }),
        )?;
        Ok(Microphones {
            blocks,
            stop,
            thread: Some(thread),
            _port: port,
        })
    }
}

impl Drop for Microphones {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The microphones, for the application, which opens them while it listens to the player: their
/// thread and its 4 KB of internal RAM are there only then.
#[derive(Debug)]
pub(crate) struct OnDemand {
    pub bus: &'static Bus,
}

impl Microphone for OnDemand {
    fn open(&mut self) -> std::io::Result<Box<dyn AudioIn>> {
        let open =
            Microphones::start(self.bus).map_err(|e| std::io::Error::other(e.to_string()))?;
        Ok(Box::new(open))
    }
}

impl AudioIn for Microphones {
    fn sample_rate(&self) -> u32 {
        RATE
    }

    fn take(&mut self, sound: &mut Vec<f32>) {
        for block in self.blocks.try_iter() {
            sound.extend(block.iter().map(voice));
        }
    }
}

/// A frame's voice, from −1 to 1: MIC2's, a little quieter than MIC1 (2 dB, measured).
pub(crate) fn voice(frame: &[i32; 2]) -> f32 {
    frame[1] as f32 / 2f32.powi(31)
}

/// The bring-up's step 17: the codec and its I2S. Logs what it did; `None` when it could not
/// start (the application is then silent, the boot goes on).
pub(crate) fn bring_up(board: &Board, microphones: bool) -> Option<Codec> {
    const WHAT: &str = "sound (ES8311, I2S)";
    let Some(bus) = board.i2c() else {
        board::skipped(17, WHAT, "no I2C bus");
        return None;
    };
    if board.amplifier().is_none() {
        board::skipped(
            17,
            WHAT,
            "no expander: the audio chips have no power, the amplifier no enable",
        );
        return None;
    }
    match Codec::start(bus, microphones) {
        Ok(codec) => {
            board::step(17, WHAT, codec.describe());
            Some(codec)
        }
        Err(e) => {
            let scanned = match board.answered(ADDRESS) {
                Some(false) => format!("; 0x{ADDRESS:02X} did not answer step 10's scan"),
                Some(true) => format!("; 0x{ADDRESS:02X} answered step 10's scan"),
                None => String::new(),
            };
            board::failed(17, WHAT, format!("{e}{scanned}"));
            None
        }
    }
}

/// The loudspeaker: the sound's thread, given what it plays through a channel.
#[derive(Debug)]
pub(crate) struct Speaker {
    sources: Sender<Box<dyn AudioSource>>,
    _thread: JoinHandle<()>,
}

impl Speaker {
    /// Starts the sound's thread on `codec`, switching `amplifier`; it plays nothing until it is
    /// given a source.
    pub(crate) fn start(codec: Codec, amplifier: Option<Output>) -> std::io::Result<Speaker> {
        let (sources, given) = mpsc::channel();
        let thread = tasks::spawn(
            Driver::Sound,
            Box::new(move || play(&codec, amplifier, &given)),
        )?;
        Ok(Speaker {
            sources,
            _thread: thread,
        })
    }
}

impl AudioOut for Speaker {
    fn sample_rate(&self) -> u32 {
        RATE
    }

    fn play(&mut self, source: Box<dyn AudioSource>) {
        if self.sources.send(source).is_err() {
            warn!("sound: its thread has stopped");
        }
    }
}

/// Switches the amplifier, logging the first switch each way and every failure.
struct Amplifier {
    output: Option<Output>,
    on: bool,
    switched_on: bool,
    switched_off: bool,
}

impl Amplifier {
    fn set(&mut self, on: bool, started: Instant) {
        self.on = on;
        let Some(output) = self.output else {
            return;
        };
        match output.set(on) {
            Ok(()) if on && !self.switched_on => {
                self.switched_on = true;
                info!(
                    "sound: the amplifier switched on for the first sound, {} ms after the \
                     codec's start",
                    started.elapsed().as_millis()
                );
            }
            Ok(()) if !on && !self.switched_off => {
                self.switched_off = true;
                info!(
                    "sound: the amplifier switched off after {} s of silence",
                    SILENCE_OFF.as_secs()
                );
            }
            Ok(()) => debug!("sound: the amplifier {}", if on { "on" } else { "off" }),
            Err(e) => warn!(
                "sound: the amplifier could not be switched {}: {e}",
                if on { "on" } else { "off" }
            ),
        }
    }
}

/// The sound's thread: plays what the latest source gives, the amplifier switched on before a
/// sound and off after a silence, until the loudspeaker is dropped.
fn play(codec: &Codec, amplifier: Option<Output>, sources: &Receiver<Box<dyn AudioSource>>) {
    let mut amplifier = Amplifier {
        output: amplifier,
        on: false,
        switched_on: false,
        switched_off: false,
    };
    let mut samples = [0i16; CHUNK];
    let mut frames = [[0i32; 2]; CHUNK];
    let Ok(mut source) = sources.recv() else {
        return;
    };
    let mut silent_since = Instant::now();
    loop {
        // A newer source takes over; the loudspeaker dropped ends the thread.
        match sources.try_recv() {
            Ok(newer) => source = newer,
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => break,
        }
        if !source.wait(LOOK) {
            if amplifier.on && silent_since.elapsed() >= SILENCE_OFF {
                amplifier.set(false, codec.started);
            }
            continue;
        }
        if !amplifier.on {
            if let Some(wait) = DAC_SETTLE.checked_sub(codec.started.elapsed()) {
                std::thread::sleep(wait);
            }
            amplifier.set(true, codec.started);
            std::thread::sleep(AMPLIFIER_START);
        }
        // Written as long as something is to come: what the voice has not decoded yet goes out
        // as silence, at the DMA's pace.
        let mut failed = false;
        loop {
            let more = source.fill(&mut samples);
            for (frame, &sample) in frames.iter_mut().zip(&samples) {
                let value = i32::from(sample) << 16;
                *frame = [value, value];
            }
            if let Err(e) = audio::write(&mut frames) {
                if !failed {
                    warn!("sound: a write to the codec failed ({e}); the sound goes on unheard");
                    failed = true;
                }
                // At the sound's pace still, not faster.
                std::thread::sleep(CHUNK_TIME);
            }
            if !more {
                break;
            }
        }
        silent_since = Instant::now();
    }
    amplifier.set(false, codec.started);
}

/// The test sound (the `test-sound` feature): an A (440 Hz) for 600 ms, faded in and out over
/// 10 ms, at half the full scale. A tuner should read A4: another note means another rate than
/// [`RATE`] (D4, 293 Hz, at 16 kHz; A5 at 48 kHz).
#[cfg(feature = "test-sound")]
pub(crate) fn test_tone() -> Vec<i16> {
    let rate = RATE as f32;
    let length = RATE as usize * 600 / 1000;
    let fade = RATE as usize / 100;
    (0..length)
        .map(|i| {
            let envelope = (i.min(length - 1 - i).min(fade) as f32) / fade as f32;
            let phase = std::f32::consts::TAU * 440.0 * i as f32 / rate;
            (phase.sin() * envelope * 16_384.0) as i16
        })
        .collect()
}
