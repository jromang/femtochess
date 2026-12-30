//! Games as PGN text, with the tutor's annotations: its marks as NAGs, its comments, its better
//! lines as variations, as PGN readers (Lichess's import among them) read them.

use std::fmt::Write as _;

use shakmaty::fen::Fen;
use shakmaty::san::SanPlus;
use shakmaty::{Chess, Color, EnPassantMode, Move, Position};

use crate::clock::Cadence;
use crate::game::{Game, GameEnd};

/// One TimeControl tag cannot express different budgets for White and Black.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimeTags {
    Shared(String),
    Separate { white: String, black: String },
}

impl TimeTags {
    fn write(&self, mut tag: impl FnMut(&str, &str)) {
        match self {
            Self::Shared(control) => tag("TimeControl", control),
            Self::Separate { white, black } => {
                tag("WhiteTimeControl", white);
                tag("BlackTimeControl", black);
            }
        }
    }

    pub fn from_cadence(cadence: Cadence) -> Option<Self> {
        match cadence {
            Cadence::Odds(odds) => Some(Self::Separate {
                white: odds.for_side(Color::White).pgn()?,
                black: odds.for_side(Color::Black).pgn()?,
            }),
            _ => cadence.pgn().map(Self::Shared),
        }
    }
}

/// The tags of a game. Empty strings are written as "?".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags {
    pub event: String,
    pub site: String,
    /// "YYYY.MM.DD", the local date.
    pub date: String,
    /// The same instant in UTC: "YYYY.MM.DD" and "HH:MM:SS" (`UTCDate`, `UTCTime`), when known.
    pub utc_date: Option<String>,
    pub utc_time: Option<String>,
    pub white: String,
    pub black: String,
    pub white_elo: Option<u32>,
    pub black_elo: Option<u32>,
    /// PGN form: "900+10" (seconds + increment).
    pub time_control: Option<TimeTags>,
    /// "C70".
    pub eco: Option<String>,
    /// "Ruy Lopez: Morphy Defense".
    pub opening: Option<String>,
    /// Program side in a local game.
    pub engine: Option<Color>,
    /// Explicit "none" distinguishes unassisted play from an older, unmarked record.
    pub aids: Option<String>,
}

/// Notes on a move, including the tutor's analysis.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Annotation {
    /// Its mark, as a NAG: 1 `!`, 2 `?`, 3 `!!`, 4 `??`, 5 `!?`, 6 `?!`.
    pub nag: Option<u8>,
    /// A comment after it, written between braces (braces of its own taken out).
    pub comment: Option<String>,
    /// A line in its place, from the position it was played in (the better move first): a
    /// variation after it, as far as its moves are legal.
    pub variation: Vec<Move>,
}

impl Annotation {
    /// Several sources can annotate the same move, with a single PGN comment.
    pub fn append(&mut self, text: String) {
        if let Some(comment) = &mut self.comment {
            comment.push(' ');
            comment.push_str(&text);
        } else {
            self.comment = Some(text);
        }
    }
}

/// The PGN result of a game: "1-0", "0-1", "1/2-1/2", or "*" while it is unfinished.
pub fn result(end: Option<GameEnd>) -> &'static str {
    match end.filter(|&e| e != GameEnd::Aborted).map(GameEnd::winner) {
        None => "*",
        Some(Some(Color::White)) => "1-0",
        Some(Some(Color::Black)) => "0-1",
        Some(None) => "1/2-1/2",
    }
}

/// A tag on its line, `?` for an empty value.
fn write_tag(out: &mut String, name: &str, value: &str) {
    let value = if value.is_empty() { "?" } else { value };
    // One line: the rest of a value read from a damaged file would be taken for moves.
    let escaped = value
        .replace(char::is_control, " ")
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let _ = writeln!(out, "[{name} \"{escaped}\"]");
}

/// The whole game as PGN text, ending with a newline.
pub fn write(game: &Game, tags: &Tags, end: Option<GameEnd>) -> String {
    write_annotated(game, tags, end, &[])
}

/// The whole game as PGN text, each move with its annotation (`annotations[i]` the `i`th move's,
/// none for the moves beyond), ending with a newline.
pub fn write_annotated(
    game: &Game,
    tags: &Tags,
    end: Option<GameEnd>,
    annotations: &[Option<Annotation>],
) -> String {
    let result = result(end);
    let mut out = String::new();
    let mut tag = |name: &str, value: &str| write_tag(&mut out, name, value);
    tag("Event", &tags.event);
    tag("Site", &tags.site);
    tag("Date", &tags.date);
    tag("Round", "-");
    tag("White", &tags.white);
    tag("Black", &tags.black);
    tag("Result", result);
    if let Some(date) = &tags.utc_date {
        tag("UTCDate", date);
    }
    if let Some(time) = &tags.utc_time {
        tag("UTCTime", time);
    }
    if let Some(elo) = tags.white_elo {
        tag("WhiteElo", &elo.to_string());
    }
    if let Some(elo) = tags.black_elo {
        tag("BlackElo", &elo.to_string());
    }
    if let Some(tc) = &tags.time_control {
        tc.write(&mut tag);
    }
    if let Some(eco) = &tags.eco {
        tag("ECO", eco);
    }
    if let Some(opening) = &tags.opening {
        tag("Opening", opening);
    }
    if let Some(engine) = tags.engine {
        tag(
            if engine == Color::White {
                "WhiteType"
            } else {
                "BlackType"
            },
            "program",
        );
    }
    if let Some(aids) = &tags.aids {
        tag("FemtoAids", aids);
    }
    match end {
        Some(GameEnd::Timeout { .. }) => tag("Termination", "time forfeit"),
        Some(GameEnd::Abandoned { .. }) => tag("Termination", "abandoned"),
        _ => {}
    }
    let start = Fen::from_position(&game.positions()[0], EnPassantMode::Legal).to_string();
    if start != Fen::from_position(&Chess::default(), EnPassantMode::Legal).to_string() {
        tag("SetUp", "1");
        tag("FEN", &start);
    }
    out.push('\n');

    let mut tokens = Vec::new();
    // A comment or a variation before Black's move: its number is written again.
    let mut interrupted = true;
    for (i, (&m, before)) in game.moves().iter().zip(game.positions()).enumerate() {
        let number = before.fullmoves().get();
        if before.turn() == Color::White {
            tokens.push(format!("{number}."));
        } else if interrupted {
            tokens.push(format!("{number}..."));
        }
        tokens.push(SanPlus::from_move(before.clone(), m).to_string());
        interrupted = false;
        let Some(annotation) = annotations.get(i).and_then(Option::as_ref) else {
            continue;
        };
        if let Some(nag) = annotation.nag {
            tokens.push(format!("${nag}"));
        }
        if let Some(comment) = annotation.comment.as_deref() {
            // On a line of its own if need be, never broken: a reader keeps its line breaks.
            let words: Vec<String> = comment
                .split_whitespace()
                .map(|w| w.replace(['{', '}'], ""))
                .filter(|w| !w.is_empty())
                .collect();
            if !words.is_empty() {
                tokens.push(format!("{{ {} }}", words.join(" ")));
                interrupted = true;
            }
        }
        let line = variation(before, &annotation.variation);
        if !line.is_empty() {
            tokens.push("(".to_string());
            tokens.extend(line);
            tokens.push(")".to_string());
            interrupted = true;
        }
    }
    tokens.push(result.to_string());
    out.push_str(&wrap(&tokens, 80));
    out.push('\n');
    out
}

/// A variation's tokens from `before`: its moves numbered, as far as they are legal.
fn variation(before: &Chess, moves: &[Move]) -> Vec<String> {
    let mut position = before.clone();
    let mut tokens = Vec::new();
    for (i, &m) in moves.iter().enumerate() {
        if !position.is_legal(m) {
            break;
        }
        let number = position.fullmoves().get();
        match (position.turn(), i) {
            (Color::White, _) => tokens.push(format!("{number}.")),
            (Color::Black, 0) => tokens.push(format!("{number}...")),
            (Color::Black, _) => {}
        }
        tokens.push(SanPlus::from_move(position.clone(), m).to_string());
        position.play_unchecked(m);
    }
    tokens
}

/// Joins tokens with spaces, breaking lines before `width` columns.
fn wrap(tokens: &[String], width: usize) -> String {
    let mut text = String::new();
    let mut line = 0;
    for token in tokens {
        if line > 0 && line + 1 + token.len() > width {
            text.push('\n');
            line = 0;
        } else if line > 0 {
            text.push(' ');
            line += 1;
        }
        text.push_str(token);
        line += token.len();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::uci::UciMove;

    fn play(game: &mut Game, moves: &[&str]) {
        for uci in moves {
            let m = uci
                .parse::<UciMove>()
                .expect("uci")
                .to_move(game.current())
                .expect("legal");
            assert!(game.play(m));
        }
    }

    #[test]
    fn writes_tags_moves_and_result() {
        let mut game = Game::new();
        play(&mut game, &["f2f3", "e7e5", "g2g4", "d8h4"]);
        let tags = Tags {
            event: "Casual game".into(),
            site: "FemtoChess".into(),
            date: "2026.12.12".into(),
            utc_date: Some("2026.12.11".into()),
            utc_time: Some("23:30:05".into()),
            white: "Player".into(),
            black: "Maia 1500".into(),
            black_elo: Some(1500),
            time_control: Some(TimeTags::Shared("900+10".into())),
            eco: Some("A00".into()),
            opening: Some("Amar Opening".into()),
            ..Tags::default()
        };
        let pgn = write(&game, &tags, game.end());
        assert_eq!(
            pgn,
            "[Event \"Casual game\"]\n[Site \"FemtoChess\"]\n[Date \"2026.12.12\"]\n[Round \"-\"]\n\
             [White \"Player\"]\n[Black \"Maia 1500\"]\n[Result \"0-1\"]\n\
             [UTCDate \"2026.12.11\"]\n[UTCTime \"23:30:05\"]\n[BlackElo \"1500\"]\n\
             [TimeControl \"900+10\"]\n[ECO \"A00\"]\n[Opening \"Amar Opening\"]\n\n\
             1. f3 e5 2. g4 Qh4# 0-1\n"
        );
    }

    /// Found by the fuzzer: a name over two lines ended its tag early, and the game with it.
    #[test]
    fn a_name_over_two_lines_stays_in_its_tag() {
        let mut game = Game::new();
        play(&mut game, &["b2b3"]);
        let tags = Tags {
            event: "A \"club\"\n\nb4 *\r\n\0game".into(),
            ..Tags::default()
        };
        let text = write(&game, &tags, None);
        let read = crate::record::Record::read(text.as_bytes()).expect("a game");
        assert_eq!(read.game.moves(), game.moves());
        assert_eq!(read.tags.event, "A \"club\"  b4 *   game");
    }

    #[test]
    fn unfinished_games_other_starts_and_long_lines() {
        let start = femtochess_test_support::position("4k3/8/8/8/8/8/4P3/4K3 b - - 0 30");
        let mut game = Game::from_position(start);
        play(&mut game, &["e8d7", "e2e4"]);
        let pgn = write(&game, &Tags::default(), None);
        assert!(pgn.contains("[Result \"*\"]"));
        assert!(!pgn.contains("UTCDate") && !pgn.contains("UTCTime"));
        assert!(pgn.contains("[SetUp \"1\"]\n[FEN \"4k3/8/8/8/8/8/4P3/4K3 b - - 0 30\"]"));
        assert!(pgn.ends_with("30... Kd7 31. e4 *\n"));

        let mut long = Game::new();
        for _ in 0..20 {
            play(&mut long, &["g1f3", "g8f6", "f3g1", "f6g8"]);
        }
        let text = write(&long, &Tags::default(), None);
        assert!(text.lines().all(|l| l.len() <= 80));
    }

    fn mv(position: &Chess, uci: &str) -> Move {
        uci.parse::<UciMove>()
            .expect("uci")
            .to_move(position)
            .expect("legal")
    }

    /// A Ruy Lopez where White blunders a knight, then plays a dubious move: their marks as
    /// NAGs, the tutor's comments, the better lines as variations; Black's moves after them
    /// numbered again.
    fn annotated() -> String {
        let mut game = Game::new();
        play(
            &mut game,
            &[
                "e2e4", "e7e5", "g1f3", "b8c6", "f1b5", "a7a6", "b5a4", "g8f6", "f3e5", "c6e5",
            ],
        );
        let before = &game.positions()[8];
        let better = vec![mv(before, "e1g1"), {
            let mut after = before.clone();
            after.play_unchecked(mv(before, "e1g1"));
            mv(&after, "f8e7")
        }];
        let mut annotations = vec![None; 10];
        annotations[8] = Some(Annotation {
            nag: Some(4),
            comment: Some(
                "+0.3 → −2.6. Better: O-O (+0.4). 6% of players at 1500 {play} it.".into(),
            ),
            variation: better,
        });
        annotations[9] = Some(Annotation {
            nag: Some(1),
            ..Annotation::default()
        });
        write_annotated(&game, &Tags::default(), None, &annotations)
    }

    #[test]
    fn writes_the_tutors_annotations() {
        let text = annotated();
        let moves = text.split("\n\n").nth(1).expect("the moves");
        assert_eq!(
            moves.trim_end().replace('\n', " "),
            "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. Nxe5 $4 { +0.3 → −2.6. Better: O-O \
             (+0.4). 6% of players at 1500 play it. } ( 5. O-O Be7 ) 5... Nxe5 $1 *"
        );
        // A comment is not broken: its line may be longer than the others (PGN's limit: 255).
        assert!(text.lines().all(|l| l.len() <= 255));
    }

    /// What a PGN reader reads of it (niklasf's pgn-reader, the same author's as the parsers
    /// Lichess's import is built on): every move of the game in its main line, the marks, the
    /// comments and the variation.
    #[test]
    fn a_pgn_reader_reads_the_annotations() {
        use pgn_reader::{Nag, RawComment, Reader, SanPlus, Skip, Visitor};
        use std::ops::ControlFlow;

        #[derive(Default)]
        struct Read {
            main: Vec<String>,
            nags: Vec<(usize, u8)>,
            comments: Vec<String>,
            variation: Vec<String>,
            depth: usize,
        }
        struct Reading;
        impl Visitor for Reading {
            type Tags = ();
            type Movetext = Read;
            type Output = Read;
            fn begin_tags(&mut self) -> ControlFlow<Read, ()> {
                ControlFlow::Continue(())
            }
            fn begin_movetext(&mut self, (): ()) -> ControlFlow<Read, Read> {
                ControlFlow::Continue(Read::default())
            }
            fn san(&mut self, read: &mut Read, san: SanPlus) -> ControlFlow<Read> {
                match read.depth {
                    0 => read.main.push(san.to_string()),
                    _ => read.variation.push(san.to_string()),
                }
                ControlFlow::Continue(())
            }
            fn nag(&mut self, read: &mut Read, nag: Nag) -> ControlFlow<Read> {
                read.nags.push((read.main.len(), nag.0));
                ControlFlow::Continue(())
            }
            fn comment(&mut self, read: &mut Read, comment: RawComment<'_>) -> ControlFlow<Read> {
                read.comments.push(
                    String::from_utf8_lossy(comment.as_bytes())
                        .trim()
                        .to_string(),
                );
                ControlFlow::Continue(())
            }
            fn begin_variation(&mut self, read: &mut Read) -> ControlFlow<Read, Skip> {
                read.depth += 1;
                ControlFlow::Continue(Skip(false))
            }
            fn end_variation(&mut self, read: &mut Read) -> ControlFlow<Read> {
                read.depth -= 1;
                ControlFlow::Continue(())
            }
            fn end_game(&mut self, read: Read) -> Read {
                read
            }
        }
        let text = annotated();
        let read = Reader::new(text.as_bytes())
            .read_game(&mut Reading)
            .expect("read")
            .expect("a game");
        assert_eq!(read.main.len(), 10);
        assert_eq!(read.main[8], "Nxe5");
        assert_eq!(read.nags, [(9, 4), (10, 1)]);
        assert_eq!(
            read.comments,
            ["+0.3 → −2.6. Better: O-O (+0.4). 6% of players at 1500 play it."]
        );
        assert_eq!(read.variation, ["O-O", "Be7"]);
    }
}
