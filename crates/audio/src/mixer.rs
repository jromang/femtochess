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
