//! The moves said aloud: which clips of a voice say a move or a game's end, and the voice's
//! sound read clip by clip from the card.
//!
//! A voice (a "pack") is one Ogg Opus stream (mono, 24 kbit/s) holding every clip end to end,
//! 120 ms apart, and a JSON index of each clip's start and end in milliseconds:
//! `voices/<lang>-<voice>.opus` and `.json` on the card. The packs are PicoChess's voices, people
//! recorded word by word (`nl-dirkjan`: Dutch, Dirk-Jan's voice), made by `tools/voices`; the
//! format and the first packs were rookstudio's (`en-m`: English, a man's voice). A clip may be
//! empty (its start is its end): it says nothing, where the voice has no word for it. A sentence
//! decodes only its clips, from the Ogg page before each (with 80 ms of pre-roll), with
//! `opus-pure` (pure Rust): no voice is ever decoded whole. The loudspeaker's
//! [`player`](crate::player) decodes a sentence clip by clip ([`Pack::decode`]) on a thread of
//! its own. The rules of what is said are rookstudio's:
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
use std::io::{Read, Seek};

use femtochess_bounded::Source;
use femtochess_core::game::GameEnd;
use femtochess_core::shakmaty::{Chess, Color, Move, Position, Role, Square};
use serde::Deserialize;

/// Where the voices are on the card.
pub const DIR: &str = "voices";

/// The files of a voice named like `en-m`: its sound and its index.
pub fn paths(name: &str) -> (String, String) {
    (format!("{DIR}/{name}.opus"), format!("{DIR}/{name}.json"))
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

/// A sentence to try a voice with: "Knight takes e5, check".
pub fn sample() -> Vec<String> {
    ["piece.N", "takes", "sq.e5.mid", "check"]
        .map(String::from)
        .to_vec()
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
    /// The speaker's folder in PicoChess ("dirkjan"); `m` or `f` in rookstudio's packs.
    pub voice: String,
    /// The name shown ("Dirk-Jan"); rookstudio's packs have none.
    #[serde(default)]
    pub name: Option<String>,
    /// `m` or `f`; rookstudio's packs say it as their voice.
    #[serde(default)]
    pub gender: Option<String>,
    /// A native speaker listened to it.
    #[serde(default)]
    pub checked: bool,
    /// Each clip's start and end, in milliseconds; an empty clip says nothing.
    pub clips: HashMap<String, (u32, u32)>,
}

/// What a voice's index says of the voice, its clips left unread.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct About {
    pub language: String,
    pub voice: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    gender: Option<String>,
}

impl About {
    /// Reads an index's text.
    pub fn read(index: &str) -> Result<About, Error> {
        Ok(serde_json::from_str(index)?)
    }

    /// `m` or `f`, if the index says.
    pub fn gender(&self) -> Option<&str> {
        match self.gender.as_deref() {
            Some(g) => Some(g),
            None => ["m", "f"].into_iter().find(|&g| g == self.voice),
        }
    }
}

/// The voices on a card, by their packs' names.
///
/// The settings name a voice by its pack ("fr-christina"). They named it once by its language
/// and gender ("fr-f": French, a woman's), as rookstudio's packs were named: such a name is the
/// card's first pack (by name) of that language and gender, which the settings keep from then
/// on ([`Voices::pack`]).
#[derive(Clone, Debug, Default)]
pub struct Voices(Vec<(String, About)>);

impl Voices {
    pub fn new(mut packs: Vec<(String, About)>) -> Voices {
        packs.sort_by(|a, b| a.0.cmp(&b.0));
        Voices(packs)
    }

    /// The packs, by name.
    pub fn packs(&self) -> &[(String, About)] {
        &self.0
    }

    /// The pack a voice's name stands for: itself if the card has it, else for a language and a
    /// gender ("fr-f") the first pack of that language and gender.
    pub fn pack(&self, name: &str) -> Option<&str> {
        if let Some((pack, _)) = self.0.iter().find(|(pack, _)| pack == name) {
            return Some(pack);
        }
        let (language, gender) = name.split_once('-')?;
        self.0
            .iter()
            .find(|(_, about)| about.language == language && about.gender() == Some(gender))
            .map(|(pack, _)| pack.as_str())
    }
}

/// Why a voice cannot be read.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("the voice's index: {0}")]
    Index(#[from] serde_json::Error),
    #[error("the voice's index is of version {0}, not 1")]
    Version(u32),
    #[error("the voice's sound: {0}")]
    Read(#[from] femtochess_bounded::Error),
    #[error("the voice's sound is not an Ogg stream")]
    NotOgg,
    #[error("the voice's sound is not mono Opus")]
    NotMonoOpus,
    #[error("the voice's sound is in over {MOST_PAGES} pages")]
    Pages,
    #[error("a packet of over {LONGEST_PACKET} bytes in the voice's sound")]
    Packet,
    #[error("a clip of {0} ms in the voice's index")]
    Clip(u32),
    #[error("the voice's sound: {0}")]
    Opus(#[from] opus_pure::Error),
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Read(e.into())
    }
}

/// The most pages of a voice: at some 3 KB each, ten hours of speech. Each takes 24 bytes of memory.
const MOST_PAGES: usize = 1 << 16;
/// The longest Opus packet: 48 frames of 1275 bytes and their lengths (RFC 6716, 3.2.5).
const LONGEST_PACKET: usize = 1 << 16;
/// The longest clip decoded: a word or two take a second.
const LONGEST_CLIP_MS: u32 = 30_000;

/// Decoded before a clip, so that the decoder has settled when the clip starts (RFC 7845
/// §4.6 asks for 80 ms; the clips are 120 ms apart, in silence).
const PREROLL_48K: u64 = PREROLL_MS * 48;
const PREROLL_MS: u64 = 80;

/// The rates an Opus decoder gives directly.
const OPUS_RATES: [u32; 5] = [8_000, 12_000, 16_000, 24_000, 48_000];

/// A clip of a voice: where it is in the voice's sound, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clip {
    pub start_ms: u32,
    pub end_ms: u32,
}

/// An Ogg page of audio: where it is, and the position (48 kHz samples, pre-skip included)
/// of its first packet.
#[derive(Clone, Copy, Debug)]
struct Page {
    offset: u64,
    starts_at: u64,
    /// Its first packet began on the page before.
    continued: bool,
}

/// A voice: its index, and its sound (an Ogg Opus stream), decoded clip by clip.
pub struct Pack<R> {
    source: Source<R>,
    index: Index,
    pre_skip: u64,
    pages: Vec<Page>,
    decoder: Option<(u32, opus_pure::OpusDecoder)>,
}

impl<R> std::fmt::Debug for Pack<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pack")
            .field("language", &self.index.language)
            .field("voice", &self.index.voice)
            .field("pages", &self.pages.len())
            .finish_non_exhaustive()
    }
}

/// The bytes of an Ogg page's header, before its segment table.
const PAGE_HEADER: usize = 27;

/// An Ogg page's header: its type flags, granule position, and segment table; none at the end.
fn read_page_header<R: Read + Seek>(
    source: &mut Source<R>,
) -> Result<Option<(u8, i64, Vec<u8>)>, Error> {
    if source.left() < PAGE_HEADER as u64 {
        return Ok(None);
    }
    // In one read: a voice's pages are read by hundreds from the card.
    let header: [u8; PAGE_HEADER] = source.array()?;
    if &header[..4] != b"OggS" {
        return Err(Error::NotOgg);
    }
    let mut granule = [0u8; 8];
    granule.copy_from_slice(&header[6..14]);
    let mut segments = vec![0u8; usize::from(header[26])];
    source.read(&mut segments)?;
    Ok(Some((header[5], i64::from_le_bytes(granule), segments)))
}

/// The length of a page's body, 65,025 bytes at most.
fn body_of(segments: &[u8]) -> usize {
    segments.iter().map(|&s| usize::from(s)).sum()
}

impl<R: Read + Seek> Pack<R> {
    /// Opens a voice from its sound (Ogg Opus, mono) and its index's text: reads the Opus
    /// header and the pages' positions (a few kilobytes), not the sound.
    pub fn open(source: R, index: &str) -> Result<Pack<R>, Error> {
        let index: Index = serde_json::from_str(index)?;
        if index.version != 1 {
            return Err(Error::Version(index.version));
        }
        let mut source = Source::new(source)?;
        // The first page holds OpusHead: its version, its channels, the pre-skip.
        let (_, _, segments) = read_page_header(&mut source)?.ok_or(Error::NotOgg)?;
        let mut head = vec![0u8; body_of(&segments)];
        source.read(&mut head)?;
        if head.len() < 19 || &head[..8] != b"OpusHead" || head[9] != 1 {
            return Err(Error::NotMonoOpus);
        }
        let pre_skip = u64::from(u16::from_le_bytes([head[10], head[11]]));
        let mut pages: Vec<Page> = Vec::new();
        let mut last_granule = 0u64;
        // A sound cut short is read up to there.
        let mut cut = false;
        while !cut {
            let offset = source.at();
            let Some((flags, granule, segments)) = read_page_header(&mut source)? else {
                break;
            };
            let body = body_of(&segments) as u64;
            cut = body > source.left();
            if !cut {
                source.skip(body)?;
            }
            // OpusTags fills the pages up to the first with a granule position.
            if pages.is_empty() && granule == 0 {
                continue;
            }
            if pages.len() == MOST_PAGES {
                return Err(Error::Pages);
            }
            pages.push(Page {
                offset,
                starts_at: last_granule,
                continued: flags & 1 != 0,
            });
            if let Ok(granule @ 1..) = u64::try_from(granule) {
                last_granule = granule;
            }
        }
        Ok(Pack {
            source,
            index,
            pre_skip,
            pages,
            decoder: None,
        })
    }

    pub fn index(&self) -> &Index {
        &self.index
    }

    /// The sentence of `ids`, at `rate`; `None` if the voice lacks one of the clips.
    pub fn sentence(&mut self, ids: &[String], rate: u32) -> Result<Option<Vec<i16>>, Error> {
        let Some(clips) = self.clips(ids) else {
            return Ok(None);
        };
        let mut out = Vec::new();
        for clip in clips {
            out.extend(self.decode(clip, rate)?);
        }
        Ok(Some(out))
    }

    /// The clips of `ids`, in turn, but the empty ones; `None` if the voice lacks one of them.
    pub fn clips(&self, ids: &[String]) -> Option<Vec<Clip>> {
        let mut clips = Vec::with_capacity(ids.len());
        for id in ids {
            let &(start_ms, end_ms) = self.index.clips.get(id)?;
            match end_ms.cmp(&start_ms) {
                std::cmp::Ordering::Greater => clips.push(Clip { start_ms, end_ms }),
                std::cmp::Ordering::Equal => {}
                std::cmp::Ordering::Less => return None,
            }
        }
        Some(clips)
    }

    /// A clip's sound at `rate`, decoded from the Ogg page before it, with the pre-roll.
    pub fn decode(&mut self, clip: Clip, rate: u32) -> Result<Vec<i16>, Error> {
        let Clip { start_ms, end_ms } = clip;
        let length = end_ms.saturating_sub(start_ms);
        if length > LONGEST_CLIP_MS {
            return Err(Error::Clip(length));
        }
        // The decoder's own rate: the speaker's when Opus gives it, else 48 kHz, resampled.
        let decode_rate = if OPUS_RATES.contains(&rate) {
            rate
        } else {
            48_000
        };
        if self.decoder.as_ref().is_none_or(|(r, _)| *r != decode_rate) {
            let decoder = opus_pure::OpusDecoder::new(decode_rate as i32, 1)?;
            self.decoder = Some((decode_rate, decoder));
        }
        let Some((_, decoder)) = self.decoder.as_mut() else {
            return Ok(Vec::new());
        };
        decoder.reset_state()?;

        // Positions in 48 kHz samples, as the granule positions count them.
        let start = u64::from(start_ms) * 48 + self.pre_skip;
        let end = u64::from(end_ms) * 48 + self.pre_skip;
        let from = start.saturating_sub(PREROLL_48K);
        let Some(first) = self
            .pages
            .iter()
            .rposition(|p| p.starts_at <= from && !p.continued)
        else {
            return Ok(Vec::new());
        };
        let per_sample = 48_000 / u64::from(decode_rate);
        let mut position = self.pages[first].starts_at;
        let mut out = Vec::new();
        let mut pcm = vec![0i16; 5760];
        let mut packet = Vec::new();
        self.source.seek(self.pages[first].offset)?;
        'pages: while position < end {
            let Some((_, _, segments)) = read_page_header(&mut self.source)? else {
                break;
            };
            // The page in one read.
            let mut body = vec![0u8; body_of(&segments)];
            self.source.read(&mut body)?;
            let mut rest = body.as_slice();
            for &size in &segments {
                let (part, after) = rest.split_at(usize::from(size));
                if packet.len() + part.len() > LONGEST_PACKET {
                    return Err(Error::Packet);
                }
                packet.extend_from_slice(part);
                rest = after;
                if size == 255 {
                    continue;
                }
                // Before the pre-roll, a packet is only counted, not decoded.
                let length = opus_pure::packet::samples_48k(&packet)? as u64;
                if position + length <= from {
                    position += length;
                    packet.clear();
                    continue;
                }
                let n = decoder.decode_s16(&packet, 5760, &mut pcm)?;
                packet.clear();
                for &sample in &pcm[..n] {
                    if position >= start && position < end {
                        out.push(sample);
                    }
                    position += per_sample;
                }
                if position >= end {
                    break 'pages;
                }
            }
        }
        Ok(if decode_rate == rate {
            out
        } else {
            resample(&out, decode_rate, rate)
        })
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
pub(crate) mod tests {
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

    /// Every clip a move or an end can ask for is one of [`all_clip_ids`], which a pack must
    /// have: the moves of random games, promotions and en passant included.
    #[test]
    fn every_sentence_is_of_known_clips() {
        let all: std::collections::HashSet<String> = all_clip_ids().into_iter().collect();
        let mut seen = std::collections::HashSet::new();
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut random = move |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        let starts = [START, "7k/1P1P4/8/2pP4/8/8/6p1/K3RN2 w - c6 0 1"];
        for game in 0..400 {
            let mut pos: Chess = starts[game % starts.len()]
                .parse::<Fen>()
                .expect("fen")
                .into_position(CastlingMode::Standard)
                .expect("legal");
            for _ in 0..300 {
                let moves = pos.legal_moves();
                if moves.is_empty() {
                    break;
                }
                let m = moves[random(moves.len())];
                for id in move_clips(&pos, m) {
                    assert!(all.contains(&id), "{id}");
                    seen.insert(id);
                }
                pos.play_unchecked(m);
            }
        }
        for id in [
            "promo.N.end",
            "en_passant.end",
            "castle_long.end",
            "rank.1",
            "mate",
        ] {
            assert!(seen.contains(id), "{id} never said");
        }
        for loser in [Color::White, Color::Black] {
            for end in [
                GameEnd::Checkmate { winner: !loser },
                GameEnd::Stalemate,
                GameEnd::InsufficientMaterial,
                GameEnd::Timeout { loser },
                GameEnd::Resignation { loser },
                GameEnd::Draw,
                GameEnd::Aborted,
                GameEnd::Abandoned { loser },
            ] {
                assert!(end_clips(end).iter().all(|id| all.contains(id)), "{end:?}");
            }
        }
    }

    #[test]
    fn knows_the_voices_by_language_and_gender() {
        let about = |index: &str| About::read(index).expect("an index");
        let rookstudio = about(r#"{"version":1,"language":"en","voice":"m","clips":{}}"#);
        assert_eq!(rookstudio.gender(), Some("m"));
        let dirkjan = about(
            r#"{"version":1,"language":"nl","voice":"dirkjan","name":"Dirk-Jan","gender":"m","clips":{"check":[0,500]}}"#,
        );
        assert_eq!(
            (dirkjan.name.as_deref(), dirkjan.gender()),
            (Some("Dirk-Jan"), Some("m"))
        );
        let woman = |language: &str, voice: &str| About {
            language: language.into(),
            voice: voice.into(),
            name: None,
            gender: Some("f".into()),
        };
        let voices = Voices::new(vec![
            ("nl-henri".into(), dirkjan.clone()),
            ("nl-dirkjan".into(), dirkjan),
            ("fr-christina".into(), woman("fr", "christina")),
            ("en-m".into(), rookstudio),
            ("en-christina".into(), woman("en", "christina")),
        ]);
        assert_eq!(voices.pack("nl-henri"), Some("nl-henri"));
        // The first of a language and gender, by name.
        assert_eq!(voices.pack("nl-m"), Some("nl-dirkjan"));
        assert_eq!(voices.pack("en-m"), Some("en-m"));
        assert_eq!(voices.pack("fr-f"), Some("fr-christina"));
        assert_eq!(voices.pack("fr-m"), None);
        assert_eq!(voices.pack("off"), None);
    }

    /// An Ogg Opus voice of three tones, 120 ms of silence apart, on small pages, and its
    /// index; the whole stream decoded at 24 kHz as the reference.
    pub(crate) fn tones() -> (Vec<u8>, String, Vec<i16>) {
        use opus_pure::{Application, OggOpusReader, OggOpusWriter, OpusEncoder, OpusHead, Trim};
        let rate = 24_000usize;
        let mut pcm = Vec::new();
        let mut clips = Vec::new();
        for (i, (hz, ms)) in [(440.0f32, 300usize), (880.0, 400), (660.0, 250)]
            .iter()
            .enumerate()
        {
            let start = pcm.len() * 1000 / rate;
            pcm.extend(
                (0..rate * ms / 1000).map(|n| {
                    0.4 * (2.0 * std::f32::consts::PI * hz * n as f32 / rate as f32).sin()
                }),
            );
            clips.push(format!(
                r#""clip{i}":[{start},{}]"#,
                pcm.len() * 1000 / rate
            ));
            pcm.extend(std::iter::repeat_n(0.0, rate * 120 / 1000));
        }
        let frame = rate / 50;
        pcm.resize(pcm.len().div_ceil(frame) * frame, 0.0);
        let mut encoder = OpusEncoder::new(rate as i32, 1, Application::Audio).expect("encoder");
        encoder.bitrate_bps = 24_000;
        let head = OpusHead::for_encoder(&encoder, rate as u32);
        let mut writer = OggOpusWriter::new(Vec::new(), head).expect("writer");
        writer.set_page_target(300);
        let mut packet = vec![0u8; opus_pure::MAX_PACKET_BYTES];
        for block in pcm.chunks_exact(frame) {
            let n = encoder.encode(block, frame, &mut packet).expect("encode");
            writer.write_packet(&packet[..n]).expect("write");
        }
        let file = writer.finish().expect("finish");
        let index = format!(
            r#"{{"version":1,"language":"xx","voice":"m","checked":false,"gap_ms":120,"clips":{{{}}}}}"#,
            clips.join(",")
        );
        let mut reader = OggOpusReader::new(Cursor::new(&file)).expect("reader");
        let mut decoder = reader.head().decoder(rate as i32).expect("decoder");
        let mut trim = Trim::new(reader.head(), rate as i32, 1).expect("trim");
        let mut whole = Vec::new();
        let mut buf = vec![0i16; 5760];
        while let Some(p) = reader.read_packet().expect("packet") {
            let n = decoder.decode_s16(&p.data, 5760, &mut buf).expect("decode");
            whole.extend_from_slice(trim.keep(&p, &buf[..n]));
        }
        (file, index, whole)
    }

    #[test]
    fn decodes_clips_as_the_whole_stream_does() {
        let (file, index, whole) = tones();
        let mut pack = Pack::open(Cursor::new(file), &index).expect("pack");
        assert!(pack.pages.len() > 5, "{} pages", pack.pages.len());
        for i in 0..3 {
            let id = format!("clip{i}");
            let (start, end) = pack.index().clips[&id];
            let clip = pack
                .sentence(std::slice::from_ref(&id), 24_000)
                .expect("read")
                .expect("said");
            let expected = &whole[start as usize * 24..end as usize * 24];
            assert_eq!(clip.len(), expected.len(), "{id}");
            let (mut signal, mut noise) = (0f64, 0f64);
            for (a, b) in expected.iter().zip(&clip) {
                signal += f64::from(*a).powi(2);
                noise += (f64::from(*a) - f64::from(*b)).powi(2);
            }
            let snr = 10.0 * (signal / noise.max(1.0)).log10();
            assert!(snr > 40.0, "{id}: {snr:.1} dB");
        }
        // At 48 kHz, decoded directly; at 44.1 kHz, resampled.
        let ids = ["clip1".to_string()];
        let at_48 = pack.sentence(&ids, 48_000).expect("read").expect("said");
        assert_eq!(at_48.len(), 400 * 48);
        let at_44 = pack.sentence(&ids, 44_100).expect("read").expect("said");
        assert!((at_44.len() as i64 - 400 * 441 / 10).abs() <= 2);
        assert_eq!(
            pack.sentence(&["check".to_string()], 24_000).expect("read"),
            None
        );
        assert!(Pack::open(Cursor::new(b"RIFF....WAVE".to_vec()), &index).is_err());
    }

    /// An empty clip says nothing; a clip that ends before it starts is none.
    #[test]
    fn an_empty_clip_says_nothing() {
        let (file, index, _) = tones();
        let index = index.replace(
            r#""clips":{"#,
            r#""clips":{"nothing":[500,500],"backwards":[500,400],"#,
        );
        let mut pack = Pack::open(Cursor::new(file), &index).expect("pack");
        let ids = |ids: &[&str]| {
            ids.iter()
                .map(std::string::ToString::to_string)
                .collect::<Vec<_>>()
        };
        let alone = pack.sentence(&ids(&["clip2"]), 24_000).expect("read");
        assert!(alone.as_ref().is_some_and(|s| !s.is_empty()));
        assert_eq!(
            pack.sentence(&ids(&["nothing", "clip2", "nothing"]), 24_000)
                .expect("read"),
            alone
        );
        assert_eq!(
            pack.sentence(&ids(&["nothing"]), 24_000).expect("read"),
            Some(Vec::new())
        );
        assert_eq!(pack.clips(&ids(&["backwards"])), None);
    }

    /// The offsets of a stream's pages.
    fn page_offsets(file: &[u8]) -> Vec<usize> {
        let starts = file.windows(4).enumerate();
        starts
            .filter(|(_, w)| w == b"OggS")
            .map(|(at, _)| at)
            .collect()
    }

    #[test]
    fn a_clip_of_days_is_refused() {
        let (file, index, _) = tones();
        let index = index.replace(r#""clips":{"#, r#""clips":{"days":[0,4294967295],"#);
        let mut pack = Pack::open(Cursor::new(file), &index).expect("pack");
        let said = pack.sentence(&["days".to_string()], 24_000);
        assert!(matches!(said, Err(Error::Clip(u32::MAX))));
    }

    #[test]
    fn a_packet_that_never_ends_is_refused() {
        let (mut file, index, _) = tones();
        // From the third page on, pages of 255 whole segments: one packet goes on through them.
        file.truncate(page_offsets(&file)[2]);
        for n in 0..3u32 {
            file.extend(b"OggS\0\0");
            file.extend(48_000i64.to_le_bytes());
            file.extend([1u32, n, 0].map(u32::to_le_bytes).concat());
            file.push(255);
            file.extend([255; 255]);
            file.resize(file.len() + 255 * 255, 0);
        }
        let mut pack = Pack::open(Cursor::new(file), &index).expect("pack");
        let said = pack.sentence(&["clip0".to_string()], 24_000);
        assert!(matches!(said, Err(Error::Packet)), "{said:?}");
    }

    #[test]
    fn a_sound_cut_short_is_read_up_to_there() {
        let (mut file, index, _) = tones();
        let whole = file.len();
        let last = *page_offsets(&file).last().expect("pages");
        file.truncate(usize::midpoint(last + 30, whole));
        let mut pack = Pack::open(Cursor::new(file), &index).expect("pack");
        let said = pack.sentence(&["clip0".to_string()], 24_000).expect("read");
        assert!(said.is_some_and(|s| !s.is_empty()));
    }

    #[test]
    fn resamples_linearly() {
        assert_eq!(resample(&[0, 100], 1, 2), [0, 50, 100, 100]);
        assert_eq!(resample(&[0, 10, 20, 30], 2, 1), [0, 20]);
    }
}
