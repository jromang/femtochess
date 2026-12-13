//! The voices on the card (the simulator's, or `$FEMTOCHESS_SD`) hold every clip the rules can
//! ask for, and say a sentence. Skipped when there is none (`tools/voices/import.sh`).

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use femtochess_audio::voice::{self, Pack};

fn card() -> PathBuf {
    std::env::var_os("FEMTOCHESS_SD").map_or_else(
        || {
            PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join(".local/share/femtochess/sd")
        },
        PathBuf::from,
    )
}

#[test]
fn every_voice_on_the_card_says_everything() {
    let dir = card().join(voice::DIR);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!("no voices in {}: skipped", dir.display());
        return;
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".wav").map(str::to_string))
        .collect();
    names.sort();
    let ids = voice::all_clip_ids();
    for name in &names {
        let (wav, json) = voice::paths(name);
        let root = card();
        let index = std::fs::read_to_string(root.join(&json)).expect("index");
        let sound = BufReader::new(File::open(root.join(&wav)).expect("sound"));
        let mut pack = Pack::open(sound, &index).expect("a voice");
        let missing: Vec<&String> = ids
            .iter()
            .filter(|id| !pack.index().clips.contains_key(*id))
            .collect();
        assert!(missing.is_empty(), "{name} lacks {missing:?}");
        let sentence = [
            "piece.N".to_string(),
            "takes".into(),
            "sq.e5.mid".into(),
            "check".into(),
        ];
        let samples = pack
            .sentence(&sentence, 48_000)
            .expect("read")
            .expect("said");
        let seconds = samples.len() as f64 / 48_000.0;
        assert!((0.8..5.0).contains(&seconds), "{name}: {seconds:.2} s");
        eprintln!(
            "{name}: {} Hz, \"Knight takes e5, check\" {seconds:.2} s",
            pack.rate()
        );
    }
    eprintln!("{} voices checked", names.len());
}
