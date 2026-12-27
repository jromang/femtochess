//! What the loudspeaker plays: the cues at once, and the voice's sentences in turn, decoded off
//! the application's thread. The same on every board and in the simulator.
//!
//! - The [mixer](crate::mixer) gives the loudspeaker's own thread its samples, and says in what
//!   order the sounds come.
//! - [`Player`] is the application's side, which never waits: a cue, rendered once at the start,
//!   is handed to the mixer as it is; a sentence, as the names of its clips, to the voice's
//!   thread ([`ThreadClass::Voice`], started with the first voice where the board puts it). It holds the
//!   voice (its index and its file, read from the card as needed: never a whole voice in memory)
//!   and decodes the sentence clip by clip, each from its Ogg page with the pre-roll
//!   ([`Pack::decode`]), handing each clip to the mixer as soon as it is decoded: the sentence
//!   starts once its first clip is, and plays while the next ones are decoded.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use femtochess_platform::{AudioOut, ReadSeek, ThreadClass, Threads};
use log::warn;

use crate::Cue;
use crate::mixer::{Clips, Mixer, mixer};
use crate::synth;
use crate::voice::{self, Pack};

/// A voice read from the card.
pub type Voice = Pack<Box<dyn ReadSeek>>;

/// Opens a voice, on the voice's thread.
type OpenVoice = Box<dyn FnOnce() -> Result<Voice, voice::Error> + Send>;

/// What the voice's thread is asked.
enum Request {
    /// Say with this voice from now on (`None`: silent).
    Voice(Option<Box<Voice>>),
    /// Open this voice, and say with it.
    Open(OpenVoice),
    /// Say these clips, decoded into `clips`.
    Say { ids: Vec<String>, clips: Clips },
}

/// The application's side of the loudspeaker: its cues and its voice.
pub struct Player {
    /// The loudspeaker, playing what the mixer gives.
    _output: Box<dyn AudioOut>,
    rate: u32,
    mixer: Mixer,
    /// Each cue rendered once, at the loudspeaker's rate.
    cues: HashMap<Cue, Arc<[i16]>>,
    threads: Arc<dyn Threads>,
    /// The voice's thread, from the first voice on.
    voice: Option<Sender<Request>>,
    /// A voice is set.
    speaks: bool,
}

impl std::fmt::Debug for Player {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Player")
            .field("rate", &self.rate)
            .field("voice", &self.voice.is_some())
            .field("speaks", &self.speaks)
            .finish_non_exhaustive()
    }
}

impl Player {
    /// Plays on `output`, its cues rendered at its rate; the voice's thread is started by
    /// `threads` with the first voice.
    pub fn start(mut output: Box<dyn AudioOut>, threads: Arc<dyn Threads>) -> Player {
        let rate = output.sample_rate();
        let (mixer, playback) = mixer();
        output.play(Box::new(playback));
        let cues = Cue::ALL
            .into_iter()
            .map(|cue| (cue, synth::render(cue, rate).into()))
            .collect();
        Player {
            _output: output,
            rate,
            mixer,
            cues,
            threads,
            voice: None,
            speaks: false,
        }
    }

    /// Something is queued or sounding.
    pub fn busy(&mut self) -> bool {
        self.mixer.busy()
    }

    /// Every sentence handed over is decoded (see [`Mixer::decoded`]).
    pub fn decoded(&self) -> bool {
        self.mixer.decoded()
    }

    /// Frees what is played: to be called now and then, for the voice to go on.
    pub fn tidy(&mut self) {
        self.mixer.free_played();
    }

    /// Stops at once what is queued and sounding.
    pub fn hush(&mut self) {
        self.mixer.clear();
    }

    /// Plays `cue` at once over the sentence being said, else after what is queued.
    pub fn cue(&mut self, cue: Cue) {
        if let Some(samples) = self.cues.get(&cue) {
            self.mixer.cue(samples.clone());
        }
    }

    /// Says what comes next with `voice` (`None`: nothing), after what is queued. The voice's
    /// thread starts with the first voice: an error if it cannot.
    pub fn set_voice(&mut self, voice: Option<Voice>) -> std::io::Result<()> {
        let speaks = voice.is_some();
        self.ask(Request::Voice(voice.map(Box::new)), speaks)
    }

    /// Says what comes next with the voice `open` gives, after what is queued: opened on the
    /// voice's thread, without waiting (its pages' positions are hundreds of small reads of the
    /// card). A voice that cannot be opened says nothing.
    pub fn open_voice(
        &mut self,
        open: impl FnOnce() -> Result<Voice, voice::Error> + Send + 'static,
    ) -> std::io::Result<()> {
        self.ask(Request::Open(Box::new(open)), true)
    }

    /// Hands `request` to the voice's thread, started if it `speaks`.
    fn ask(&mut self, request: Request, speaks: bool) -> std::io::Result<()> {
        if self.voice.is_none() && speaks {
            let (requests, received) = mpsc::channel();
            let rate = self.rate;
            self.threads
                .spawn(ThreadClass::Voice, Box::new(move || speak(&received, rate)))?;
            self.voice = Some(requests);
        }
        if let Some(thread) = &self.voice
            && thread.send(request).is_err()
        {
            return Err(std::io::Error::other("the voice's thread has stopped"));
        }
        self.speaks = speaks;
        Ok(())
    }

    /// Says the clips `ids` with the voice after what is queued, if there is a voice: the voice's
    /// thread decodes them. Nothing is said if the voice lacks one.
    pub fn say(&mut self, ids: Vec<String>) {
        let Some(thread) = self.voice.as_ref().filter(|_| self.speaks) else {
            return;
        };
        let clips = self.mixer.sentence(ids.len());
        if thread.send(Request::Say { ids, clips }).is_err() {
            warn!("the voice's thread has stopped");
        }
    }
}

/// The voice's thread: decodes what it is asked to say, clip by clip, until the player is dropped.
/// A sentence's clips are dropped with its request, which ends it however its decoding ends.
fn speak(requests: &Receiver<Request>, rate: u32) {
    let mut voice = None;
    for request in requests {
        match request {
            Request::Voice(new) => voice = new,
            Request::Open(open) => {
                voice = open()
                    .map_err(|e| warn!("the voice not opened: {e}"))
                    .ok()
                    .map(Box::new);
            }
            Request::Say { ids, clips } => {
                if let Some(voice) = voice.as_mut() {
                    say(voice, &ids, rate, clips);
                }
            }
        }
    }
}

/// Decodes the clips `ids` of `voice` one after another into `decoded`, each as soon as it is.
fn say(voice: &mut Voice, ids: &[String], rate: u32, mut decoded: Clips) {
    let Some(clips) = voice.clips(ids) else {
        warn!("the voice lacks a clip of {ids:?}");
        return;
    };
    if !decoded.wait_for_the_others() {
        return;
    }
    for clip in clips {
        match voice.decode(clip, rate) {
            Ok(samples) => decoded.push(samples),
            Err(e) => {
                warn!("{e}");
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read, Seek, SeekFrom};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use femtochess_platform::AudioSource;
    use femtochess_test_support::StdThreads;

    use super::*;
    use crate::voice::tests::tones;

    const RATE: u32 = 24_000;

    /// A loudspeaker that keeps what it is given to play, for the test to take its samples.
    struct Output(Arc<Mutex<Option<Box<dyn AudioSource>>>>);

    impl AudioOut for Output {
        fn sample_rate(&self) -> u32 {
            RATE
        }

        fn play(&mut self, source: Box<dyn AudioSource>) {
            *self.0.lock().expect("source") = Some(source);
        }
    }

    /// A voice's file that takes its time to be read, once `slow` is set.
    struct Slow {
        file: Cursor<Vec<u8>>,
        slow: Arc<AtomicBool>,
    }

    impl Read for Slow {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.slow.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(3));
            }
            self.file.read(buf)
        }
    }

    impl Seek for Slow {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            self.file.seek(to)
        }
    }

    /// A player on a test loudspeaker, with the three tones' voice (`clip0` to `clip2`), and
    /// what the loudspeaker plays; the voice is read slowly once `slow` is set.
    fn player(slow: &Arc<AtomicBool>) -> (Player, Box<dyn AudioSource>) {
        let (file, index, _) = tones();
        let given = Arc::new(Mutex::new(None));
        let mut player = Player::start(Box::new(Output(given.clone())), Arc::new(StdThreads));
        let source: Box<dyn ReadSeek> = Box::new(Slow {
            file: Cursor::new(file),
            slow: slow.clone(),
        });
        let voice = Pack::open(source, &index).expect("the voice");
        player.set_voice(Some(voice)).expect("the voice's thread");
        let source = given.lock().expect("source").take().expect("played");
        (player, source)
    }

    fn ids(clips: &[&str]) -> Vec<String> {
        clips.iter().map(std::string::ToString::to_string).collect()
    }

    /// Waits until the voice's thread has decoded every sentence handed over.
    fn decoded(player: &Player) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !player.decoded() {
            assert!(Instant::now() < deadline, "the voice decodes too slowly");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Everything the loudspeaker plays until nothing more is to come, as it takes it: 256
    /// samples at a time, the last ones padded with silence.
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

    /// `played` is `expected` then silence.
    fn assert_played(played: &[i16], expected: &[i16]) {
        assert!(played.len() >= expected.len(), "{} samples", played.len());
        let first = played.iter().zip(expected).position(|(a, b)| a != b);
        assert_eq!(first, None, "the first sample that differs");
        assert!(played[expected.len()..].iter().all(|&s| s == 0));
    }

    #[test]
    fn cues_and_sentences_sound_one_after_another_as_before() {
        let (file, index, _) = tones();
        let (first, second) = (ids(&["clip0", "clip2"]), ids(&["clip1"]));
        // Before: each cue's samples, then each sentence decoded whole, queued in turn.
        let mut pack = Pack::open(Cursor::new(file), &index).expect("the voice");
        let mut before = synth::render(Cue::EngineMove, RATE);
        before.extend(pack.sentence(&first, RATE).expect("read").expect("said"));
        before.extend(synth::render(Cue::GameEnd, RATE));
        before.extend(pack.sentence(&second, RATE).expect("read").expect("said"));

        // Now: handed over together, as two announcements of one tick.
        let (mut player, mut source) = player(&Arc::default());
        player.cue(Cue::EngineMove);
        player.say(first);
        player.cue(Cue::GameEnd);
        player.say(second);
        decoded(&player);
        assert_played(&take_all(source.as_mut()), &before);
        assert!(!player.busy());
    }

    /// A voice opened on its thread says what was asked meanwhile; one that cannot be opened
    /// holds nothing up.
    #[test]
    fn a_voice_opens_on_its_thread() {
        let (mut player, mut source) = player(&Arc::default());
        let (file, index, _) = tones();
        let mut pack = Pack::open(Cursor::new(file.clone()), &index).expect("the voice");
        let expected = pack.sentence(&ids(&["clip1"]), RATE).expect("read");
        player
            .open_voice(move || {
                std::thread::sleep(Duration::from_millis(50));
                let source: Box<dyn ReadSeek> = Box::new(Cursor::new(file));
                Pack::open(source, &index)
            })
            .expect("the voice's thread");
        player.say(ids(&["clip1"]));
        decoded(&player);
        assert_played(&take_all(source.as_mut()), &expected.expect("said"));
        player
            .open_voice(|| Err(voice::Error::NotOgg))
            .expect("the voice's thread");
        player.say(ids(&["clip1"]));
        decoded(&player);
        assert!(take_all(source.as_mut()).iter().all(|&s| s == 0));
    }

    #[test]
    fn a_cue_sounds_at_once_over_the_sentence_being_said() {
        let (mut player, mut source) = player(&Arc::default());
        player.say(ids(&["clip1"]));
        decoded(&player);
        let mut said = vec![0i16; 2400];
        assert!(source.fill(&mut said));
        // A piece put down while the sentence is said: its click at once, over the sentence; a
        // sentence handed after waits for both.
        player.cue(Cue::Capture);
        player.say(ids(&["clip0"]));
        decoded(&player);
        let (file, index, _) = tones();
        let mut pack = Pack::open(Cursor::new(file), &index).expect("the voice");
        let one = pack.sentence(&ids(&["clip1"]), RATE).expect("read");
        let zero = pack.sentence(&ids(&["clip0"]), RATE).expect("read");
        let (one, zero) = (one.expect("said"), zero.expect("said"));
        assert_eq!(said, one[..2400]);
        let mut expected = one[2400..].to_vec();
        let click = synth::render(Cue::Capture, RATE);
        assert!(click.len() < expected.len());
        for (e, c) in expected.iter_mut().zip(&click) {
            *e = e.saturating_add(*c);
        }
        expected.extend(zero);
        assert_played(&take_all(source.as_mut()), &expected);
    }

    #[test]
    fn cues_wait_for_each_other_and_for_a_sentence_not_yet_begun() {
        let (mut player, mut source) = player(&Arc::default());
        // Nothing is being said: two cues one after the other.
        player.cue(Cue::Move);
        player.cue(Cue::Check);
        let mut expected = synth::render(Cue::Move, RATE);
        expected.extend(synth::render(Cue::Check, RATE));
        assert_played(&take_all(source.as_mut()), &expected);
        // A sentence that lacks a clip says nothing, and holds nothing up.
        player.say(ids(&["clip0", "check"]));
        player.cue(Cue::Move);
        decoded(&player);
        assert_played(&take_all(source.as_mut()), &synth::render(Cue::Move, RATE));
    }

    /// A game faster than the voice: the sentences wait, but not their sound, and all are said.
    #[test]
    fn the_voice_decodes_little_ahead_of_what_is_said() {
        let (file, index, _) = tones();
        let mut pack = Pack::open(Cursor::new(file), &index).expect("the voice");
        let one = pack.sentence(&ids(&["clip1"]), RATE).expect("read");
        let one = one.expect("said").len();
        // Three times what may wait.
        let sentences = 3 * 120_000 / one + 1;
        let (mut player, mut source) = player(&Arc::default());
        for _ in 0..sentences {
            player.say(ids(&["clip1"]));
        }
        let begun = Instant::now();
        let (mut most, mut played) = (0, 0);
        while player.busy() {
            assert!(begun.elapsed() < Duration::from_secs(60), "never said");
            let mut some = [0i16; 256];
            source.fill(&mut some);
            played += some.iter().filter(|&&s| s != 0).count();
            most = most.max(player.mixer.ahead());
        }
        assert!(most <= 120_000 + 2 * one, "{most} samples at once");
        assert!(played > sentences * one / 2, "{played} samples played");
        assert_eq!(player.mixer.ahead(), 0);
    }

    #[test]
    fn the_application_never_waits_for_the_voice() {
        let slow = Arc::new(AtomicBool::new(false));
        let (mut player, mut source) = player(&slow);
        slow.store(true, Ordering::Relaxed);
        let begun = Instant::now();
        player.say(ids(&["clip0", "clip1", "clip2"]));
        player.cue(Cue::Move);
        let handed = begun.elapsed();
        // The first clip is played while the next ones are decoded.
        let mut first = [0i16; 256];
        while !source.fill(&mut first) || first.iter().all(|&s| s == 0) {
            assert!(begun.elapsed() < Duration::from_secs(20), "nothing said");
            std::thread::sleep(Duration::from_millis(1));
        }
        let first_clip = begun.elapsed();
        assert!(
            !player.decoded(),
            "the sentence decoded whole before it was played"
        );
        decoded(&player);
        let decoding = begun.elapsed();
        eprintln!(
            "handed over in {handed:?}; the first clip played after {first_clip:?}, the whole \
             sentence decoded after {decoding:?}"
        );
        assert!(decoding >= Duration::from_millis(100), "{decoding:?}");
        assert!(handed * 10 < decoding, "{handed:?} to hand over");
    }
}
