//! Games read back from PGN text (#91): those the board saved, and the files of others copied on
//! the card, one game or many in each.
//!
//! [`next_game`] takes one game's text out of a file, so that a file of any size is read a game
//! at a time; [`Record::read`] reads that text: its tags, its main line, the marks and the
//! comments. The variations are left out. A game whose moves stop being legal (another variant,
//! a mistyped move) is kept up to there.

use std::io::BufRead;
use std::ops::ControlFlow;

use pgn_reader::{Nag, Outcome, RawComment, RawTag, Reader, SanPlus, Visitor};
use shakmaty::fen::Fen;
use shakmaty::{CastlingMode, Chess, PositionError};

use crate::game::Game;
use crate::pgn::{Annotation, Tags};

/// The most of a game's text that is kept: the rest of a longer one is passed over.
pub const LONGEST: usize = 256 * 1024;
/// The most read in search of a game's end: beyond it, the file is not one of games.
const FARTHEST: u64 = 4 * 1024 * 1024;

/// One game's text, as [`next_game`] found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub text: Vec<u8>,
    /// The bytes read for it: the next game starts there.
    pub read: u64,
}

/// Where a line of PGN text is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    /// At its start, or after blanks only.
    Start,
    /// In a tag.
    Tag,
    /// In the moves.
    Moves,
    /// In a comment to the end of the line (`;`), or a line passed over (`%`).
    Rest,
    /// In a comment between braces, over any number of lines.
    Braces,
}

/// The next game's text in `reader`, from where it stands up to the next game's tags; `None`
/// when only blanks are left.
pub fn next_game(reader: &mut dyn BufRead) -> std::io::Result<Option<Found>> {
    let mut text = Vec::new();
    let mut read = 0u64;
    let mut at = At::Start;
    // Something other than blanks; the moves begun: a tag after them is the next game's.
    let (mut begun, mut moves) = (false, false);
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Ok(begun.then_some(Found { text, read }));
        }
        let mut taken = 0;
        let mut ended = false;
        for &byte in chunk {
            if at == At::Start && byte == b'[' && moves {
                ended = true;
                break;
            }
            taken += 1;
            // The byte order mark some editors put first counts as blank.
            let blank =
                byte.is_ascii_whitespace() || (!begun && [0xEF, 0xBB, 0xBF].contains(&byte));
            at = match (at, byte) {
                (At::Braces, b'}') => At::Moves,
                (At::Braces, _) => At::Braces,
                (_, b'\n') => At::Start,
                (At::Start, _) if blank => At::Start,
                (At::Start, b'[') => At::Tag,
                (At::Start, b'%') => At::Rest,
                (At::Start | At::Moves, b';') => At::Rest,
                (At::Start | At::Moves, b'{') => At::Braces,
                (At::Start, _) => At::Moves,
                (at, _) => at,
            };
            begun |= !blank;
            moves |= matches!(at, At::Moves | At::Braces);
        }
        if begun && text.len() < LONGEST {
            let room = LONGEST - text.len();
            text.extend_from_slice(&chunk[..taken.min(room)]);
        }
        reader.consume(taken);
        read += taken as u64;
        if ended {
            return Ok(Some(Found { text, read }));
        }
        if read > FARTHEST {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
    }
}

/// A game as its PGN text tells it.
#[derive(Clone, Debug)]
pub struct Record {
    /// Its tags: empty for the unknown ones ("?").
    pub tags: Tags,
    /// "1-0", "0-1", "1/2-1/2", or "*".
    pub result: &'static str,
    pub game: Game,
    /// The comment before the first move.
    pub intro: Option<String>,
    /// Each move's mark and comment (`annotations[i]` the `i`th move's); no variations.
    pub annotations: Vec<Annotation>,
    /// All its moves were read; else the game stops before one that is not legal.
    pub complete: bool,
}

impl Record {
    /// The first game of `text`; `None` without one, or when its starting position is none.
    pub fn read(text: &[u8]) -> Option<Record> {
        Reader::build(text)
            .set_supported_tag_line_length(1024)
            .set_supported_comment_length(4096)
            .finish()
            .read_game(&mut Reading)
            // A text in memory is always read.
            .ok()
            .flatten()
            .flatten()
    }

    /// Whether the text holds a game to show: moves, or the players' names.
    pub fn is_empty(&self) -> bool {
        self.game.ply_count() == 0 && self.tags.white.is_empty() && self.tags.black.is_empty()
    }
}

struct Reading;

/// What the tags say.
#[derive(Default)]
struct Head {
    tags: Tags,
    white_clock: Option<String>,
    black_clock: Option<String>,
    fen: Option<String>,
    result: Option<&'static str>,
}

fn result_of(text: &str) -> Option<&'static str> {
    ["1-0", "0-1", "1/2-1/2", "*"]
        .into_iter()
        .find(|&r| r == text)
}

/// A comment's words, without the commands graphic programs leave there (`[%clk 0:05:00]`).
pub(crate) fn words(comment: &str) -> String {
    let mut plain = String::with_capacity(comment.len());
    let mut rest = comment;
    while let Some(open) = rest.find("[%") {
        plain.push_str(&rest[..open]);
        rest = rest[open..]
            .find(']')
            .map_or("", |end| &rest[open + end + 1..]);
    }
    plain.push_str(rest);
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Visitor for Reading {
    type Tags = Head;
    type Movetext = Record;
    type Output = Option<Record>;

    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Head> {
        ControlFlow::Continue(Head::default())
    }

    fn tag(
        &mut self,
        head: &mut Head,
        name: &[u8],
        value: RawTag<'_>,
    ) -> ControlFlow<Self::Output> {
        let value = String::from_utf8_lossy(&value.decode()).trim().to_string();
        // Unknown: "?", "????.??.??" for a date, "-" for a rating.
        if value.chars().all(|c| matches!(c, '?' | '.' | '-')) {
            return ControlFlow::Continue(());
        }
        let tags = &mut head.tags;
        match name {
            b"Event" => tags.event = value,
            b"Site" => tags.site = value,
            b"Date" => tags.date = value,
            b"UTCDate" => tags.utc_date = Some(value),
            b"UTCTime" => tags.utc_time = Some(value),
            b"White" => tags.white = value,
            b"Black" => tags.black = value,
            b"WhiteElo" => tags.white_elo = value.parse().ok(),
            b"BlackElo" => tags.black_elo = value.parse().ok(),
            b"TimeControl" => tags.time_control = Some(crate::pgn::TimeTags::Shared(value)),
            b"WhiteTimeControl" => head.white_clock = Some(value),
            b"BlackTimeControl" => head.black_clock = Some(value),
            b"ECO" => tags.eco = Some(value),
            b"Opening" => tags.opening = Some(value),
            b"WhiteType" if value.eq_ignore_ascii_case("program") => {
                tags.engine = Some(shakmaty::Color::White);
            }
            b"BlackType" if value.eq_ignore_ascii_case("program") => {
                tags.engine = Some(shakmaty::Color::Black);
            }
            b"FemtoAids" => tags.aids = Some(value),
            b"FEN" => head.fen = Some(value),
            b"Result" => head.result = result_of(&value),
            _ => {}
        }
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, head: Head) -> ControlFlow<Self::Output, Record> {
        let game = match &head.fen {
            None => Game::new(),
            Some(fen) => {
                let start: Option<Chess> = fen.parse::<Fen>().ok().and_then(|fen| {
                    fen.into_position(CastlingMode::Standard)
                        .or_else(PositionError::ignore_invalid_castling_rights)
                        .ok()
                });
                match start {
                    Some(start) => Game::from_position(start),
                    None => return ControlFlow::Break(None),
                }
            }
        };
        let mut tags = head.tags;
        if let (Some(white), Some(black)) = (head.white_clock, head.black_clock) {
            tags.time_control = Some(crate::pgn::TimeTags::Separate { white, black });
        }
        ControlFlow::Continue(Record {
            tags,
            result: head.result.unwrap_or("*"),
            game,
            intro: None,
            annotations: Vec::new(),
            complete: true,
        })
    }

    fn san(&mut self, record: &mut Record, san: SanPlus) -> ControlFlow<Self::Output> {
        if record.complete {
            match san.san.to_move(record.game.current()) {
                Ok(m) if record.game.play(m) => record.annotations.push(Annotation::default()),
                _ => record.complete = false,
            }
        }
        ControlFlow::Continue(())
    }

    fn nag(&mut self, record: &mut Record, nag: Nag) -> ControlFlow<Self::Output> {
        if record.complete
            && (1..=6).contains(&nag.0)
            && let Some(annotation) = record.annotations.last_mut()
        {
            annotation.nag.get_or_insert(nag.0);
        }
        ControlFlow::Continue(())
    }

    fn comment(
        &mut self,
        record: &mut Record,
        comment: RawComment<'_>,
    ) -> ControlFlow<Self::Output> {
        let text = words(&String::from_utf8_lossy(comment.as_bytes()));
        if record.complete && !text.is_empty() {
            let place = match record.annotations.last_mut() {
                Some(annotation) => &mut annotation.comment,
                None => &mut record.intro,
            };
            match place {
                Some(before) => {
                    before.push(' ');
                    before.push_str(&text);
                }
                None => *place = Some(text),
            }
        }
        ControlFlow::Continue(())
    }

    fn outcome(&mut self, record: &mut Record, outcome: Outcome) -> ControlFlow<Self::Output> {
        // The tag tells it when the moves end with "*".
        if let Outcome::Known(known) = outcome {
            record.result = known.as_str();
        }
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, record: Record) -> Self::Output {
        Some(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pgn;
    use std::io::{BufReader, Cursor};

    /// Every game's text of `file`, read through a buffer of `buffer` bytes.
    fn games(file: &str, buffer: usize) -> Vec<String> {
        let mut reader = BufReader::with_capacity(buffer, Cursor::new(file.as_bytes()));
        let mut found = Vec::new();
        let mut read = 0;
        while let Some(game) = next_game(&mut reader).expect("read") {
            read += game.read;
            found.push(String::from_utf8(game.text).expect("text"));
        }
        assert!(read <= file.len() as u64);
        found
    }

    const TWO: &str = "\u{feff}\n[Event \"One\"]\n[White \"A\"]\n\n1. e4 { a brace\n[Event \"no\"] } e5\n\
        ; a { line\n2. Nf3 *\n\n[Event \"Two\"]\n\n1. d4 1-0\n\n\n";

    /// The games of a file, whatever the buffer: a tag inside a comment starts none.
    #[test]
    fn a_file_is_cut_into_its_games() {
        for buffer in [1, 7, 4096] {
            let games = games(TWO, buffer);
            assert_eq!(games.len(), 2, "{buffer}");
            assert!(games[0].contains("2. Nf3 *"));
            assert!(games[1].starts_with("[Event \"Two\"]"), "{:?}", games[1]);
        }
        assert!(games("", 16).is_empty());
        assert!(games(" \r\n\n ", 16).is_empty());
        assert_eq!(games("1. e4 *", 16), ["1. e4 *"]);
    }

    /// Starting at a game's place in the file gives that game.
    #[test]
    fn a_game_is_found_again_where_the_one_before_ended() {
        let mut reader = Cursor::new(TWO.as_bytes());
        let first = next_game(&mut reader).expect("read").expect("a game");
        let mut again = Cursor::new(&TWO.as_bytes()[first.read as usize..]);
        let second = next_game(&mut again).expect("read").expect("a game");
        assert_eq!(
            Record::read(&second.text).expect("a game").tags.event,
            "Two"
        );
    }

    /// Never a whole file in memory, nor read without end.
    #[test]
    fn a_long_text_is_cut_and_a_file_of_something_else_given_up() {
        let long = format!(
            "1. e4 {{ {} }} *\n[Event \"Next\"]\n",
            "word ".repeat(100_000)
        );
        let mut reader = Cursor::new(long.as_bytes());
        let first = next_game(&mut reader).expect("read").expect("a game");
        assert_eq!(first.text.len(), LONGEST);
        assert!(long[first.read as usize..].starts_with("[Event \"Next\"]"));
        let noise = vec![b'x'; 5 * 1024 * 1024];
        assert!(next_game(&mut BufReader::new(noise.as_slice())).is_err());
    }

    /// What the board saves, it reads back: tags, moves, marks, comments, result.
    #[test]
    fn a_saved_game_is_read_back() {
        let source = b"[White \"A\\\\\\\\B\"]\n[Black \"Maia \\\"1500\\\"\"]\n[Date \"2026.12.12\"]\n\
            [BlackType \"program\"]\n[FemtoAids \"hint undo\"]\n[BlackElo \"1500\"]\n[Opening \"Barnes Opening\"]\n[Result \"0-1\"]\n\n\
            { Ouch. } 1. f3 $6 { +0.3 -> -0.4. } ( 1. e4 { not this } e5 ) 1... e5 \
            2. g4?? { [%clk 0:01:00] Mate\n next. } Qh4# 0-1";
        let record = Record::read(source).expect("a game");
        assert_eq!(record.tags.white, r"A\\B");
        assert_eq!(record.tags.black, "Maia \"1500\"");
        assert_eq!(record.tags.black_elo, Some(1500));
        assert_eq!(record.tags.engine, Some(shakmaty::Color::Black));
        assert_eq!(record.tags.aids.as_deref(), Some("hint undo"));
        assert_eq!(record.tags.event, "");
        assert_eq!(record.result, "0-1");
        assert!(record.complete);
        assert_eq!(record.game.ply_count(), 4);
        assert_eq!(record.intro.as_deref(), Some("Ouch."));
        let marks: Vec<_> = record.annotations.iter().map(|a| a.nag).collect();
        assert_eq!(marks, [Some(6), None, Some(4), None]);
        assert_eq!(
            record.annotations[0].comment.as_deref(),
            Some("+0.3 -> -0.4.")
        );
        assert_eq!(record.annotations[2].comment.as_deref(), Some("Mate next."));

        let annotations: Vec<_> = record.annotations.iter().cloned().map(Some).collect();
        let text =
            pgn::write_annotated(&record.game, &record.tags, record.game.end(), &annotations);
        let again = Record::read(text.as_bytes()).expect("a game");
        assert_eq!(again.game.moves(), record.game.moves());
        assert_eq!(again.annotations, record.annotations);
        assert_eq!(again.tags, record.tags);
        assert_eq!(again.result, record.result);
    }

    /// Unknown tags are empty; a game from a position; an illegal move stops it, what follows
    /// (its comments too) left out; a position that is none gives no game.
    #[test]
    fn unusual_games() {
        let record = Record::read(
            b"[White \"?\"]\n[Date \"????.??.??\"]\n[FEN \"4k3/8/8/8/8/8/4P3/4K3 b - - 0 30\"]\n\n\
              30... Kd7 31. e4 Kd1 { lost } 32. e5 *",
        )
        .expect("a game");
        assert_eq!(
            (record.tags.white.as_str(), record.tags.date.as_str()),
            ("", "")
        );
        assert_eq!(record.game.ply_count(), 2);
        assert!(!record.complete);
        assert_eq!(record.annotations[1].comment, None);
        assert!(Record::read(b"[FEN \"nonsense\"]\n\n1. e4 *").is_none());
        assert!(Record::read(b"").is_none());
        assert!(Record::read(b"no game at all").is_none_or(|r| r.is_empty()));
    }
}
