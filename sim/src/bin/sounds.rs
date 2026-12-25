//! The game's sounds, to listen to: `femtochess-sounds DIR` writes one WAV file per cue,
//! `femtochess-sounds --play` plays them in turn, `--check` only opens the sound card, and
//! `--say nl-dirkjan [SD_DIR] [--out FILE.wav]` has a voice of the card say a few moves and ends,
//! aloud (through the application's player, its voice decoded on its own thread) or into a WAV
//! file.

#[path = "../speaker.rs"]
mod speaker;
#[path = "../threads.rs"]
mod threads;

use std::sync::Arc;
use std::time::Duration;

use femtochess_audio::Cue;
use femtochess_audio::player::Player;
use femtochess_audio::synth::render;
use femtochess_platform::{AudioOut, ReadSeek};

/// Waits until the player has played everything, then a moment more.
fn played(player: &mut Player, then: Duration) {
    while player.busy() {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(then);
}

/// The sound card, through the application's player.
fn player() -> Result<Player, String> {
    let speaker = speaker::Speaker::open()?;
    Ok(Player::start(
        Box::new(speaker),
        Arc::new(threads::StdThreads),
    ))
}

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
        .ok_or("usage: femtochess-sounds DIR | --play | --check | --say VOICE [SD_DIR]")?;
    match arg.as_str() {
        "--say" => say()?,
        "--check" => {
            let speaker = speaker::Speaker::open()?;
            println!("sound card open at {} Hz", speaker.sample_rate());
        }
        "--play" => {
            let mut player = player()?;
            for cue in Cue::ALL {
                println!("{cue:?}");
                player.cue(cue);
                played(&mut player, Duration::from_millis(600));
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

/// A voice of the card says a few moves and ends.
fn say() -> Result<(), Box<dyn std::error::Error>> {
    use femtochess_audio::voice::{self, Pack};
    use femtochess_core::game::GameEnd;
    use femtochess_core::shakmaty::fen::Fen;
    use femtochess_core::shakmaty::uci::UciMove;
    use femtochess_core::shakmaty::{CastlingMode, Chess, Color};

    let mut args: Vec<String> = std::env::args().skip(2).collect();
    let out = match args.iter().position(|a| a == "--out") {
        Some(i) if i + 1 < args.len() => {
            let file = args.remove(i + 1);
            args.remove(i);
            Some(file)
        }
        _ => None,
    };
    let mut args = args.into_iter();
    let name = args
        .next()
        .ok_or("usage: femtochess-sounds --say VOICE [SD_DIR] [--out FILE.wav]")?;
    let card = args.next().map_or_else(
        || {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join(".local/share/femtochess/sd")
        },
        std::path::PathBuf::from,
    );
    let (sound_path, json) = voice::paths(&name);
    let index = std::fs::read_to_string(card.join(json))?;
    let sound: Box<dyn ReadSeek> = Box::new(std::io::BufReader::new(std::fs::File::open(
        card.join(sound_path),
    )?));
    let mut pack = Pack::open(sound, &index)?;
    let moves = [
        (
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "e2e4",
        ),
        (
            "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1",
            "g8f6",
        ),
        (
            "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2",
            "e4d5",
        ),
        ("4k3/8/8/8/8/5N2/8/1N2K3 w - - 0 1", "b1d2"),
        ("4k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1g1"),
        ("k7/4P3/8/8/8/8/8/4K3 w - - 0 1", "e7e8q"),
        (
            "rnbqkbnr/pppp1ppp/8/4p3/6P1/5P2/PPPPP2P/RNBQKBNR b KQkq - 0 2",
            "d8h4",
        ),
    ];
    let mut sentences: Vec<(String, Vec<String>)> = Vec::new();
    for (fen, uci) in moves {
        let position: Chess = fen.parse::<Fen>()?.into_position(CastlingMode::Standard)?;
        let m = uci.parse::<UciMove>()?.to_move(&position)?;
        sentences.push((uci.to_string(), voice::move_clips(&position, m)));
    }
    for end in [
        GameEnd::Resignation {
            loser: Color::Black,
        },
        GameEnd::Timeout {
            loser: Color::White,
        },
        GameEnd::Stalemate,
        GameEnd::InsufficientMaterial,
    ] {
        sentences.push((format!("{end:?}"), voice::end_clips(end)));
    }
    if let Some(file) = out {
        let rate = 24_000;
        let mut all = Vec::new();
        for (what, ids) in sentences {
            println!("{what}: {ids:?}");
            all.extend(pack.sentence(&ids, rate)?.ok_or("a clip is missing")?);
            all.extend(std::iter::repeat_n(0i16, rate as usize / 2));
        }
        std::fs::write(&file, wav(&all, rate))?;
        println!("{file}: {:.1} s", all.len() as f64 / f64::from(rate));
        return Ok(());
    }
    if sentences.iter().any(|(_, ids)| pack.clips(ids).is_none()) {
        return Err("a clip is missing".into());
    }
    let mut player = player()?;
    player.set_voice(Some(pack))?;
    for (what, ids) in sentences {
        println!("{what}: {ids:?}");
        player.say(ids);
        played(&mut player, Duration::from_millis(500));
    }
    Ok(())
}
