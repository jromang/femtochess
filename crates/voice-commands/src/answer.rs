//! From what the network told to what was meant: each phrase that may be said is given its
//! likelihood, whatever the time each word took (CTC), and the likeliest wins, if it is likely
//! enough, and more than the others.

use std::io::Read;

use femtochess_i18n::Language;
use shakmaty::Move;

use crate::network::{Error, Network, Told};
use crate::phrases::{Meaning, Phrase, Question, Vocabulary};
use crate::words::Lines;
use crate::{RATE, bands};

/// How much less likely than the best a second meaning must be, for the best to be taken without
/// asking; and how much less likely than what the network heard, free of any grammar, the best may
/// be to be believed. In natural logarithms, set on French voices never heard in training
/// (`examples/measure.rs`, #104): one move in thirty said with letters is asked about, which halves
/// those misunderstood.
const SURE: f32 = 3.0;
const BELIEVED: f32 = 8.0;

/// What a phrase was understood as.
#[derive(Clone, Debug, PartialEq)]
pub struct Understood {
    pub meaning: Meaning,
    /// The phrase, as the player is shown it: "knight Foxtrot 3".
    pub words: String,
}

/// What the recogniser answers.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Heard(Understood),
    /// One of these two moves, the likelier first: ask which.
    Unsure([Move; 2]),
    /// None of what may be said.
    Missed,
}

/// Understands the phrases of a language.
#[derive(Debug)]
pub struct Recogniser {
    language: Language,
    network: Network,
    vocabulary: Vocabulary,
}

/// How likely the likeliest way to say each meaning is.
#[derive(Clone, Debug)]
pub struct Scores {
    /// The likeliest first.
    pub meanings: Vec<(f32, Understood)>,
    /// What the network heard, free of any grammar.
    pub free: f32,
    /// That no word it knows was said.
    pub nothing: f32,
}

impl Recogniser {
    /// Reads the network of a language.
    pub fn open(language: Language, source: impl Read) -> Result<Recogniser, Error> {
        let network = Network::read(source)?;
        if network.language() != language.code() {
            return Err(Error::Language(network.language().to_string()));
        }
        let vocabulary = Vocabulary::new(Lines::of(language), network.tokens())?;
        Ok(Recogniser {
            language,
            network,
            vocabulary,
        })
    }

    /// All that `text` means as an answer to `question`: two moves, if it is said of both.
    pub fn read(&self, text: &str, question: &Question) -> Vec<Meaning> {
        let words = Lines::of(self.language).split(text);
        let said = |phrase: &Phrase| {
            let names = phrase
                .tokens
                .iter()
                .map(|&t| &self.network.tokens()[usize::from(t)]);
            names.eq(&words)
        };
        let phrases = self.vocabulary.phrases(question);
        phrases
            .iter()
            .filter(|p| said(p))
            .map(|p| p.meaning)
            .collect()
    }

    /// What `sound`, a phrase at [`RATE`], answers to `question`.
    pub fn understand(&self, sound: &[f32], question: &Question) -> Answer {
        self.scores(sound, question).answer()
    }

    /// How likely each answer to `question` is: what [`Recogniser::understand`] decides on.
    pub fn scores(&self, sound: &[f32], question: &Question) -> Scores {
        debug_assert_eq!(RATE, 16_000, "the rate that the bands are made for");
        let told = self.network.listen(&bands::hear(sound));
        let mut best: Vec<(f32, Phrase)> = Vec::new();
        for phrase in self.vocabulary.phrases(question) {
            let score = likelihood(&told, &phrase.tokens);
            match best.iter_mut().find(|(_, p)| p.meaning == phrase.meaning) {
                Some(known) if known.0 >= score => {}
                Some(known) => *known = (score, phrase),
                None => best.push((score, phrase)),
            }
        }
        best.sort_by(|a, b| b.0.total_cmp(&a.0));
        let understood = |(score, phrase): (f32, Phrase)| {
            let words = self.vocabulary.write(&phrase.tokens);
            let meaning = phrase.meaning;
            (score, Understood { meaning, words })
        };
        Scores {
            meanings: best.into_iter().map(understood).collect(),
            free: freely(&told),
            nothing: likelihood(&told, &[]),
        }
    }
}

impl Scores {
    /// The answer, when it is clear enough.
    pub fn answer(self) -> Answer {
        let mut meanings = self.meanings.into_iter();
        let Some((score, best)) = meanings
            .next()
            .filter(|(score, _)| self.free - score < BELIEVED && *score > self.nothing)
        else {
            return Answer::Missed;
        };
        let second = meanings.next().filter(|(second, _)| score - second < SURE);
        match (best.meaning, second.map(|(_, other)| other.meaning)) {
            (_, None) => Answer::Heard(best),
            (Meaning::Move(a), Some(Meaning::Move(b))) => Answer::Unsure([a, b]),
            // Nobody wants to be asked between a move and an order.
            _ => Answer::Missed,
        }
    }
}

/// The logarithm of the likelihood of the likeliest tokens, step by step.
fn freely(told: &Told) -> f32 {
    told.steps()
        .map(|step| step.iter().copied().fold(0.0, f32::max).ln())
        .sum()
}

/// The logarithm of the likelihood that `phrase` was said: the sum over all the ways to spread its
/// tokens over the steps, with "none" (token 0) between them (Graves et al., 2006).
fn likelihood(told: &Told, phrase: &[u8]) -> f32 {
    // Even places are "none", odd ones the phrase's tokens.
    let places = 2 * phrase.len() + 1;
    let token = |place: usize| {
        if place.is_multiple_of(2) {
            0
        } else {
            phrase[place / 2]
        }
    };
    let mut now = vec![0.0f32; places + 2];
    // Two places before the first spare the loop its edges; the phrase starts from the second.
    now[1] = 1.0;
    let mut log = 0.0;
    for step in told.steps() {
        let mut sum = 0.0;
        for place in (0..places).rev() {
            let token = token(place);
            let mut from = now[place + 2] + now[place + 1];
            // A token may follow another one, or start the phrase, without a "none" before it,
            // unless it is the same said twice.
            if token != 0 && (place < 2 || phrase[place / 2 - 1] != token) {
                from += now[place];
            }
            now[place + 2] = from * step[usize::from(token)];
            sum += now[place + 2];
        }
        now[1] = 0.0;
        // Kept near 1: many small numbers multiplied would soon be none.
        if sum < 1e-10 {
            if sum <= 0.0 {
                return f32::NEG_INFINITY;
            }
            for x in &mut now {
                *x /= sum;
            }
            log += sum.ln();
        }
    }
    log + (now[places + 1] + now[places]).ln()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Steps in which one token is likely, the others hardly.
    fn told(tokens: usize, likely: &[usize]) -> Told {
        let likely = likely.iter().flat_map(|&best| {
            (0..tokens).map(move |t| {
                if t == best {
                    0.9
                } else {
                    0.1 / (tokens - 1) as f32
                }
            })
        });
        Told {
            tokens,
            likely: likely.collect(),
        }
    }

    /// The likelihood by its definition: every path of tokens, kept if it reads as the phrase.
    fn by_paths(told: &Told, phrase: &[u8]) -> f32 {
        let steps: Vec<&[f32]> = told.steps().collect();
        let count = told.tokens.pow(steps.len() as u32);
        let mut total = 0.0;
        for path in 0..count {
            let (mut rest, mut said, mut last, mut likely) = (path, Vec::new(), 0, 1.0);
            for step in &steps {
                let token = rest % told.tokens;
                rest /= told.tokens;
                likely *= step[token];
                if token != 0 && token != last {
                    said.push(token as u8);
                }
                last = token;
            }
            if said == phrase {
                total += likely;
            }
        }
        total.ln()
    }

    #[test]
    fn the_likelihood_is_the_sum_of_the_paths() {
        let told = told(3, &[0, 1, 1, 0, 1, 2]);
        for phrase in [&[1][..], &[1, 1], &[1, 1, 2], &[2, 1], &[1, 2, 1, 2]] {
            let (fast, slow) = (likelihood(&told, phrase), by_paths(&told, phrase));
            assert!((fast - slow).abs() < 1e-4, "{phrase:?}: {fast} {slow}");
        }
    }

    #[test]
    fn a_long_phrase_keeps_its_precision() {
        // 1.2 s of "none" between two words, ten times: the numbers are kept from vanishing.
        let steps: Vec<usize> = (0..400)
            .map(|i| if i % 40 == 5 { 1 + i / 40 % 2 } else { 0 })
            .collect();
        let told = told(3, &steps);
        let phrase: Vec<u8> = (0..10).map(|i| 1 + i % 2).collect();
        let score = likelihood(&told, &phrase);
        assert!(score > freely(&told) && score < 0.0, "{score}");
        assert!(likelihood(&told, &[2; 10]) < score);
    }

    #[test]
    fn more_words_than_steps_were_not_said() {
        let told = told(3, &[1, 2]);
        assert_eq!(likelihood(&told, &[1, 2, 1]), f32::NEG_INFINITY);
    }
}
