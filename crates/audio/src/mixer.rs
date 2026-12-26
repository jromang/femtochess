//! What sounds, and in what order: the cues at once, the voice's sentences in turn.
//!
//! What is handed over sounds in that order, one after another, except that a cue does not wait
//! for a sentence already being said: it sounds over it at once (a click as a piece is put down,
//! while the engine's move is said). So a cue sounds before the sentence handed after it (an
//! announcement's cue, then its sentence), announcements handed together keep their order, and
//! nothing is cut: a sentence waits for the one being said, as a cue handed behind a sentence not
//! yet begun waits for it.
//!
//! [`mixer`] gives the two ends:
//!
//! - [`Mixer`], the application's, hands the sounds over;
//! - [`Playback`], the loudspeaker's, is the platform's [`AudioSource`]. Its
//!   [`fill`](AudioSource::fill) runs in a sound card's callback, where a late answer is heard:
//!   it takes no lock, allocates nothing and frees nothing.
//!
//! Between them, wait-free queues of one producer and one consumer. The sounds go through one of
//! them, and come back through another once played, for the application's thread to free them as
//! it hands the next one over. Each sentence has a queue of its own ([`Clips`]), through which
//! the voice's thread hands its clips over as it decodes them.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use femtochess_platform::AudioSource;
use log::warn;
use rtrb::{Consumer, Producer, PushError, RingBuffer};

/// The sounds that may be handed over and not yet freed: minutes of sentences, and the room of
/// each queue, so that none is ever full.
const SOUNDS: usize = 128;

/// The samples decoded and not yet played that a new sentence waits for the others to come down to:
/// five seconds at 24 kHz, 240 KB. When a game goes faster than the voice, its sentences then wait
/// as names of clips, not as sound: a board's memory holds a minute of it, not three.
const AHEAD: usize = 120_000;

/// How long a sentence waits before it looks again whether anybody is to say it.
const LOOKS_AGAIN: Duration = Duration::from_millis(200);

/// The two ends of what sounds: the application's, and the loudspeaker's.
pub fn mixer() -> (Mixer, Playback) {
    let (handed, to_play) = RingBuffer::new(SOUNDS);
    let (played, to_free) = RingBuffer::new(SOUNDS);
    let shared = Arc::new(Shared::default());
    let mixer = Mixer {
        handed,
        to_free,
        shared: Arc::clone(&shared),
        next: 0,
        kept_from: 0,
        held: 0,
        sounding: 0,
    };
    let playback = Playback {
        to_play,
        played,
        queue: VecDeque::with_capacity(SOUNDS),
        shared,
    };
    (mixer, playback)
}

/// What the two ends and the voice's thread tell each other beside the queues.
#[derive(Debug, Default)]
struct Shared {
    /// The sounds numbered under it are forgotten.
    kept_from: AtomicUsize,
    /// The sentences not wholly decoded yet.
    decoding: AtomicUsize,
    /// The samples decoded and not yet freed, and who waits for fewer. The loudspeaker's end knows
    /// nothing of them.
    ahead: Mutex<usize>,
    fewer: Condvar,
    /// Rung as a sound is handed over, for a loudspeaker's thread that waits for one
    /// ([`AudioSource::wait`]): never held while something sounds.
    bell: Mutex<()>,
    rung: Condvar,
}

/// The application's end: hands the sounds over, and frees them once they are played.
#[derive(Debug)]
pub struct Mixer {
    handed: Producer<Numbered>,
    to_free: Consumer<Numbered>,
    shared: Arc<Shared>,
    /// The next sound's number.
    next: usize,
    /// The first sound handed over since [`Mixer::clear`].
    kept_from: usize,
    /// The sounds handed over and not yet freed, [`SOUNDS`] at most.
    held: usize,
    /// Those of them that were not forgotten.
    sounding: usize,
}

impl Mixer {
    /// Plays `samples` at once over the sentence being said, else after what is queued.
    pub fn cue(&mut self, samples: Arc<[i16]>) {
        if !samples.is_empty() {
            self.hand(Sound::Cue(CuePlaying {
                samples,
                at: 0,
                over: false,
            }));
        }
    }

    /// A sentence of at most `clips` clips after what is queued: where they go, as they come.
    pub fn sentence(&mut self, clips: usize) -> Clips {
        let (to_say, clips_to_come) = RingBuffer::new(clips);
        self.shared.decoding.fetch_add(1, Ordering::Relaxed);
        self.hand(Sound::Sentence(Sentence {
            to_come: clips_to_come,
            clips: Vec::with_capacity(clips),
            at: 0,
            begun: false,
        }));
        Clips {
            to_say,
            left: clips,
            decoding: Decoding(Arc::clone(&self.shared)),
        }
    }

    /// Stops what sounds, and forgets what is queued.
    pub fn clear(&mut self) {
        self.kept_from = self.next;
        self.sounding = 0;
        self.shared
            .kept_from
            .store(self.kept_from, Ordering::Release);
    }

    /// Something is queued or sounding.
    pub fn busy(&mut self) -> bool {
        self.free_played();
        self.sounding > 0
    }

    /// Every sentence handed over is decoded (or given up): what is queued plays without waiting
    /// for the voice.
    pub fn decoded(&self) -> bool {
        self.shared.decoding.load(Ordering::Acquire) == 0
    }

    fn hand(&mut self, sound: Sound) {
        self.free_played();
        let number = self.next;
        if self.held == SOUNDS {
            warn!("{SOUNDS} sounds wait already: one is not played");
            return;
        }
        if self.handed.push(Numbered { number, sound }).is_err() {
            warn!("no room for a sound: it is not played");
            return;
        }
        self.next += 1;
        self.held += 1;
        self.sounding += 1;
        // Taken for a moment, so that a thread about to wait has either seen the sound or waits.
        drop(
            self.shared
                .bell
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        self.shared.rung.notify_all();
    }

    /// The samples decoded and not yet freed.
    pub fn ahead(&self) -> usize {
        *self.shared.ahead()
    }

    /// Frees the sounds the loudspeaker is done with. The application does it now and then, for the
    /// voice's thread to go on.
    pub fn free_played(&mut self) {
        while let Ok(Numbered { number, .. }) = self.to_free.pop() {
            self.held -= 1;
            self.sounding -= usize::from(number >= self.kept_from);
        }
    }
}

impl Shared {
    /// Whole even after a panic: a number.
    fn ahead(&self) -> MutexGuard<'_, usize> {
        self.ahead.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A clip decoded, counted until it is freed: on the application's thread, or the voice's.
#[derive(Debug)]
struct Decoded {
    samples: Vec<i16>,
    shared: Arc<Shared>,
}

impl Decoded {
    fn new(samples: Vec<i16>, shared: &Arc<Shared>) -> Decoded {
        *shared.ahead() += samples.len();
        Decoded {
            samples,
            shared: Arc::clone(shared),
        }
    }
}

impl Drop for Decoded {
    fn drop(&mut self) {
        *self.shared.ahead() -= self.samples.len();
        self.shared.fewer.notify_all();
    }
}

/// Where the voice's thread puts the clips of a sentence, in turn. The sentence ends with it:
/// what follows is not held up, however the decoding ends.
#[derive(Debug)]
pub struct Clips {
    // The fields are dropped in this order: a sentence counted as decoded has its end.
    to_say: Producer<Decoded>,
    /// The clips it may still take.
    left: usize,
    decoding: Decoding,
}

impl Clips {
    /// Before its first clip: waits until the sentences before it are nearly said. Whether somebody
    /// is still to say this one.
    pub fn wait_for_the_others(&self) -> bool {
        let shared = &self.decoding.0;
        let mut ahead = shared.ahead();
        while *ahead > AHEAD && !self.to_say.is_abandoned() {
            let waited = shared.fewer.wait_timeout(ahead, LOOKS_AGAIN);
            ahead = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        !self.to_say.is_abandoned()
    }

    /// The next clip, decoded.
    pub fn push(&mut self, clip: Vec<i16>) {
        let room = self.left > 0;
        self.left = self.left.saturating_sub(1);
        let clip = Decoded::new(clip, &self.decoding.0);
        if !room || self.to_say.push(clip).is_err() {
            warn!("a clip more than the sentence was to have: it is not said");
        }
    }
}

/// Counts a sentence among those still decoded, until it is dropped.
#[derive(Debug)]
struct Decoding(Arc<Shared>);

impl Drop for Decoding {
    fn drop(&mut self) {
        self.0.decoding.fetch_sub(1, Ordering::Release);
    }
}

/// A sound and its place among all those handed over.
#[derive(Debug)]
struct Numbered {
    number: usize,
    sound: Sound,
}

#[derive(Debug)]
enum Sound {
    Cue(CuePlaying),
    Sentence(Sentence),
}

#[derive(Debug)]
struct CuePlaying {
    samples: Arc<[i16]>,
    /// The samples played.
    at: usize,
    /// Handed over while the sentence before it was being said: it sounds over that sentence, at
    /// once (after the cues handed before it).
    over: bool,
}

#[derive(Debug)]
struct Sentence {
    /// The clips decoded, until their producer is dropped.
    to_come: Consumer<Decoded>,
    /// The clips taken from there, the last one sounding. Its room is made for all of them, and
    /// they stay in it: they are freed with the sentence.
    clips: Vec<Decoded>,
    /// The samples played of the last one.
    at: usize,
    /// Its first samples are played: it is being said.
    begun: bool,
}

impl Sentence {
    /// The samples of the clip that sounds.
    fn rest(&self) -> &[i16] {
        self.clips
            .last()
            .map_or(&[], |clip| &clip.samples[self.at..])
    }

    /// Goes on to the next clip decoded once the last one is played: whether all are.
    fn ended(&mut self) -> bool {
        // Asked before the clips are looked at: none comes after it.
        let all_here = self.to_come.is_abandoned();
        while self.rest().is_empty() {
            let Ok(clip) = self.to_come.pop() else {
                return all_here;
            };
            self.clips.push(clip);
            self.at = 0;
        }
        false
    }
}

impl Sound {
    /// The samples ready to play in one go.
    fn ready(&self) -> usize {
        match self {
            Sound::Cue(cue) => cue.samples.len() - cue.at,
            Sound::Sentence(sentence) => sentence.rest().len(),
        }
    }

    fn is_being_said(&self) -> bool {
        matches!(self, Sound::Sentence(Sentence { begun: true, .. }))
    }

    /// Nothing is left of it, nor to come.
    fn ended(&mut self) -> bool {
        match self {
            Sound::Cue(cue) => cue.at >= cue.samples.len(),
            Sound::Sentence(sentence) => sentence.ended(),
        }
    }

    /// Adds its next `out.len()` samples (ready) to `out`.
    fn mix(&mut self, out: &mut [i16]) {
        let samples = match self {
            Sound::Cue(cue) => &cue.samples[cue.at..],
            Sound::Sentence(sentence) => sentence.rest(),
        };
        for (o, &s) in out.iter_mut().zip(samples) {
            *o = o.saturating_add(s);
        }
        match self {
            Sound::Cue(cue) => cue.at += out.len(),
            Sound::Sentence(sentence) => {
                sentence.at += out.len();
                sentence.begun = true;
            }
        }
    }
}

/// The loudspeaker's end: gives the samples of what was handed over (see the module's
/// documentation).
#[derive(Debug)]
pub struct Playback {
    to_play: Consumer<Numbered>,
    played: Producer<Numbered>,
    /// The sounds in the order they were handed over, the one sounding first. Its room is made
    /// for all of them.
    queue: VecDeque<Numbered>,
    shared: Arc<Shared>,
}

impl Playback {
    /// Takes what was handed over since the last time.
    fn take_handed(&mut self) {
        let kept_from = self.shared.kept_from.load(Ordering::Acquire);
        self.give_back_all(|sound| sound.number < kept_from);
        while let Ok(mut handed) = self.to_play.pop() {
            if handed.number < kept_from {
                self.give_back(handed);
                continue;
            }
            self.give_back_ended();
            if let Sound::Cue(cue) = &mut handed.sound {
                let mut before = self.queue.iter().map(|s| &s.sound);
                cue.over = before.next().is_some_and(Sound::is_being_said)
                    && before.all(|s| matches!(s, Sound::Cue(_)));
            }
            self.queue.push_back(handed);
        }
    }

    fn give_back_ended(&mut self) {
        self.give_back_all(|sound| sound.sound.ended());
    }

    /// Gives back the sounds that are `done`.
    fn give_back_all(&mut self, done: impl Fn(&mut Numbered) -> bool) {
        for i in (0..self.queue.len()).rev() {
            if done(&mut self.queue[i])
                && let Some(sound) = self.queue.remove(i)
            {
                self.give_back(sound);
            }
        }
    }

    /// Gives a sound back to the application's thread, which frees it.
    fn give_back(&mut self, sound: Numbered) {
        if let Err(PushError::Full(sound)) = self.played.push(sound) {
            // Never: the application lets no more sounds go than there is room for. Kept rather
            // than freed here.
            self.queue.push_back(sound);
        }
    }
}

impl AudioSource for Playback {
    fn fill(&mut self, out: &mut [i16]) -> bool {
        out.fill(0);
        self.take_handed();
        let mut at = 0;
        loop {
            self.give_back_ended();
            let mut sounds = self.queue.iter_mut().map(|s| &mut s.sound);
            let Some(first) = sounds.next() else {
                break;
            };
            // The first sound plays, and a cue over the sentence being said with it.
            let said = first.is_being_said();
            let over = sounds
                .next()
                .filter(|s| said && matches!(s, Sound::Cue(CuePlaying { over: true, .. })));
            let n = match (&over, first.ready()) {
                (None, ready) => ready,
                // The sentence waits for its next clip; the cue goes on.
                (Some(cue), 0) => cue.ready(),
                (Some(cue), ready) => ready.min(cue.ready()),
            }
            .min(out.len() - at);
            if n == 0 {
                break;
            }
            let part = &mut out[at..at + n];
            if first.ready() > 0 {
                first.mix(part);
            }
            if let Some(cue) = over {
                cue.mix(part);
            }
            at += n;
        }
        !self.queue.is_empty()
    }

    fn wait(&mut self, timeout: Duration) -> bool {
        self.take_handed();
        self.give_back_ended();
        if self.queue.is_empty() {
            let Shared { bell, rung, .. } = &*self.shared;
            let bell = bell.lock().unwrap_or_else(PoisonError::into_inner);
            let waited = rung.wait_timeout_while(bell, timeout, |()| self.to_play.is_empty());
            drop(waited.unwrap_or_else(PoisonError::into_inner));
            self.take_handed();
        }
        !self.queue.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_random::Xorshift32;

    /// The sounds handed over, the voice decoding them one after another, and the loudspeaker.
    struct Rig {
        mixer: Mixer,
        playback: Playback,
        /// The sentences the voice has not finished, the one it decodes first.
        decoding: VecDeque<Voiced>,
        /// A cue was handed over since the last buffer.
        cue: bool,
    }

    /// A sentence the voice has still to finish.
    struct Voiced {
        clips: Clips,
        /// Nothing of it was decoded yet.
        silent: bool,
    }

    impl Rig {
        fn new() -> Rig {
            let (mixer, playback) = mixer();
            Rig {
                mixer,
                playback,
                decoding: VecDeque::new(),
                cue: false,
            }
        }

        fn cue(&mut self, samples: Vec<i16>) {
            self.cue |= !samples.is_empty();
            self.mixer.cue(samples.into());
        }

        fn sentence(&mut self, clips: usize) {
            let clips = self.mixer.sentence(clips);
            self.decoding.push_back(Voiced {
                clips,
                silent: true,
            });
        }

        /// The voice decodes the next clip of the sentence it is at, if there is one.
        fn clip(&mut self, samples: Vec<i16>) {
            if let Some(sentence) = self.decoding.front_mut()
                && sentence.clips.left > 0
            {
                sentence.silent &= samples.is_empty();
                sentence.clips.push(samples);
            }
        }

        /// The voice is done with the sentence it is at, all its clips decoded or not.
        fn finish(&mut self) {
            self.decoding.pop_front();
        }

        /// The voice would give up a sentence without a sound just after a cue, in the same
        /// buffer: whether that sentence still held up the cue is a race between two threads.
        fn races(&self) -> bool {
            self.cue && self.decoding.front().is_some_and(|s| s.silent)
        }

        fn clear(&mut self) {
            self.mixer.clear();
        }

        fn fill(&mut self, out: &mut [i16]) -> bool {
            self.cue = false;
            self.playback.fill(out)
        }
    }

    struct Chance(Xorshift32);

    impl Chance {
        fn below(&mut self, n: usize) -> usize {
            self.0.draw() as usize % n
        }

        /// Up to `most` samples, loud enough for two sounds together to reach the full scale.
        fn samples(&mut self, most: usize) -> Vec<i16> {
            let n = self.below(most + 1);
            (0..n).map(|_| self.below(65_536) as u16 as i16).collect()
        }
    }

    /// What the loudspeaker plays of 400 sequences of sounds handed over, decoded and cleared
    /// between the buffers it takes: each sample, and whether more was to come after each buffer.
    #[test]
    fn plays_the_same_samples_whatever_is_handed_over_and_when() {
        let mut played = crc32fast::Hasher::new();
        let mut heard = 0;
        for seed in 1..=400 {
            let mut chance = Chance(Xorshift32::after(seed));
            let mut rig = Rig::new();
            let take = |rig: &mut Rig, n: usize| {
                let mut out = vec![0x5555; n];
                let more = rig.fill(&mut out);
                (out, more)
            };
            let mut buffers = Vec::new();
            for _ in 0..300 {
                match chance.below(100) {
                    0..12 => rig.cue(chance.samples(300)),
                    12..20 => rig.sentence(chance.below(5)),
                    20..40 => rig.clip(chance.samples(400)),
                    40..50 if rig.races() => {}
                    40..50 => rig.finish(),
                    50 => rig.clear(),
                    _ => buffers.push(take(&mut rig, 1 + chance.below(300))),
                }
            }
            buffers.push(take(&mut rig, 256));
            while !rig.decoding.is_empty() {
                rig.finish();
            }
            while buffers.last().is_none_or(|(_, more)| *more) {
                buffers.push(take(&mut rig, 256));
            }
            for (out, more) in buffers {
                heard += out.iter().filter(|&&s| s != 0).count();
                for sample in out {
                    played.update(&sample.to_le_bytes());
                }
                played.update(&[u8::from(more)]);
            }
        }
        assert_eq!((heard, played.finalize()), (2_956_412, 0x741f_28e9));
    }
}
