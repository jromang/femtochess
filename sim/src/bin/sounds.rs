//! The game's sounds, to listen to: `femtochess-sounds DIR` writes one WAV file per cue,
//! `femtochess-sounds --play` plays them in turn, `--check` only opens the sound card.

#[path = "../speaker.rs"]
mod speaker;

use std::time::Duration;

use femtochess_audio::Cue;
use femtochess_audio::synth::render;
use femtochess_platform::AudioOut;

/// A 16-bit mono WAV file.
fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend(b"RIFF");
    out.extend((36 + data_len).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes()); // PCM
    out.extend(1u16.to_le_bytes()); // mono
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data_len.to_le_bytes());
    for s in samples {
        out.extend(s.to_le_bytes());
    }
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arg = std::env::args()
        .nth(1)
        .ok_or("usage: femtochess-sounds DIR | --play | --check")?;
    match arg.as_str() {
        "--check" => {
            let speaker = speaker::Speaker::open()?;
            println!("sound card open at {} Hz", speaker.sample_rate());
        }
        "--play" => {
            let mut speaker = speaker::Speaker::open()?;
            for cue in Cue::ALL {
                println!("{cue:?}");
                let samples = render(cue, speaker.sample_rate());
                let seconds = samples.len() as f64 / f64::from(speaker.sample_rate());
                speaker.play(&samples);
                std::thread::sleep(Duration::from_secs_f64(seconds + 0.6));
            }
        }
        dir => {
            std::fs::create_dir_all(dir)?;
            for cue in Cue::ALL {
                let path = std::path::Path::new(dir).join(format!("{cue:?}.wav"));
                std::fs::write(&path, wav(&render(cue, 48_000), 48_000))?;
                println!("{}", path.display());
            }
        }
    }
    Ok(())
}
