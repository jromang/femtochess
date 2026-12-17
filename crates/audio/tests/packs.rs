//! The voices on the card (the simulator's, or `$FEMTOCHESS_SD`) hold every clip the rules can
//! ask for, and say a sentence. Skipped when there is none (`tools/voices/import.sh`, from the
//! packs `tools/voices/convert.py` makes).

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
        .filter_map(|n| n.strip_suffix(".opus").map(str::to_string))
        .collect();
    names.sort();
    let ids = voice::all_clip_ids();
    for name in &names {
        let (sound_path, json) = voice::paths(name);
        let root = card();
        let index = std::fs::read_to_string(root.join(&json)).expect("index");
        let sound = BufReader::new(File::open(root.join(&sound_path)).expect("sound"));
        let mut pack = Pack::open(sound, &index).expect("a voice");
        let missing: Vec<&String> = ids
            .iter()
            .filter(|id| !pack.index().clips.contains_key(*id))
            .collect();
        assert!(missing.is_empty(), "{name} lacks {missing:?}");
        // Each clip decoded alone sounds as in the whole stream, but for a rare frame: Opus's
        // decoder keeps state across mode switches for longer than any pre-roll, so a clip
        // decoded on its own may differ in a frame (opus-pure and libopus agree on that).
        let whole = decode_whole(&std::fs::read(root.join(&sound_path)).expect("sound"));
        let (mut exact, mut worst, mut empty) = (0, f64::INFINITY, 0);
        for id in &ids {
            let (start, end) = pack.index().clips[id.as_str()];
            let clip = pack
                .sentence(std::slice::from_ref(id), 24_000)
                .expect("read")
                .expect("said");
            let expected = &whole[start as usize * 24..end as usize * 24];
            assert_eq!(clip.len(), expected.len(), "{name} {id}");
            // An empty clip says nothing (the voice has no word for it).
            if clip.is_empty() {
                empty += 1;
                continue;
            }
            let (mut signal, mut noise) = (0f64, 0f64);
            for (a, b) in expected.iter().zip(&clip) {
                signal += f64::from(*a).powi(2);
                noise += (f64::from(*a) - f64::from(*b)).powi(2);
            }
            let snr = 10.0 * (signal / noise.max(1.0)).log10();
            exact += usize::from(snr > 40.0);
            worst = worst.min(snr);
        }
        let said = ids.len() - empty;
        assert!(
            empty <= 8,
            "{name}: {empty} empty clips, more than PicoChess's voices have"
        );
        assert!(
            exact * 100 >= said * 90,
            "{name}: {exact} of {said} clips as decoded whole"
        );
        assert!(worst > 15.0, "{name}: a clip at {worst:.1} dB");
        eprintln!(
            "{name}: {exact} of {said} clips as decoded whole, the worst at {worst:.0} dB; \
             {empty} empty"
        );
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
        eprintln!("{name}: \"Knight takes e5, check\" {seconds:.2} s");
    }
    eprintln!("{} voices checked", names.len());
}

/// The whole stream at 24 kHz, the reference.
fn decode_whole(file: &[u8]) -> Vec<i16> {
    use opus_pure::{OggOpusReader, Trim};
    let mut reader = OggOpusReader::new(std::io::Cursor::new(file)).expect("reader");
    let mut decoder = reader.head().decoder(24_000).expect("decoder");
    let mut trim = Trim::new(reader.head(), 24_000, 1).expect("trim");
    let (mut out, mut buf) = (Vec::new(), vec![0i16; 5760]);
    while let Some(p) = reader.read_packet().expect("packet") {
        let n = decoder.decode_s16(&p.data, 5760, &mut buf).expect("decode");
        out.extend_from_slice(trim.keep(&p, &buf[..n]));
    }
    out
}
