//! What a network understands of recorded phrases (#104):
//!
//! ```sh
//! uv run tools/voice-commands/train.py VOICES fr MODEL.pt --sounds FOLDER
//! cargo run --release -p femtochess-voice-commands --example measure -- fr NETWORK FOLDER
//! ```
//!
//! FOLDER holds `phrases.tsv`, a line a phrase: its kind, its sound (16 kHz, 16 bits, one channel,
//! no header), the position it is said in and its text ("-" for talk that is not for the board).

#![expect(clippy::print_stdout, reason = "a tool's report")]

use std::collections::BTreeMap;
use std::error::Error;
use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, Instant};

use femtochess_i18n::Language;
use femtochess_test_support::position;
use femtochess_voice_commands::{Answer, Meaning, Order, Question, RATE, Recogniser};

#[derive(Default)]
struct Count {
    phrases: usize,
    right: usize,
    /// The right move is one of the two asked about.
    asked: usize,
    missed: usize,
    wrong: usize,
    spent: Duration,
    sound: Duration,
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [language, network, folder] = &args[..] else {
        return Err("LANGUAGE NETWORK FOLDER".into());
    };
    let language = Language::from_code(language).ok_or("an unknown language")?;
    let recogniser = Recogniser::open(language, File::open(network)?)?;
    let folder = Path::new(folder);
    let mut counts: BTreeMap<String, Count> = BTreeMap::new();
    for line in fs::read_to_string(folder.join("phrases.tsv"))?.lines() {
        let [kind, file, fen, text] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err(format!("not a phrase: {line}").into());
        };
        let sound: Vec<f32> = fs::read(folder.join(file))?
            .as_chunks()
            .0
            .iter()
            .map(|&bytes| f32::from(i16::from_le_bytes(bytes)) / 32768.0)
            .collect();
        let position = position(fen);
        let question = Question::Turn(&position, &Order::ALL);
        let started = Instant::now();
        let scores = recogniser.scores(&sound, question);
        let count = counts.entry(kind.to_string()).or_default();
        count.spent += started.elapsed();
        count.sound += Duration::from_secs_f32(sound.len() as f32 / RATE as f32);
        count.phrases += 1;
        let expected = recogniser.read(text, question);
        let (free, nothing) = (scores.free, scores.nothing);
        let margins: Vec<f32> = scores
            .meanings
            .iter()
            .take(2)
            .map(|(s, _)| free - s)
            .collect();
        let (told, words) = match scores.answer() {
            Answer::Heard(heard) if expected.contains(&heard.meaning) => {
                count.right += 1;
                ("right", heard.words)
            }
            Answer::Heard(heard) => {
                count.wrong += 1;
                ("WRONG", heard.words)
            }
            Answer::Unsure(two) => {
                if two.iter().any(|&m| expected.contains(&Meaning::Move(m))) {
                    count.asked += 1;
                } else {
                    count.wrong += 1;
                }
                ("asked", format!("{} / {}", two[0], two[1]))
            }
            Answer::Missed => {
                count.missed += 1;
                ("missed", String::new())
            }
        };
        println!(
            "{kind}\t{told}\t{text}\t{words}\t{margins:.1?}\t{:.1}",
            free - nothing
        );
    }
    for (kind, c) in counts {
        let part = |n: usize| 100.0 * n as f32 / c.phrases as f32;
        println!(
            "= {kind}: {} phrases, right {:.1}%, asked {:.1}%, missed {:.1}%, wrong {:.1}%; \
             {:.1} ms a second of sound",
            c.phrases,
            part(c.right),
            part(c.asked),
            part(c.missed),
            part(c.wrong),
            1000.0 * c.spent.as_secs_f32() / c.sound.as_secs_f32(),
        );
    }
    Ok(())
}
