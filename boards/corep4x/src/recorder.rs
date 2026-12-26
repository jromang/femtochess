//! "Lend your voice" (#104): the recorder (`crates/voice-recorder`) with the board's microphones, in the
//! application's place when the settings asked for it ([`femtochess_app::VOICE_KEY`]): the
//! microphones take 16 KB of internal RAM, of which the application leaves too little. The board
//! restarts in the application once the reader is done.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use femtochess_audio::mixer::{self, mixer};
use femtochess_platform::{AudioOut, Store};
use femtochess_ui::slint::platform::WindowEvent;
use femtochess_ui::slint::{ComponentHandle, Window};
use femtochess_ui::{DeviceWindow, Screen};
use femtochess_ui_model::{Command, Language, Power, View};
use femtochess_voice_recorder::{Config, Recorder};
use log::{info, warn};

use crate::audio::{Codec, Microphones, RATE, Speaker};
use crate::board::Board;
use crate::display::Display;
use crate::interface::{Interface, Program};
use crate::{Error, SD, tasks};

/// The microphones' gain, in dB: about the factory firmware's (27 to 33). A voice at 40 cm is
/// then some 40 dB over the room, with 7 dB to spare at its loudest (measured, #104).
const GAIN: f32 = 30.0;

/// Whether this start is the recorder's: asked for once, so that a power cut, or anything that
/// goes wrong, starts the application again.
pub(crate) fn asked(store: &mut dyn Store) -> bool {
    let asked = store.get(femtochess_app::VOICE_KEY).is_some();
    if asked && let Err(e) = store.remove(femtochess_app::VOICE_KEY) {
        warn!("recorder: still asked for: {e}");
    }
    asked
}

/// Between two turns: a block of the microphones' comes every 10.7 ms.
const REST: Duration = Duration::from_millis(10);

/// The recorder on the screen.
struct Recording {
    recorder: Rc<RefCell<Recorder>>,
    started: Instant,
    screen: Screen,
    microphones: Microphones,
    mixer: mixer::Mixer,
    /// The lines recorded, as last logged.
    recorded: usize,
}

impl Program for Recording {
    fn window(&self) -> &Window {
        self.screen.window().window()
    }

    fn turn(&mut self) -> Option<Power> {
        let mut now = self.recorder.borrow_mut();
        for block in self.microphones.blocks.try_iter() {
            // What a recording heard again sounds like is not a voice.
            if !self.mixer.busy() {
                // MIC2, a little quieter than MIC1 (2 dB, measured).
                let voice: Vec<f32> = block.iter().map(|f| f[1] as f32 / 2f32.powi(31)).collect();
                now.sound(&voice, self.started.elapsed());
            }
        }
        now.tick(self.started.elapsed());
        if now.take_hush() {
            self.mixer.clear();
        }
        if let Some(sound) = now.take_sound() {
            self.mixer.cue(sound);
        }
        if now.recorded() != self.recorded {
            self.recorded = now.recorded();
            info!("recorder: {} lines", self.recorded);
        }
        now.left().then_some(Power::Restart)
    }

    fn show(&mut self) {
        let view = View::Voice(Box::new(self.recorder.borrow().view()));
        self.screen.show(view);
    }

    fn rest(&self, _spent: Duration) -> Duration {
        REST
    }
}

/// Runs the recorder until the reader leaves it, unwatched: it makes the archive of a whole reading
/// in one turn.
pub(crate) fn run(
    codec: Codec,
    board: &Board,
    touches: &Receiver<WindowEvent>,
    display: &mut Display,
    window: &DeviceWindow,
    language: Language,
) -> Result<Power, Error> {
    let bus = board.i2c().ok_or("no I2C bus")?;
    let microphones = Microphones::start(&codec, bus, GAIN)?;
    let mut speaker = Speaker::start(codec, board.amplifier())?;
    let (mixer, playback) = mixer();
    speaker.play(Box::new(playback));
    let recorder = Rc::new(RefCell::new(Recorder::open(Config {
        language,
        folder: Path::new(SD).join("voice"),
        rate: RATE,
        chance: getrandom::u32()?,
        device: serde_json::json!({
            "board": "CoreP4X",
            "firmware": crate::update::VERSION,
            "microphone": "ES7210 MIC2",
            "gainDb": GAIN,
        }),
    })));
    tasks::report("recorder");
    let started = Instant::now();
    let screen = {
        let recorder = Rc::clone(&recorder);
        Screen::new(window.clone_strong(), move |command| {
            if let Command::Voice(touch) = command {
                recorder.borrow_mut().touch(touch, started.elapsed());
            }
        })
    };
    let recorded = recorder.borrow().recorded();
    let mut recording = Recording {
        recorder,
        started,
        screen,
        microphones,
        mixer,
        recorded,
    };
    let interface = Interface {
        display,
        touches: Some(touches),
        watchdog: None,
    };
    let power = interface.run(&mut recording);
    tasks::report("recorder's end");
    Ok(power)
}
