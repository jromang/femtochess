//! The audio callback's bargain: it allocates nothing and frees nothing, whatever the
//! application's and the voice's threads hand over meanwhile, and what it has played is freed on
//! the application's.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use allocation_counter::{AllocationInfo, measure};
use femtochess_audio::mixer::{Clips, Playback, mixer};
use femtochess_platform::AudioSource;

/// Memory neither taken nor given back.
fn untouched(memory: &AllocationInfo) -> bool {
    (memory.count_total, memory.count_current) == (0, 0)
}

/// Fills a buffer, as the callback does: whether more is to come.
fn fill(playback: &mut Playback, out: &mut [i16]) -> bool {
    let mut more = false;
    let memory = measure(|| more = playback.fill(out));
    assert!(untouched(&memory), "in the callback: {memory:?}");
    more
}

/// The counter sees what the callback must not do.
#[test]
fn the_counter_sees_memory_taken_and_freed() {
    let mut kept = None;
    assert!(!untouched(&measure(|| kept = Some(vec![0i16; 100]))));
    assert!(!untouched(&measure(|| drop(kept.take()))));
}

#[test]
fn what_was_played_is_freed_by_the_application() {
    let (mut mixer, mut playback) = mixer();
    let samples: Arc<[i16]> = vec![1; 1000].into();
    let cue = Arc::downgrade(&samples);
    mixer.cue(samples);
    let mut sentence = mixer.sentence(3);
    for n in [300, 0, 500] {
        sentence.push(vec![2; n]);
    }
    drop(sentence);
    let mut out = [0; 256];
    while fill(&mut playback, &mut out) {}
    assert!(cue.upgrade().is_some(), "freed in the callback");
    assert!(!mixer.busy());
    assert!(cue.upgrade().is_none(), "never freed");
}

#[test]
fn what_is_cleared_stops_and_is_freed_by_the_application() {
    let (mut mixer, mut playback) = mixer();
    let mut out = [0; 256];
    let mut sentence = mixer.sentence(2);
    sentence.push(vec![2; 1000]);
    assert!(fill(&mut playback, &mut out));
    assert_eq!(out, [2; 256]);
    let samples: Arc<[i16]> = vec![1; 1000].into();
    let cue = Arc::downgrade(&samples);
    mixer.cue(samples);
    mixer.clear();
    assert!(!mixer.busy());
    // The voice goes on for a while: nobody hears it.
    sentence.push(vec![2; 1000]);
    assert!(!fill(&mut playback, &mut out));
    assert_eq!(out, [0; 256]);
    mixer.cue(vec![3; 256].into());
    assert!(cue.upgrade().is_none(), "never freed");
    assert!(mixer.busy());
    fill(&mut playback, &mut out);
    assert_eq!(out, [3; 256]);
}

/// More sounds than there is room for: those already handed over are all heard, and the room is
/// there again once they are.
#[test]
fn too_many_sounds_do_not_reach_the_callback() {
    let (mut mixer, mut playback) = mixer();
    let mut heard = Vec::new();
    for _ in 0..2 {
        for _ in 0..1000 {
            mixer.cue(vec![1; 10].into());
        }
        let mut out = [0; 64];
        let mut samples = 0;
        while fill(&mut playback, &mut out) {
            samples += out.iter().filter(|&&s| s == 1).count();
        }
        samples += out.iter().filter(|&&s| s == 1).count();
        heard.push(samples);
    }
    assert!((640..10_000).contains(&heard[0]), "{heard:?}");
    assert_eq!(heard[0], heard[1]);
}

/// The loudspeaker's thread waits for a sound, and is woken by it.
#[test]
fn a_sound_wakes_a_loudspeaker_that_waits() {
    let (mut mixer, mut playback) = mixer();
    assert!(!playback.wait(Duration::ZERO));
    let waiting = std::thread::spawn(move || playback.wait(Duration::from_mins(1)));
    let begun = Instant::now();
    mixer.cue(vec![1; 10].into());
    assert!(waiting.join().expect("the loudspeaker's thread"));
    assert!(begun.elapsed() < Duration::from_secs(30), "not woken");
}

/// The application's thread and the voice's hand over cues and sentences as fast as they can,
/// while the loudspeaker's takes its buffers: every sample is heard, and the callback leaves the
/// memory alone.
#[test]
fn three_threads_at_once() {
    const SENTENCES: usize = 3000;
    let (mut mixer, mut playback) = mixer();
    let (to_voice, asked) = mpsc::channel::<Clips>();
    let done = AtomicBool::new(false);
    let (loud, soft) = std::thread::scope(|threads| {
        threads.spawn(|| {
            for mut clips in asked {
                for n in 0..4 {
                    clips.push(vec![1; 50 * n]);
                }
            }
        });
        let heard = threads.spawn(|| {
            let mut out = [0; 256];
            let mut heard = (0, 0);
            loop {
                // Asked before the buffer is filled: nothing is handed over after it.
                let last = done.load(Ordering::Acquire);
                let more = fill(&mut playback, &mut out);
                for sample in out {
                    // A cue may sound over a sentence, never over another cue.
                    heard.0 += usize::from(sample >= 100);
                    heard.1 += usize::from(sample % 100 == 1);
                }
                if last && !more {
                    return heard;
                }
            }
        });
        for n in 1..=SENTENCES {
            mixer.cue(vec![100; 60].into());
            to_voice.send(mixer.sentence(4)).expect("the voice listens");
            // Fifty announcements at a time: there is room for them.
            while n % 50 == 0 && mixer.busy() {
                std::thread::yield_now();
            }
        }
        drop(to_voice);
        done.store(true, Ordering::Release);
        heard.join().expect("the loudspeaker's thread")
    });
    assert_eq!((loud, soft), (60 * SENTENCES, 300 * SENTENCES));
    assert!(!mixer.busy());
}
