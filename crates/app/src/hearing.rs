//! The voice commands' ears (#104): the microphones open while the player is asked something, the
//! phrase they say found in the sound, and understood on a thread of its own
//! (`femtochess_voice_commands`).

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use femtochess_audio::listen::{Listener, level};
use femtochess_audio::voice;
use femtochess_platform::{
    AudioIn, Capabilities, Files as _, Microphone, ReadSeek, ThreadClass, Threads,
};
use femtochess_storage::FolderFiles;
use femtochess_ui_model::{Aloud, HostEvent, Language, Listening, VoiceNews};
use femtochess_voice_commands::{Answer, Error, Question, RATE, Recogniser, path, resample};
use log::{info, warn};

use crate::App;

/// The silence after which a phrase is over, in seconds: more than between two of its words.
const SILENCE: f32 = 0.8;
/// How long the first word is waited for, and the longest phrase.
const PATIENCE: Duration = Duration::from_secs(6);
const LONGEST: Duration = Duration::from_secs(9);
/// The room's noise until one was heard, in dBFS: a quiet one, by the CoreP4X's microphones.
const ROOM: f32 = -55.0;
/// The sound is looked at so many samples at a time.
const BLOCK: usize = 256;
/// The levels that a voice's are shown between, in dBFS.
const FAINT: f32 = -55.0;
const LOUD: f32 = -15.0;

/// A phrase to be understood.
struct Request {
    /// Its number: an answer to a question asked before is not one.
    id: u64,
    language: Language,
    /// The language's network on the card, read if it is not the last one's.
    network: OpenNetwork,
    sound: Vec<f32>,
    rate: u32,
    question: Question,
}

type OpenNetwork = Box<dyn FnOnce() -> std::io::Result<Box<dyn ReadSeek>> + Send>;

/// What the thread answers: nothing when it could not read its network.
type Reply = (u64, Option<Answer>);

/// The microphones listening to a phrase.
struct Ear {
    input: Box<dyn AudioIn>,
    listener: Listener,
    sound: Vec<f32>,
    /// What was looked at of it, in samples.
    looked: usize,
    since: Duration,
    question: Question,
    language: Language,
    network: OpenNetwork,
}

/// The microphones, and the thread that understands.
pub(crate) struct Hearing {
    /// None on a device that hears nothing.
    microphone: Option<Box<dyn Microphone>>,
    threads: Arc<dyn Threads>,
    /// The thread, from the first phrase on.
    thread: Option<(Sender<Box<Request>>, Receiver<Reply>)>,
    ear: Option<Ear>,
    /// The phrase that is being understood.
    waited: Option<u64>,
    phrases: u64,
    /// The room's noise the last time, in dBFS.
    room: f32,
}

impl Hearing {
    pub(crate) fn new(
        microphone: Option<Box<dyn Microphone>>,
        capabilities: &Capabilities,
        threads: &Arc<dyn Threads>,
    ) -> Hearing {
        Hearing {
            microphone: microphone.filter(|_| capabilities.microphone),
            threads: Arc::clone(threads),
            thread: None,
            ear: None,
            waited: None,
            phrases: 0,
            room: ROOM,
        }
    }

    /// The languages understood: those whose network is on the card, by their codes.
    pub(crate) fn languages(&self, files: &FolderFiles) -> Vec<String> {
        if self.microphone.is_none() {
            return Vec::new();
        }
        let there = Language::ALL.into_iter();
        let there = there.filter(|&language| files.exists(&path(language)));
        there.map(|language| language.code().to_string()).collect()
    }

    /// Opens the microphones for the answer to `question`.
    pub(crate) fn listen(
        &mut self,
        language: Language,
        question: Question,
        files: &FolderFiles,
        now: Duration,
    ) -> std::io::Result<()> {
        self.stop();
        let Some(microphone) = &mut self.microphone else {
            return Err(std::io::ErrorKind::Unsupported.into());
        };
        let input = microphone.open()?;
        let files = files.clone();
        self.ear = Some(Ear {
            listener: Listener::new(input.sample_rate(), self.room, SILENCE),
            input,
            sound: Vec::new(),
            looked: 0,
            since: now,
            question,
            language,
            network: Box::new(move || files.open(&path(language))),
        });
        Ok(())
    }

    /// Closes the microphones; what is being understood is not waited for any more.
    pub(crate) fn stop(&mut self) {
        self.ear = None;
        self.waited = None;
    }

    /// Follows the sound and the thread. While the loudspeaker is `busy`, what is heard is the
    /// device itself.
    fn follow(&mut self, busy: bool, now: Duration) -> Option<VoiceNews> {
        if let Some(news) = self.answered() {
            return Some(news);
        }
        let ear = self.ear.as_mut()?;
        ear.input.take(&mut ear.sound);
        if busy {
            ear.sound.clear();
            ear.looked = 0;
            ear.listener = Listener::new(ear.input.sample_rate(), self.room, SILENCE);
            ear.since = now;
            return None;
        }
        let mut loudest = f32::MIN;
        let mut over = false;
        while !over && let Some(block) = ear.sound.get(ear.looked..ear.looked + BLOCK) {
            let level = level(block);
            loudest = loudest.max(level);
            over = ear.listener.push(BLOCK, level);
            ear.looked += BLOCK;
        }
        let waited = now.saturating_sub(ear.since);
        if over || waited >= LONGEST && ear.listener.heard() {
            return self.understand();
        }
        if waited >= PATIENCE && !ear.listener.heard() {
            self.room = ear.listener.room();
            self.stop();
            return Some(VoiceNews::Nothing);
        }
        let shown = ((loudest - FAINT) / (LOUD - FAINT)).clamp(0.0, 1.0);
        Some(VoiceNews::Level((shown * 100.0) as u8))
    }

    /// The answer to the last phrase, when it comes.
    fn answered(&mut self) -> Option<VoiceNews> {
        let (_, replies) = self.thread.as_ref()?;
        let Ok((id, answer)) = replies.try_recv() else {
            return None;
        };
        self.waited.take_if(|waited| *waited == id)?;
        Some(answer.map_or(VoiceNews::Nothing, VoiceNews::Understood))
    }

    /// The phrase is over: the microphones close, and the thread has it.
    fn understand(&mut self) -> Option<VoiceNews> {
        let ear = self.ear.take()?;
        self.room = ear.listener.room();
        self.phrases += 1;
        let phrase = ear.listener.phrase();
        let request = Box::new(Request {
            id: self.phrases,
            language: ear.language,
            network: ear.network,
            sound: ear.sound.get(phrase).unwrap_or_default().to_vec(),
            rate: ear.input.sample_rate(),
            question: ear.question,
        });
        match self.ask(request) {
            Ok(()) => {
                self.waited = Some(self.phrases);
                None
            }
            Err(e) => {
                warn!("the voice commands' thread: {e}");
                Some(VoiceNews::Nothing)
            }
        }
    }

    fn ask(&mut self, request: Box<Request>) -> std::io::Result<()> {
        if self.thread.is_none() {
            let (requests, asked) = mpsc::channel();
            let (answers, replies) = mpsc::channel();
            let run = Box::new(move || understand(&asked, &answers));
            self.threads.spawn(ThreadClass::VoiceCommands, run)?;
            self.thread = Some((requests, replies));
        }
        let sent = self
            .thread
            .as_ref()
            .map(|(requests, _)| requests.send(request));
        if matches!(sent, Some(Ok(()))) {
            return Ok(());
        }
        self.thread = None;
        Err(std::io::Error::other("it has stopped"))
    }
}

/// The thread: phrase after phrase, with the network of the last one's language.
fn understand(requests: &Receiver<Box<Request>>, answers: &Sender<Reply>) {
    let mut last: Option<(Language, Recogniser)> = None;
    for request in requests {
        if last
            .as_ref()
            .is_none_or(|(language, _)| *language != request.language)
        {
            // The one before goes first: there may be no room for both.
            drop(last.take());
            last = match open(request.language, request.network) {
                Ok(recogniser) => Some((request.language, recogniser)),
                Err(e) => {
                    warn!("the voice commands' network: {e}");
                    None
                }
            };
        }
        let answer = last.as_ref().map(|(_, recogniser)| {
            let sound = resample(&request.sound, request.rate, RATE);
            recogniser.understand(&sound, &request.question)
        });
        match &answer {
            Some(Answer::Heard(heard)) => info!("voice: \"{}\"", heard.words),
            Some(Answer::Unsure([a, b])) => info!("voice: {a} or {b}"),
            Some(Answer::Missed) => info!("voice: not understood"),
            None => {}
        }
        if answers.send((request.id, answer)).is_err() {
            return;
        }
    }
}

fn open(language: Language, network: OpenNetwork) -> Result<Recogniser, Error> {
    let file = network().map_err(femtochess_bounded::Error::from)?;
    Recogniser::open(language, file)
}

impl App {
    /// The microphones open for an answer, or close: an answer at once when they do not work.
    pub(crate) fn listen(&mut self, listening: Listening) -> Option<HostEvent> {
        let Listening::To(question) = listening else {
            self.hearing.stop();
            return None;
        };
        // Not the device's own voice.
        self.sound.hush();
        let (language, now) = (self.ui.language(), self.now());
        let files = self.records.files();
        let opened = self.hearing.listen(language, question, files, now);
        opened.err().map(|e| {
            warn!("the microphones: {e}");
            HostEvent::Voice(VoiceNews::Nothing)
        })
    }

    /// Says what the player asked to hear.
    pub(crate) fn say_aloud(&mut self, aloud: &Aloud) {
        self.sound.speak(match aloud {
            Aloud::Move(before, m) => voice::move_clips(before, *m),
            Aloud::Piece(role, square) => voice::piece_clips(*role, *square),
        });
    }

    /// Follows the microphones, while they listen.
    pub(crate) fn hear(&mut self) {
        let busy = self.sound.busy();
        let now = self.now();
        if let Some(news) = self.hearing.follow(busy, now) {
            self.tell(HostEvent::Voice(news));
        }
    }
}
