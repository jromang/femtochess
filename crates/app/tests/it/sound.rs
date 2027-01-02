//! What the loudspeaker plays, sample for sample.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use femtochess_audio::voice::{self, About, Pack};
use femtochess_audio::{Cue, synth};
use femtochess_core::board::Orientation;
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::Board;
use femtochess_platform::{AudioOut, AudioSource, ThreadClass, Threads};
use femtochess_web::api::{Command, Reply};

use crate::support::{Card, Cast, Device, HANG, Setup, locked};

/// The loudspeaker's rate.
const RATE: u32 = 24_000;

#[test]
#[ignore = "needs the fetched data"]
fn the_voice_sample_replays_from_the_same_pack() {
    let files = femtochess_app::FolderFiles::new(femtochess_test_support::data(""));
    let open = femtochess_app::open_voice(&files, "en-christina").expect("the installed pack");
    let mut pack = open().expect("a valid voice");
    let mut read = || {
        pack.sentence(&voice::sample(), RATE)
            .expect("valid Opus packets")
            .expect("the sample clips")
    };
    let first = read();
    assert!(first.iter().any(|&s| s != 0));
    assert_eq!(first, read());
}

/// A loudspeaker that keeps what it is given to play, for the test to take its samples.
#[derive(Default)]
pub(super) struct TestSpeaker(Arc<Mutex<Option<Box<dyn AudioSource>>>>);

impl AudioOut for TestSpeaker {
    fn sample_rate(&self) -> u32 {
        RATE
    }

    fn play(&mut self, source: Box<dyn AudioSource>) {
        *locked(&self.0) = Some(source);
    }
}

/// Everything `source` plays until nothing more is to come, 256 samples at a time.
fn take_all(source: &mut dyn AudioSource) -> Vec<i16> {
    let mut out = Vec::new();
    loop {
        let mut chunk = [0i16; 256];
        let more = source.fill(&mut chunk);
        out.extend(chunk);
        if !more {
            return out;
        }
    }
}

/// The cast's threads, but the voice's: it starts when the test says, and says when it ends.
struct LateVoice {
    cast: Cast,
    start: Mutex<Option<Receiver<()>>>,
    ended: Sender<()>,
}

impl Threads for LateVoice {
    fn spawn(
        &self,
        class: ThreadClass,
        run: Box<dyn FnOnce() + Send>,
    ) -> std::io::Result<JoinHandle<()>> {
        if class != ThreadClass::Voice {
            return self.cast.spawn(class, run);
        }
        let start = locked(&self.start).take().expect("one voice's thread");
        let ended = self.ended.clone();
        self.cast.spawn(
            class,
            Box::new(move || {
                start.recv().expect("the test starts the voice");
                run();
                if ended.send(()).is_err() {
                    eprintln!("the test did not wait for the voice");
                }
            }),
        )
    }
}

/// The engine's move is heard as before the voice had its own thread: its cue, then the voice's
/// sentence (with the English man's voice, which the preferences' "en-m" stands for), sample for
/// sample; and the application does not wait for the decoding: the voice's thread has not even
/// started when the engine has moved.
#[test]
#[ignore = "needs the fetched data"]
fn the_engines_move_is_heard_its_cue_then_the_voice() {
    hear_move(Route::Board);
}

enum Route {
    Board,
    Phone,
    Returned,
    Disconnected,
}

#[test]
#[ignore = "needs the fetched data"]
fn the_phone_takes_only_move_speech_until_it_stops_or_disconnects() {
    for route in [Route::Phone, Route::Returned, Route::Disconnected] {
        hear_move(route);
    }
}

fn hear_move(route: Route) {
    let card = Card::new(if matches!(route, Route::Board) {
        "heard"
    } else {
        "heard-phone"
    });
    card.add_engines();
    let voices = femtochess_test_support::data(voice::DIR);
    for entry in std::fs::read_dir(voices).expect("the voices") {
        let from = entry.expect("a file").path();
        let name = from.file_name().expect("a name").to_string_lossy();
        card.write(
            &format!("{}/{name}", voice::DIR),
            std::fs::read(&from).expect("read"),
        );
    }
    let given = Arc::new(Mutex::new(None));
    let speaker = TestSpeaker(given.clone());
    let (say, start) = mpsc::channel();
    let (ended, end) = mpsc::channel();
    let mut setup = Setup::on(&card);
    setup.capabilities.audio_out = true;
    setup.speaker = Some(Box::new(move || Ok(Box::new(speaker) as Box<dyn AudioOut>)));
    setup.threads = Some(Arc::new(LateVoice {
        cast: setup.cast.clone(),
        start: Mutex::new(Some(start)),
        ended,
    }));
    let mut device = setup.start();
    if !matches!(route, Route::Board) {
        assert_eq!(device.order(Command::TakeSpeech), Ok(Reply::Done));
        match route {
            Route::Disconnected => device.pass(std::time::Duration::from_secs(6)),
            Route::Returned => assert_eq!(device.order(Command::ReturnSpeech), Ok(Reply::Done)),
            _ => {}
        }
    }
    let mut source = locked(&given)
        .take()
        .expect("the loudspeaker plays the application's sounds");
    // The board turned round: the player has Black, the engine opens. What the start says is
    // taken before the engine has moved.
    device.show_from(&Board::new(), Orientation::BlackBottom);
    device.tick();
    assert_eq!(device.session().phase(), Phase::EngineThinking);
    take_all(source.as_mut());
    device.until(Device::engine_moved);
    let Phase::EngineMoveToPlay(m) = device.session().phase() else {
        panic!("the engine's move to play");
    };
    let mut expected = synth::render(Cue::EngineMove, RATE);
    let pack = device.ui().preferences().voice.clone().expect("a voice");
    let (sound, index) = voice::paths(&pack);
    let index = card.text(&index);
    let about = About::read(&index).expect("an index");
    assert_eq!((about.language.as_str(), about.gender()), ("en", Some("m")));
    let file = std::fs::File::open(card.join(sound)).expect("the voice");
    let mut pack = Pack::open(file, &index).expect("the voice");
    let ids = voice::move_clips(device.session().game().current(), m);
    let said = pack.sentence(&ids, RATE).expect("read");
    if !matches!(route, Route::Phone) {
        expected.extend(said.expect("said"));
    }
    // Its thread ends once the application is gone, everything it was asked said.
    say.send(()).expect("the voice's thread waits");
    drop(device);
    end.recv_timeout(HANG).expect("the voice's thread ends");
    let played = take_all(source.as_mut());
    assert!(played.len() >= expected.len());
    assert!(
        played[..expected.len()] == expected[..],
        "not the same sound"
    );
    assert!(played[expected.len()..].iter().all(|&s| s == 0));
}
