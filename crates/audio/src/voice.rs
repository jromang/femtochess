//! The moves said aloud: which clips of a voice say a move or a game's end, and the voice's
//! sound read clip by clip from the card.
//!
//! A voice (a "pack") is one 16-bit mono WAV file holding every clip end to end, and a JSON
//! index of each clip's start and end in milliseconds: `voices/<lang>-<voice>.wav` and `.json`
//! on the card (`en-m`: English, a man's voice). They come from rookstudio's voices
//! (`tools/voices/import.sh`), and the rules of what is said are rookstudio's:
//!
//! - a piece: `piece.N`, its file and/or rank when the SAN needs them to tell it from another,
//!   `takes` for a capture, its square;
//! - a pawn: its square alone; a capture `file.d takes sq.e5`; en passant then `en_passant`; a
//!   promotion, its square then `promo.Q`;
//! - castling: `castle_short` or `castle_long`;
//! - then `check` or `mate`.
//!
//! A square, castling, en passant and a promotion have two forms, said inside a sentence
//! (`.mid`) or at its end (`.end`): the last clip takes its `.end` form.

use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom};

use femtochess_core::game::GameEnd;
use femtochess_core::shakmaty::{Chess, Color, Move, Position, Role, Square};
use serde::Deserialize;

/// Where the voices are on the card.
pub const DIR: &str = "voices";

/// The files of a voice named like `en-m`: its sound and its index.
pub fn paths(name: &str) -> (String, String) {
    (format!("{DIR}/{name}.wav"), format!("{DIR}/{name}.json"))
}

fn square(sq: Square) -> String {
    format!("sq.{sq}")
}

/// The clips of `m`, played in `before` (where it is legal).
pub fn move_clips(before: &Chess, m: Move) -> Vec<String> {
    let mut stems = Vec::new();
    match m {
        Move::Castle { king, rook } => {
            stems.push(if rook.file() > king.file() {
                "castle_short".to_string()
            } else {
                "castle_long".to_string()
            });
        }
        _ => {
            let (role, to) = (m.role(), m.to());
            let from = m.from().unwrap_or(to);
            if role == Role::Pawn {
                if m.is_capture() {
                    stems.push(format!("file.{}", from.file().char()));
                    stems.push("takes".to_string());
                }
                stems.push(square(to));
                if m.is_en_passant() {
                    stems.push("en_passant".to_string());
                }
                if let Some(piece) = m.promotion() {
                    stems.push(format!("promo.{}", piece.upper_char()));
                }
            } else {
                stems.push(format!("piece.{}", role.upper_char()));
                if role != Role::King {
                    // The SAN's disambiguation: the file when it tells the pieces apart, else
                    // the rank, else both.
                    let (mut other, mut same_file, mut same_rank) = (false, false, false);
                    for o in before.legal_moves() {
                        if o == m || o.to() != to || o.is_castle() || o.role() != role {
                            continue;
                        }
                        let Some(o_from) = o.from() else {
                            continue;
                        };
                        other = true;
                        same_file |= o_from.file() == from.file();
                        same_rank |= o_from.rank() == from.rank();
                    }
                    if other && (!same_file || same_rank) {
                        stems.push(format!("file.{}", from.file().char()));
                    }
                    if other && same_file {
                        stems.push(format!("rank.{}", from.rank().char()));
                    }
                }
                if m.is_capture() {
                    stems.push("takes".to_string());
                }
                stems.push(square(to));
            }
        }
    }
    let mut after = before.clone();
    after.play_unchecked(m);
    if after.is_checkmate() {
        stems.push("mate".to_string());
    } else if after.is_check() {
        stems.push("check".to_string());
    }
    let two_forms = |stem: &str| {
        stem.starts_with("sq.")
            || stem.starts_with("castle_")
            || stem == "en_passant"
            || stem.starts_with("promo.")
    };
    let last = stems.len().saturating_sub(1);
    stems
        .into_iter()
        .enumerate()
        .map(|(i, stem)| match (two_forms(&stem), i == last) {
            (false, _) => stem,
            (true, true) => format!("{stem}.end"),
            (true, false) => format!("{stem}.mid"),
        })
        .collect()
}

/// The clips of a game's end: "Black resigns. White wins.", "Stalemate.", "Draw."; nothing for
/// an aborted game.
pub fn end_clips(end: GameEnd) -> Vec<String> {
    let side = |c: Color| match c {
        Color::White => "white",
        Color::Black => "black",
    };
    let wins = |c: Color| format!("{}_wins", side(c));
    match end {
        GameEnd::Checkmate { winner } => vec![wins(winner)],
        GameEnd::Stalemate => vec!["stalemate".into()],
        GameEnd::InsufficientMaterial => vec!["material".into()],
        GameEnd::Timeout { loser } => vec![format!("{}_time", side(loser)), wins(!loser)],
        GameEnd::Resignation { loser } => vec![format!("{}_resigns", side(loser)), wins(!loser)],
        GameEnd::Draw => vec!["draw".into()],
        GameEnd::Abandoned { loser } => vec![wins(!loser)],
        GameEnd::Aborted => Vec::new(),
    }
}

/// Every clip the rules above can ask for.
pub fn all_clip_ids() -> Vec<String> {
    let mut ids = Vec::new();
    for f in 'a'..='h' {
        for r in '1'..='8' {
            ids.push(format!("sq.{f}{r}.mid"));
            ids.push(format!("sq.{f}{r}.end"));
        }
    }
    ids.extend(('a'..='h').map(|f| format!("file.{f}")));
    ids.extend(('1'..='8').map(|r| format!("rank.{r}")));
    ids.extend(['K', 'Q', 'R', 'B', 'N'].map(|p| format!("piece.{p}")));
    ids.push("takes".into());
    for stem in ["castle_short", "castle_long", "en_passant"] {
        ids.push(format!("{stem}.mid"));
        ids.push(format!("{stem}.end"));
    }
    for p in ['Q', 'R', 'B', 'N'] {
        ids.push(format!("promo.{p}.mid"));
        ids.push(format!("promo.{p}.end"));
    }
    for id in [
        "check",
        "mate",
        "white_wins",
        "black_wins",
        "draw",
        "white_resigns",
        "black_resigns",
        "white_time",
        "black_time",
        "stalemate",
        "material",
    ] {
        ids.push(id.into());
    }
    ids
}

/// A voice's index.
#[derive(Clone, Debug, Deserialize)]
pub struct Index {
    pub version: u32,
    pub language: String,
    pub voice: String,
    /// A native speaker listened to it.
    #[serde(default)]
    pub checked: bool,
    /// Each clip's start and end, in milliseconds.
    pub clips: HashMap<String, (u32, u32)>,
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

/// A voice: its index, and its sound read clip by clip.
#[derive(Debug)]
pub struct Pack<R> {
    source: R,
    index: Index,
    rate: u32,
    data_start: u64,
    /// Samples in the sound.
    samples: u64,
}

impl<R: Read + Seek> Pack<R> {
    /// Opens a voice from its sound (a 16-bit mono PCM WAV file) and its index's text.
    pub fn open(mut source: R, index: &str) -> io::Result<Pack<R>> {
        let index: Index =
            serde_json::from_str(index).map_err(|e| invalid(&format!("the voice's index: {e}")))?;
        if index.version != 1 {
            return Err(invalid("the voice's index is not of version 1"));
        }
        let mut riff = [0u8; 12];
        source.read_exact(&mut riff)?;
        if &riff[..4] != b"RIFF" || &riff[8..] != b"WAVE" {
            return Err(invalid("the voice's sound is not a WAV file"));
        }
        let mut rate = None;
        loop {
            let mut header = [0u8; 8];
            source.read_exact(&mut header)?;
            let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
            match &header[..4] {
                b"fmt " => {
                    let mut fmt = vec![0u8; size as usize];
                    source.read_exact(&mut fmt)?;
                    let word = |i: usize| u16::from_le_bytes([fmt[i], fmt[i + 1]]);
                    if fmt.len() < 16 || word(0) != 1 || word(2) != 1 || word(14) != 16 {
                        return Err(invalid("the voice's sound is not 16-bit mono PCM"));
                    }
                    rate = Some(u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]));
                }
                b"data" => {
                    let rate = rate.ok_or_else(|| invalid("the voice's sound has no format"))?;
                    let data_start = source.stream_position()?;
                    return Ok(Pack {
                        source,
                        index,
                        rate,
                        data_start,
                        samples: u64::from(size) / 2,
                    });
                }
                // Other chunks (LIST…), padded to an even size.
                _ => {
                    source.seek(SeekFrom::Current(i64::from(size + (size & 1))))?;
                }
            }
        }
    }

    pub fn index(&self) -> &Index {
        &self.index
    }

    /// The sound's own rate.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// The sentence of `ids`, at `rate`; `None` if the voice lacks one of the clips.
    pub fn sentence(&mut self, ids: &[String], rate: u32) -> io::Result<Option<Vec<i16>>> {
        let mut out = Vec::new();
        for id in ids {
            let Some(&(start, end)) = self.index.clips.get(id) else {
                return Ok(None);
            };
            let at = |ms: u32| (u64::from(ms) * u64::from(self.rate) / 1000).min(self.samples);
            let (first, last) = (at(start), at(end));
            if last <= first {
                return Ok(None);
            }
            let mut bytes = vec![0u8; ((last - first) * 2) as usize];
            self.source
                .seek(SeekFrom::Start(self.data_start + first * 2))?;
            self.source.read_exact(&mut bytes)?;
            out.extend(
                bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| i16::from_le_bytes(*b)),
            );
        }
        Ok(Some(resample(&out, self.rate, rate)))
    }
}

/// Samples at `from` Hz brought to `to` Hz, by linear interpolation (enough for speech).
pub fn resample(samples: &[i16], from: u32, to: u32) -> Vec<i16> {
    if from == to || samples.is_empty() || from == 0 {
        return samples.to_vec();
    }
    let len = (samples.len() as u64 * u64::from(to) / u64::from(from)) as usize;
    let step = f64::from(from) / f64::from(to);
    (0..len)
        .map(|i| {
            let x = i as f64 * step;
            let j = x as usize;
            let a = f64::from(samples[j.min(samples.len() - 1)]);
            let b = f64::from(samples[(j + 1).min(samples.len() - 1)]);
            (a + (b - a) * (x - j as f64)).round() as i16
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::shakmaty::CastlingMode;
    use femtochess_core::shakmaty::fen::Fen;
    use femtochess_core::shakmaty::uci::UciMove;
    use std::io::Cursor;

    fn said(fen: &str, uci: &str) -> Vec<String> {
        let pos: Chess = fen
            .parse::<Fen>()
            .expect("fen")
            .into_position(CastlingMode::Standard)
            .expect("legal");
        let m = uci
            .parse::<UciMove>()
            .expect("uci")
            .to_move(&pos)
            .expect("legal move");
        move_clips(&pos, m)
    }

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    #[test]
    fn says_moves_as_rookstudio_does() {
        assert_eq!(said(START, "e2e4"), ["sq.e4.end"]);
        assert_eq!(said(START, "g1f3"), ["piece.N", "sq.f3.end"]);
        // A pawn takes; the other knight can also reach d2: the file tells them apart.
        let fen = "rnbqkbnr/ppp1pppp/8/3p4/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 3";
        assert_eq!(said(fen, "e4d5"), ["file.e", "takes", "sq.d5.end"]);
        assert_eq!(said(fen, "b1c3"), ["piece.N", "sq.c3.end"]);
        let knights = "4k3/8/8/8/8/5N2/8/1N2K3 w - - 0 1";
        assert_eq!(said(knights, "b1d2"), ["piece.N", "file.b", "sq.d2.end"]);
        // Two rooks on one file: the rank.
        let rooks = "4k3/8/8/R7/8/8/8/R3K3 w - - 0 1";
        assert_eq!(said(rooks, "a1a3"), ["piece.R", "rank.1", "sq.a3.end"]);
        assert_eq!(
            said("4k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1g1"),
            ["castle_short.end"]
        );
        assert_eq!(
            said("4k3/8/8/8/8/8/8/R3K3 w Q - 0 1", "e1c1"),
            ["castle_long.end"]
        );
        let en_passant = "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2";
        assert_eq!(
            said(en_passant, "e5d6"),
            ["file.e", "takes", "sq.d6.mid", "en_passant.end"]
        );
        assert_eq!(
            said("k7/4P3/8/8/8/8/8/4K3 w - - 0 1", "e7e8q"),
            ["sq.e8.mid", "promo.Q.mid", "check"]
        );
        // Fool's mate.
        let fool = "rnbqkbnr/pppp1ppp/8/4p3/6P1/5P2/PPPPP2P/RNBQKBNR b KQkq - 0 2";
        assert_eq!(said(fool, "d8h4"), ["piece.Q", "sq.h4.mid", "mate"]);
    }

    #[test]
    fn says_the_end() {
        assert_eq!(
            end_clips(GameEnd::Resignation {
                loser: Color::Black
            }),
            ["black_resigns", "white_wins"]
        );
        assert_eq!(
            end_clips(GameEnd::Timeout {
                loser: Color::White
            }),
            ["white_time", "black_wins"]
        );
        assert_eq!(end_clips(GameEnd::Stalemate), ["stalemate"]);
        assert!(end_clips(GameEnd::Aborted).is_empty());
        let all = all_clip_ids();
        for end in [
            GameEnd::Checkmate {
                winner: Color::White,
            },
            GameEnd::InsufficientMaterial,
            GameEnd::Draw,
            GameEnd::Abandoned {
                loser: Color::Black,
            },
        ] {
            assert!(end_clips(end).iter().all(|id| all.contains(id)));
        }
    }

    /// A WAV file of `samples` at `rate`, with a chunk to skip before the data.
    fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        out.extend(16u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend((rate * 2).to_le_bytes());
        out.extend(2u16.to_le_bytes());
        out.extend(16u16.to_le_bytes());
        out.extend(b"LIST");
        out.extend(3u32.to_le_bytes());
        out.extend(b"abc\0");
        out.extend(b"data");
        out.extend(((samples.len() * 2) as u32).to_le_bytes());
        for s in samples {
            out.extend(s.to_le_bytes());
        }
        out
    }

    #[test]
    fn reads_a_sentence_from_the_sound() {
        // 1000 Hz: a millisecond is a sample.
        let samples: Vec<i16> = (0..100).collect();
        let index = r#"{"version":1,"language":"en","voice":"m","checked":true,"gap_ms":120,
            "clips":{"piece.N":[10,13],"sq.f3.end":[50,52]}}"#;
        let mut pack = Pack::open(Cursor::new(wav(&samples, 1000)), index).expect("pack");
        assert_eq!(pack.rate(), 1000);
        let ids = ["piece.N".to_string(), "sq.f3.end".to_string()];
        assert_eq!(
            pack.sentence(&ids, 1000).expect("read"),
            Some(vec![10, 11, 12, 50, 51])
        );
        assert_eq!(
            pack.sentence(&ids, 2000).expect("read").map(|s| s.len()),
            Some(10)
        );
        assert_eq!(
            pack.sentence(&["check".to_string()], 1000).expect("read"),
            None
        );
        assert!(Pack::open(Cursor::new(b"RIFF....AVI ".to_vec()), index).is_err());
    }

    #[test]
    fn resamples_linearly() {
        assert_eq!(resample(&[0, 100], 1, 2), [0, 50, 100, 100]);
        assert_eq!(resample(&[0, 10, 20, 30], 2, 1), [0, 20]);
    }
}
