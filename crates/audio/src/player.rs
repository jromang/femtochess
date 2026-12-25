//! What the loudspeaker plays: the cues at once, and the voice's sentences in turn, decoded off
//! the application's thread. The same on every board and in the simulator.
//!
//! - [`Mixer`] is the platform's [`AudioSource`], which the loudspeaker's own thread takes its
//!   samples from. What is handed to it sounds in that order, one after another, except that a
//!   cue does not wait for a sentence already being said: it sounds over it at once (a click as a
//!   piece is put down, while the engine's move is said). So a cue sounds before the sentence
//!   handed after it (an announcement's cue, then its sentence), announcements handed together
//!   keep their order, and nothing is cut: a sentence waits for the one being said, as a cue
//!   handed behind a sentence not yet begun waits for it.
//! - [`Player`] is the application's side, which never waits: a cue, rendered once at the start,
//!   is handed to the mixer as it is; a sentence, as the names of its clips, to the voice's
//!   thread ([`VOICE_THREAD`], started with the first voice where the board puts it). It holds the
//!   voice (its index and its file, read from the card as needed: never a whole voice in memory)
//!   and decodes the sentence clip by clip, each from its Ogg page with the pre-roll
//!   ([`Pack::decode`]), handing each clip to the mixer as soon as it is decoded: the sentence
//!   starts once its first clip is, and plays while the next ones are decoded.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use femtochess_platform::{AudioOut, AudioSource, ReadSeek, Threads, VOICE_THREAD};
use log::warn;

use crate::Cue;
use crate::synth;
use crate::voice::Pack;

/// A voice read from the card.
pub type Voice = Pack<Box<dyn ReadSeek>>;

/// What is handed to the loudspeaker, in turn (see the module's documentation).
#[derive(Debug, Default)]
pub struct Mixer {
    state: Mutex<State>,
    /// Something was handed over.
    handed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    /// The sounds in the order they were handed over, the one sounding first.
    queue: VecDeque<Sound>,
    /// The next sentence's number.
    next: u64,
}

#[derive(Debug)]
enum Sound {
    Cue {
        samples: Arc<[i16]>,
        /// The samples played.
        at: usize,
        /// Handed over while the sentence before it was being said: it sounds over that
        /// sentence, at once (after the cues handed before it).
        over: bool,
    },
    Sentence {
        number: u64,
        /// What is decoded and not yet played.
        samples: VecDeque<i16>,
        /// Every clip is decoded (or the voice gave up).
        decoded: bool,
        /// Its first samples are played: it is being said.
        begun: bool,
    },
}

impl Sound {
    /// The samples ready to play.
    fn ready(&self) -> usize {
        match self {
            Sound::Cue { samples, at, .. } => samples.len() - at,
            Sound::Sentence { samples, .. } => samples.len(),
        }
    }

    fn ended(&self) -> bool {
        match self {
            Sound::Cue { samples, at, .. } => *at >= samples.len(),
            Sound::Sentence {
                samples, decoded, ..
            } => *decoded && samples.is_empty(),
        }
    }

    /// Adds its next `out.len()` samples (ready) to `out`.
    fn mix(&mut self, out: &mut [i16]) {
        match self {
            Sound::Cue { samples, at, .. } => {
                for (o, &s) in out.iter_mut().zip(&samples[*at..]) {
                    *o = o.saturating_add(s);
                }
                *at += out.len();
            }
            Sound::Sentence { samples, begun, .. } => {
                let n = out.len();
                for (o, s) in out.iter_mut().zip(samples.drain(..n)) {
                    *o = o.saturating_add(s);
                }
                *begun = true;
            }
        }
    }
}

impl State {
    fn sentence(&mut self, number: u64) -> Option<&mut Sound> {
        self.queue
            .iter_mut()
            .find(|s| matches!(s, Sound::Sentence { number: n, .. } if *n == number))
    }

    fn forget_ended(&mut self) {
        self.queue.retain(|s| !s.ended());
    }
}

impl Mixer {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Plays `samples` at once over the sentence being said, else after what is queued.
    pub fn cue(&self, samples: Arc<[i16]>) {
        if samples.is_empty() {
            return;
        }
        let mut state = self.lock();
        state.forget_ended();
        let mut queue = state.queue.iter();
        let over = matches!(queue.next(), Some(Sound::Sentence { begun: true, .. }))
            && queue.all(|s| matches!(s, Sound::Cue { .. }));
        state.queue.push_back(Sound::Cue {
            samples,
            at: 0,
            over,
        });
        self.handed.notify_all();
    }

    /// Stops what sounds, and forgets what is queued.
    pub fn clear(&self) {
        self.lock().queue.clear();
    }

    /// Something is queued or sounding.
    pub fn busy(&self) -> bool {
        let mut state = self.lock();
        state.forget_ended();
        !state.queue.is_empty()
    }

    /// Every sentence handed over is decoded (or given up): what is queued plays without waiting
    /// for the voice.
    pub fn decoded(&self) -> bool {
        !self
            .lock()
            .queue
            .iter()
            .any(|s| matches!(s, Sound::Sentence { decoded: false, .. }))
    }

    /// A sentence after what is queued, its clips to come: its number.
    fn sentence(&self) -> u64 {
        let mut state = self.lock();
        let number = state.next;
        state.next += 1;
        state.queue.push_back(Sound::Sentence {
            number,
            samples: VecDeque::new(),
            decoded: false,
            begun: false,
        });
        self.handed.notify_all();
        number
    }

    /// A clip of sentence `number`, decoded.
    fn extend(&self, number: u64, clip: &[i16]) {
        if let Some(Sound::Sentence { samples, .. }) = self.lock().sentence(number) {
            samples.extend(clip);
        }
    }

    /// Sentence `number` has all its clips.
    fn finish(&self, number: u64) {
        if let Some(Sound::Sentence { decoded, .. }) = self.lock().sentence(number) {
            *decoded = true;
        }
    }
}

impl AudioSource for Mixer {
    fn fill(&self, out: &mut [i16]) -> bool {
        out.fill(0);
        let mut state = self.lock();
        let mut at = 0;
        loop {
            state.forget_ended();
            let queue = &mut state.queue;
            let Some(first) = queue.front() else {
                break;
            };
            // The first sound plays, and a cue over the sentence being said with it.
            let over = matches!(first, Sound::Sentence { begun: true, .. })
                && matches!(queue.get(1), Some(Sound::Cue { over: true, .. }));
            let first_ready = first.ready();
            let n = match (over, first_ready) {
                (false, _) => first_ready,
                // The sentence waits for its next clip; the cue goes on.
                (true, 0) => queue[1].ready(),
                (true, _) => first_ready.min(queue[1].ready()),
            }
            .min(out.len() - at);
            if n == 0 {
                break;
            }
            let part = &mut out[at..at + n];
            if first_ready > 0 {
                queue[0].mix(part);
            }
            if over {
                queue[1].mix(part);
            }
            at += n;
        }
        !state.queue.is_empty()
    }

    fn wait(&self, timeout: Duration) -> bool {
        let state = self.lock();
        let (mut state, _) = self
            .handed
            .wait_timeout_while(state, timeout, |s| s.queue.iter().all(Sound::ended))
            .unwrap_or_else(PoisonError::into_inner);
        state.forget_ended();
        !state.queue.is_empty()
    }
}

/// Opens a voice, on the voice's thread.
type OpenVoice = Box<dyn FnOnce() -> std::io::Result<Voice> + Send>;

/// What the voice's thread is asked.
enum Request {
    /// Say with this voice from now on (`None`: silent).
    Voice(Option<Box<Voice>>),
    /// Open this voice, and say with it.
    Open(OpenVoice),
    /// Say these clips as sentence `number`.
    Say { ids: Vec<String>, number: u64 },
}

/// The application's side of the loudspeaker: its cues and its voice.
pub struct Player {
    /// The loudspeaker, playing what the mixer gives.
    _output: Box<dyn AudioOut>,
    rate: u32,
    mixer: Arc<Mixer>,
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
        let mixer = Arc::new(Mixer::default());
        output.play(mixer.clone());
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
    pub fn busy(&self) -> bool {
        self.mixer.busy()
    }

    /// Every sentence handed over is decoded (see [`Mixer::decoded`]).
    pub fn decoded(&self) -> bool {
        self.mixer.decoded()
    }

    /// Plays `cue` at once over the sentence being said, else after what is queued.
    pub fn cue(&self, cue: Cue) {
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
        open: impl FnOnce() -> std::io::Result<Voice> + Send + 'static,
    ) -> std::io::Result<()> {
        self.ask(Request::Open(Box::new(open)), true)
    }

    /// Hands `request` to the voice's thread, started if it `speaks`.
    fn ask(&mut self, request: Request, speaks: bool) -> std::io::Result<()> {
        if self.voice.is_none() && speaks {
            let (requests, received) = mpsc::channel();
            let (mixer, rate) = (self.mixer.clone(), self.rate);
            self.threads.spawn(
                VOICE_THREAD,
                Box::new(move || speak(&received, &mixer, rate)),
            )?;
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
    pub fn say(&self, ids: Vec<String>) {
        let Some(thread) = self.voice.as_ref().filter(|_| self.speaks) else {
            return;
        };
        let number = self.mixer.sentence();
        if thread.send(Request::Say { ids, number }).is_err() {
            warn!("the voice's thread has stopped");
            self.mixer.finish(number);
        }
    }
}

/// Ends a sentence however its decoding ends, so that what follows it is not held up.
struct Finish<'a>(&'a Mixer, u64);

impl Drop for Finish<'_> {
    fn drop(&mut self) {
        self.0.finish(self.1);
    }
}

/// The voice's thread: decodes what it is asked to say, clip by clip, into the mixer, until the
/// player is dropped.
fn speak(requests: &Receiver<Request>, mixer: &Mixer, rate: u32) {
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
            Request::Say { ids, number } => {
                let _finish = Finish(mixer, number);
                if let Some(voice) = voice.as_mut() {
                    say(voice, &ids, rate, mixer, number);
                }
            }
        }
    }
}

/// Decodes the clips `ids` of `voice` one after another, each handed to the mixer as soon as it
/// is decoded.
fn say(voice: &mut Voice, ids: &[String], rate: u32, mixer: &Mixer, number: u64) {
    let Some(clips) = voice.clips(ids) else {
        warn!("the voice lacks a clip of {ids:?}");
        return;
    };
    for clip in clips {
        match voice.decode(clip, rate) {
            Ok(samples) => mixer.extend(number, &samples),
            Err(e) => {
                warn!("the voice: {e}");
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read, Seek, SeekFrom};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;
    use std::time::Instant;

    use super::*;
    use crate::voice::tests::tones;

    const RATE: u32 = 24_000;

    /// std's threads, as the PC starts them.
    #[derive(Debug)]
    struct StdThreads;

    impl Threads for StdThreads {
        fn spawn(
            &self,
            name: &str,
            run: Box<dyn FnOnce() + Send>,
        ) -> std::io::Result<JoinHandle<()>> {
            std::thread::Builder::new().name(name.into()).spawn(run)
        }
    }

    /// A loudspeaker that keeps what it is given to play, for the test to take its samples.
    struct Output(Arc<Mutex<Option<Arc<dyn AudioSource>>>>);

    impl AudioOut for Output {
        fn sample_rate(&self) -> u32 {
            RATE
        }

        fn play(&mut self, source: Arc<dyn AudioSource>) {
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
    fn player(slow: &Arc<AtomicBool>) -> (Player, Arc<dyn AudioSource>) {
        let (file, index, _) = tones();
        let given = Arc::new(Mutex::new(None));
        let mut player = Player::start(Box::new(Output(given.clone())), Arc::new(StdThreads));
        let source: Box<dyn ReadSeek> = Box::new(Slow {
            file: Cursor::new(file),
            slow: slow.clone(),
        });
        let voice = Pack::open(source, &index).expect("the voice");
        player.set_voice(Some(voice)).expect("the voice's thread");
        let source = given.lock().expect("source").clone().expect("played");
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
    fn take_all(source: &dyn AudioSource) -> Vec<i16> {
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
        let (player, source) = player(&Arc::default());
        player.cue(Cue::EngineMove);
        player.say(first);
        player.cue(Cue::GameEnd);
        player.say(second);
        decoded(&player);
        assert_played(&take_all(source.as_ref()), &before);
        assert!(!player.busy());
    }

    /// A voice opened on its thread says what was asked meanwhile; one that cannot be opened
    /// holds nothing up.
    #[test]
    fn a_voice_opens_on_its_thread() {
        let (mut player, source) = player(&Arc::default());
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
        assert_played(&take_all(source.as_ref()), &expected.expect("said"));
        player
            .open_voice(|| Err(std::io::Error::other("a damaged voice")))
            .expect("the voice's thread");
        player.say(ids(&["clip1"]));
        decoded(&player);
        assert!(take_all(source.as_ref()).iter().all(|&s| s == 0));
    }

    #[test]
    fn a_cue_sounds_at_once_over_the_sentence_being_said() {
        let (player, source) = player(&Arc::default());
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
        assert_played(&take_all(source.as_ref()), &expected);
    }

    #[test]
    fn cues_wait_for_each_other_and_for_a_sentence_not_yet_begun() {
        let (player, source) = player(&Arc::default());
        // Nothing is being said: two cues one after the other.
        player.cue(Cue::Move);
        player.cue(Cue::Check);
        let mut expected = synth::render(Cue::Move, RATE);
        expected.extend(synth::render(Cue::Check, RATE));
        assert_played(&take_all(source.as_ref()), &expected);
        // A sentence that lacks a clip says nothing, and holds nothing up.
        player.say(ids(&["clip0", "check"]));
        player.cue(Cue::Move);
        decoded(&player);
        assert_played(&take_all(source.as_ref()), &synth::render(Cue::Move, RATE));
    }

    #[test]
    fn the_application_never_waits_for_the_voice() {
        let slow = Arc::new(AtomicBool::new(false));
        let (player, source) = player(&slow);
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
