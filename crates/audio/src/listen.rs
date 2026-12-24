//! Hearing where a spoken phrase starts and ends (#104), as the recording page does
//! (`tools/installer/voice/audio.js`): a voice is what is louder than the room for a tenth of a
//! second, and the phrase is over once it has been silent for a while.

use std::ops::Range;

/// The level of `samples` (−1 to 1) in dBFS, their mean power's.
pub fn level(samples: &[f32]) -> f32 {
    let power: f32 = samples.iter().map(|x| x * x).sum();
    10.0 * (power / samples.len().max(1) as f32 + 1e-12).log10()
}

/// The room's noise: the level that a fifth of the blocks' `levels` are under, so that a door or a
/// word among them does not count.
pub fn noise(levels: &[f32]) -> f32 {
    let mut levels = levels.to_vec();
    levels.sort_by(f32::total_cmp);
    levels.get(levels.len() / 5).copied().unwrap_or(-100.0)
}

/// What seems wrong with a phrase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    TooLoud,
    Faint,
    /// For its length.
    Short,
}

/// Follows a phrase in the sound that comes.
#[derive(Clone, Debug)]
pub struct Listener {
    rate: usize,
    /// What is louder than this is a voice, in dBFS.
    threshold: f32,
    /// The silence that ends the phrase, and what is kept of the room on each side, in samples.
    silence: usize,
    before: usize,
    after: usize,
    length: usize,
    levels: Vec<f32>,
    /// Where the sound that may be a voice started, and how long it was loud.
    start: Option<usize>,
    loud: usize,
    voice: Option<Range<usize>>,
}

impl Listener {
    /// In a room of this `noise`, a phrase over after `silence` seconds.
    pub fn new(rate: u32, noise: f32, silence: f32) -> Listener {
        let samples = |seconds: f32| (seconds * rate as f32) as usize;
        Listener {
            rate: rate as usize,
            threshold: (noise + 12.0).clamp(-55.0, -25.0),
            silence: samples(silence),
            // A short first word ("fou"), then a pause, is not yet a voice; and the breath of a
            // last "t" or "k", too faint to be one, comes after it.
            before: samples(0.6),
            after: samples(0.6),
            length: 0,
            levels: Vec::new(),
            start: None,
            loud: 0,
            voice: None,
        }
    }

    /// Takes a block of `samples` samples at `level`; whether the phrase is over.
    pub fn push(&mut self, samples: usize, level: f32) -> bool {
        let at = self.length;
        self.length += samples;
        self.levels.push(level);
        if level > self.threshold {
            self.loud += samples;
            let start = *self.start.get_or_insert(at);
            // A click is not a voice.
            if self.loud * 10 >= self.rate {
                let from = self.voice.as_ref().map_or(start, |voice| voice.start);
                self.voice = Some(from..self.length);
            }
        } else if self.voice.is_none()
            && self
                .start
                .is_some_and(|start| (at - start) * 10 > self.rate * 3)
        {
            self.start = None;
            self.loud = 0;
        }
        self.voice
            .as_ref()
            .is_some_and(|voice| self.length - voice.end >= self.silence)
    }

    /// The samples listened to so far.
    pub fn length(&self) -> usize {
        self.length
    }

    /// The room's noise, in what was heard: for the next phrase.
    pub fn room(&self) -> f32 {
        noise(&self.levels)
    }

    /// What seems wrong with the phrase, of so many `letters`, `peak` its loudest sample. The
    /// fastest reader so far takes 0.036 s a letter.
    pub fn problem(&self, peak: f32, letters: usize) -> Option<Problem> {
        if peak >= 0.985 {
            return Some(Problem::TooLoud);
        }
        let mut loud: Vec<f32> = self.levels.clone();
        loud.retain(|&level| level > self.threshold);
        loud.sort_by(f32::total_cmp);
        if loud
            .get(loud.len() * 9 / 10)
            .is_none_or(|&level| level < -42.0)
        {
            return Some(Problem::Faint);
        }
        let seconds = self.loud as f32 / self.rate as f32;
        (seconds < 0.028 * letters as f32).then_some(Problem::Short)
    }

    /// Whether a voice was heard.
    pub fn heard(&self) -> bool {
        self.voice.is_some()
    }

    /// The phrase, with a little of the room on each side; everything if no voice was heard.
    pub fn phrase(&self) -> Range<usize> {
        match &self.voice {
            Some(voice) => {
                voice.start.saturating_sub(self.before)..(voice.end + self.after).min(self.length)
            }
            None => 0..self.length,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 24_000;
    const BLOCK: usize = 256;

    /// Pushes `seconds` at `level`; when the phrase is over, how long it had listened.
    fn hear(listener: &mut Listener, seconds: f32, level: f32) -> Option<f32> {
        let blocks = (seconds * RATE as f32) as usize / BLOCK;
        (0..blocks).find_map(|_| {
            listener
                .push(BLOCK, level)
                .then(|| listener.length() as f32 / RATE as f32)
        })
    }

    #[test]
    fn a_phrase_between_two_silences() {
        let mut listener = Listener::new(RATE, -60.0, 1.0);
        assert_eq!(hear(&mut listener, 2.0, -60.0), None);
        assert_eq!(hear(&mut listener, 0.8, -20.0), None);
        // A pause inside it does not end it.
        assert_eq!(hear(&mut listener, 0.5, -60.0), None);
        assert_eq!(hear(&mut listener, 0.6, -20.0), None);
        let over = hear(&mut listener, 3.0, -60.0).expect("over");
        assert!((4.8..5.0).contains(&over), "{over}");
        let phrase = listener.phrase();
        let seconds = phrase.len() as f32 / RATE as f32;
        assert!((3.0..3.2).contains(&seconds), "{seconds}");
        assert_eq!(listener.room(), -60.0);
    }

    #[test]
    fn a_click_is_not_a_voice() {
        let mut listener = Listener::new(RATE, -60.0, 1.0);
        for _ in 0..20 {
            assert_eq!(hear(&mut listener, 0.03, -10.0), None);
            assert_eq!(hear(&mut listener, 1.0, -60.0), None);
        }
        assert!(!listener.heard());
        assert_eq!(listener.phrase(), 0..listener.length());
    }

    #[test]
    fn what_seems_wrong() {
        let read = |seconds, level, peak| {
            let mut listener = Listener::new(RATE, -60.0, 1.0);
            hear(&mut listener, 1.0, -60.0);
            hear(&mut listener, seconds, level);
            listener.problem(peak, "cavalier f trois".len())
        };
        assert_eq!(read(0.9, -20.0, 0.3), None);
        assert_eq!(read(0.3, -20.0, 0.3), Some(Problem::Short));
        assert_eq!(read(0.9, -45.0, 0.01), Some(Problem::Faint));
        assert_eq!(read(0.9, -10.0, 1.0), Some(Problem::TooLoud));
    }

    #[test]
    fn levels() {
        assert!((level(&[0.5; 100]) + 6.02).abs() < 0.01);
        // A noise during most of the listening does not hide the room's.
        assert_eq!(noise(&[-60.0, -20.0, -61.0, -29.0, -30.0]), -60.0);
        assert_eq!(noise(&[]), -100.0);
        // A noisy room raises what counts as a voice, within bounds.
        assert_eq!(Listener::new(RATE, -45.0, 1.0).threshold, -33.0);
        assert_eq!(Listener::new(RATE, -90.0, 1.0).threshold, -55.0);
    }
}
