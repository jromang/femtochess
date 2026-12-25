//! `femtochess-voice OUT LANGUAGE [READING]`: "Lend your voice" (#104) without a board. A reader
//! who answers, reads, pauses and ends; each new screen saved in OUT as a PPM image, and the
//! archive in OUT/voice. READING is a folder of WAV files, one a line (24 kHz, 24 bits, two
//! channels, the second one heard); without it, a tone is read.

use std::path::{Path, PathBuf};
use std::time::Duration;

use femtochess_ui::platform::{self, Rgb565Pixel, SoftwarePlatform};
use femtochess_ui::slint::ComponentHandle;
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH};
use femtochess_ui_model::{Language, View, VoiceTouch};
use femtochess_voice_recorder::{Config, Recorder};

const RATE: u32 = 24_000;

type Error = Box<dyn std::error::Error>;

struct Demo {
    recorder: Recorder,
    screen: Screen,
    out: PathBuf,
    now: Duration,
    saved: usize,
}

impl Demo {
    fn save(&mut self, name: &str) -> Result<(), Error> {
        self.screen
            .show(View::Voice(Box::new(self.recorder.view())));
        let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];
        platform::render(self.screen.window().window(), &mut frame);
        let mut image = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
        for Rgb565Pixel(p) in frame {
            image.extend([(p >> 11 << 3) as u8, (p >> 5 << 2) as u8, (p << 3) as u8]);
        }
        self.saved += 1;
        std::fs::write(
            self.out.join(format!("{:02}-{name}.ppm", self.saved)),
            image,
        )?;
        Ok(())
    }

    fn touch(&mut self, touch: VoiceTouch) {
        self.recorder.touch(touch, self.now);
    }

    /// A part heard again, then approved.
    fn review(&mut self) -> Result<(), Error> {
        for tick in 0.. {
            let view = self.recorder.view();
            if view.heard.is_empty() {
                break;
            }
            if view.heard_at == 3 && tick % 100 == 0 || tick == 0 {
                self.save("review")?;
            }
            self.now += Duration::from_millis(10);
            self.recorder.tick(self.now);
            if self.recorder.take_sound().is_none() && self.recorder.view().title == view.title {
                continue;
            }
            if self.recorder.view().title != view.title {
                self.save("asked")?;
                self.touch(VoiceTouch::Bar(1));
            }
        }
        Ok(())
    }

    fn hear(&mut self, sound: &[f32]) {
        for block in sound.chunks(256) {
            self.now += Duration::from_secs_f64(block.len() as f64 / f64::from(RATE));
            self.recorder.sound(block, self.now);
        }
    }
}

/// A room's faint noise.
fn room(seconds: f32) -> Vec<f32> {
    let mut seed = 1u32;
    let samples = (seconds * RATE as f32) as usize;
    (0..samples)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            0.0007 * (seed as f32 / u32::MAX as f32 * 2.0 - 1.0)
        })
        .collect()
}

/// The second channel of a WAV file of the board's (24 bits).
fn wav(path: &Path) -> Result<Vec<f32>, Error> {
    let bytes = std::fs::read(path)?;
    let second = bytes[44..]
        .as_chunks::<6>()
        .0
        .iter()
        .map(|f| i32::from_le_bytes([0, f[3], f[4], f[5]]) as f32 / 2f32.powi(31));
    Ok(second.collect())
}

fn main() -> Result<(), Error> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [out, language, reading @ ..] = arguments.as_slice() else {
        return Err("femtochess-voice OUT LANGUAGE [READING]".into());
    };
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out)?;
    let language = Language::from_code(language).ok_or("an unknown language")?;
    let mut sounds = Vec::new();
    if let [folder] = reading {
        let mut files: Vec<PathBuf> = std::fs::read_dir(folder)?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "wav"))
            .collect();
        files.sort();
        for file in files {
            sounds.push(wav(&file)?);
        }
    }
    SoftwarePlatform::install()?;
    let window = DeviceWindow::new()?;
    platform::set_size(window.window(), WIDTH, HEIGHT);
    window.show()?;
    let mut demo = Demo {
        recorder: Recorder::open(Config {
            language,
            folder: out.join("voice"),
            rate: RATE,
            chance: 0x3f7a_0002,
            device: "simulator".into(),
        }),
        screen: Screen::new(window, |_| {}),
        out,
        now: Duration::ZERO,
        saved: 0,
    };
    demo.touch(VoiceTouch::Choose(0, 0));
    demo.touch(VoiceTouch::Choose(1, 1));
    demo.save("you")?;
    demo.touch(VoiceTouch::Main);
    demo.save("parent")?;
    demo.touch(VoiceTouch::Back);
    demo.touch(VoiceTouch::Choose(1, 2));
    demo.touch(VoiceTouch::Main);
    demo.save("agreement")?;
    demo.touch(VoiceTouch::Main);
    demo.save("room")?;
    demo.hear(&room(3.6));
    let tone: Vec<f32> = (0..RATE / 2)
        .map(|i| 0.2 * (i as f32 * 0.05).sin())
        .collect();
    for index in 0..89 {
        demo.review()?;
        if !demo.recorder.view().main.is_empty() {
            demo.save("part")?;
            demo.touch(VoiceTouch::Main);
            demo.hear(&room(0.5));
        }
        let sound = sounds.get(index).unwrap_or(&tone);
        demo.hear(&sound[..sound.len() / 2]);
        if matches!(index, 40 | 70 | 86 | 87 | 88) {
            demo.save("line")?;
        }
        if index == 70 {
            // Paused in the middle of a line, which is then read again.
            demo.touch(VoiceTouch::Bar(1));
            demo.save("paused")?;
            demo.touch(VoiceTouch::Bar(1));
            demo.save("sure")?;
            demo.touch(VoiceTouch::Bar(2));
            demo.hear(&room(3.6));
            demo.hear(&sound[..sound.len() / 2]);
        }
        demo.hear(&sound[sound.len() / 2..]);
        demo.hear(&room(if index == 88 { 21.0 } else { 4.2 }));
        if demo.recorder.recorded() <= index {
            return Err(format!("line {} was not kept", index + 1).into());
        }
    }
    demo.save("thanks")
}
