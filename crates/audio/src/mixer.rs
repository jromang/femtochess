//! What sounds, and in what order: the cues at once, the voice's sentences in turn.
//!
//! [`Mixer`] is the platform's [`AudioSource`], which the loudspeaker's own thread takes its
//! samples from. What is handed to it sounds in that order, one after another, except that a cue
//! does not wait for a sentence already being said: it sounds over it at once (a click as a piece
//! is put down, while the engine's move is said). So a cue sounds before the sentence handed after
//! it (an announcement's cue, then its sentence), announcements handed together keep their order,
//! and nothing is cut: a sentence waits for the one being said, as a cue handed behind a sentence
//! not yet begun waits for it.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use femtochess_platform::AudioSource;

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
    pub(crate) fn sentence(&self) -> u64 {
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
    pub(crate) fn extend(&self, number: u64, clip: &[i16]) {
        if let Some(Sound::Sentence { samples, .. }) = self.lock().sentence(number) {
            samples.extend(clip);
        }
    }

    /// Sentence `number` has all its clips.
    pub(crate) fn finish(&self, number: u64) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The sounds handed over, the voice decoding them one after another, and the loudspeaker.
    struct Rig {
        mixer: Mixer,
        decoding: VecDeque<Decoding>,
        /// A cue was handed over since the last buffer.
        cue: bool,
    }

    /// A sentence the voice has still to finish.
    struct Decoding {
        number: u64,
        /// The clips to come.
        clips: usize,
        /// Nothing of it was decoded yet.
        silent: bool,
    }

    impl Rig {
        fn new() -> Rig {
            Rig {
                mixer: Mixer::default(),
                decoding: VecDeque::new(),
                cue: false,
            }
        }

        fn cue(&mut self, samples: Vec<i16>) {
            self.cue |= !samples.is_empty();
            self.mixer.cue(samples.into());
        }

        fn sentence(&mut self, clips: usize) {
            let number = self.mixer.sentence();
            self.decoding.push_back(Decoding {
                number,
                clips,
                silent: true,
            });
        }

        /// The voice decodes the next clip of the sentence it is at, if there is one.
        fn clip(&mut self, samples: Vec<i16>) {
            if let Some(sentence) = self.decoding.front_mut()
                && sentence.clips > 0
            {
                sentence.clips -= 1;
                sentence.silent &= samples.is_empty();
                self.mixer.extend(sentence.number, &samples);
            }
        }

        /// The voice is done with the sentence it is at, all its clips decoded or not.
        fn finish(&mut self) {
            if let Some(sentence) = self.decoding.pop_front() {
                self.mixer.finish(sentence.number);
            }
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
            self.mixer.fill(out)
        }
    }

    /// Numbers drawn from a seed (Marsaglia's xorshift).
    struct Chance(u32);

    impl Chance {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 as usize % n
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
            let mut chance = Chance(seed);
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
