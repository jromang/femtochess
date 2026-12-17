//! For listening: the clips of the card's voices that sound different when decoded alone, each
//! twice in a row, first decoded with the whole stream (rookstudio's way), then alone (the
//! board's way), into one WAV file: `cargo run --release -p femtochess-audio --example
//! voice_compare -- OUT.wav [SD_DIR]`.

use std::io::Cursor;

use femtochess_audio::voice::{self, Pack};
use opus_pure::{OggOpusReader, Trim};

const RATE: usize = 24_000;

fn whole(file: &[u8]) -> Vec<i16> {
    let mut reader = OggOpusReader::new(Cursor::new(file)).expect("reader");
    let mut decoder = reader.head().decoder(RATE as i32).expect("decoder");
    let mut trim = Trim::new(reader.head(), RATE as i32, 1).expect("trim");
    let (mut out, mut buf) = (Vec::new(), vec![0i16; 5760]);
    while let Some(p) = reader.read_packet().expect("packet") {
        let n = decoder.decode_s16(&p.data, 5760, &mut buf).expect("decode");
        out.extend_from_slice(trim.keep(&p, &buf[..n]));
    }
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out = args.next().ok_or("usage: voice_compare OUT.wav [SD_DIR]")?;
    let card = args.next().map_or_else(
        || {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join(".local/share/femtochess/sd")
        },
        std::path::PathBuf::from,
    );
    let mut all = Vec::new();
    let silence = |ms: usize| std::iter::repeat_n(0i16, RATE * ms / 1000);
    let mut names: Vec<String> = std::fs::read_dir(card.join(voice::DIR))?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|file| file.strip_suffix(".opus").map(str::to_string))
        .collect();
    names.sort();
    for name in &names {
        let (sound, json) = voice::paths(name);
        let bytes = std::fs::read(card.join(&sound))?;
        let index = std::fs::read_to_string(card.join(&json))?;
        let reference = whole(&bytes);
        let mut pack = Pack::open(Cursor::new(bytes), &index)?;
        let mut worst = Vec::new();
        for id in voice::all_clip_ids() {
            let (start, end) = pack.index().clips[&id];
            let alone = pack
                .sentence(std::slice::from_ref(&id), RATE as u32)?
                .ok_or("clip")?;
            let continuous = &reference[start as usize * 24..end as usize * 24];
            // The largest difference in one 20 ms frame, against the clip's level.
            let level = (continuous
                .iter()
                .map(|x| f64::from(*x).powi(2))
                .sum::<f64>()
                / continuous.len() as f64)
                .sqrt();
            let frame = continuous
                .chunks(480)
                .zip(alone.chunks(480))
                .map(|(a, b)| {
                    (a.iter()
                        .zip(b)
                        .map(|(x, y)| (f64::from(*x) - f64::from(*y)).powi(2))
                        .sum::<f64>()
                        / a.len() as f64)
                        .sqrt()
                })
                .fold(0.0, f64::max);
            if frame > 0.1 * level {
                worst.push((frame / level, id, continuous.to_vec(), alone));
            }
        }
        worst.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (ratio, id, continuous, alone) in worst.into_iter().take(2) {
            println!(
                "{name} {id}: worst frame {:.0} % of the clip's level",
                ratio * 100.0
            );
            all.extend(continuous);
            all.extend(silence(400));
            all.extend(alone);
            all.extend(silence(1200));
        }
    }
    let mut wav = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    wav.extend(16u32.to_le_bytes());
    wav.extend([1, 0, 1, 0]);
    wav.extend((RATE as u32).to_le_bytes());
    wav.extend((RATE as u32 * 2).to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend(((all.len() * 2) as u32).to_le_bytes());
    for s in &all {
        wav.extend(s.to_le_bytes());
    }
    let riff = (wav.len() - 8) as u32;
    wav[4..8].copy_from_slice(&riff.to_le_bytes());
    std::fs::write(&out, wav)?;
    println!("{out}: {:.1} s", all.len() as f64 / RATE as f64);
    Ok(())
}
