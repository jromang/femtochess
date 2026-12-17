//! Times sentences of a voice on the card: `cargo run --release -p femtochess-audio --example
//! voice_bench -- nl-dirkjan [SD_DIR]`.

use std::time::Instant;

use femtochess_audio::voice::{self, Pack};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let name = args.next().unwrap_or_else(|| "nl-dirkjan".into());
    let card = args.next().map_or_else(
        || {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join(".local/share/femtochess/sd")
        },
        std::path::PathBuf::from,
    );
    let (sound, json) = voice::paths(&name);
    let index = std::fs::read_to_string(card.join(json))?;
    let t = Instant::now();
    let mut pack = Pack::open(std::fs::File::open(card.join(sound))?, &index)?;
    println!("{name}: opened in {:?}", t.elapsed());
    let sentence: Vec<String> = ["piece.N", "takes", "sq.e5.mid", "check"]
        .map(String::from)
        .to_vec();
    for rate in [24_000, 48_000, 44_100] {
        let t = Instant::now();
        let runs = 50;
        let mut seconds = 0.0;
        for _ in 0..runs {
            let samples = pack.sentence(&sentence, rate)?.ok_or("missing clip")?;
            seconds = samples.len() as f64 / f64::from(rate);
        }
        let each = t.elapsed() / runs;
        println!(
            "\"Knight takes e5, check\" ({seconds:.2} s) at {rate} Hz: {each:?} ({:.0}x real time)",
            seconds / each.as_secs_f64()
        );
    }
    Ok(())
}
