//! The UCI protocol's text, both ways: what a GUI says to an engine (`position`, `go`) and
//! what an engine answers (`info`, `bestmove`). FemtoChess speaks it to an engine on a computer
//! of the network, and the computer's bridge speaks it for Gaia.

use std::fmt::Write as _;
use std::time::Duration;

use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, EnPassantMode, Move, Position};

use crate::{Analysis, Clock, Limits, Line, Score};

fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

/// The move written `text` in `position`, if it is legal there.
pub fn read_move(position: &Chess, text: &str) -> Option<Move> {
    UciMove::from_ascii(text.as_bytes())
        .ok()?
        .to_move(position)
        .ok()
}

/// The legal move that leads from a game's position to its next one.
pub fn move_between(before: &Chess, after: &Chess) -> Option<Move> {
    before.legal_moves().into_iter().find(|&m| {
        let mut played = before.clone();
        played.play_unchecked(m);
        played == *after
    })
}

/// The moves of a line from `position`, as far as they are legal.
fn read_line<'a>(position: &Chess, words: impl Iterator<Item = &'a str>) -> Vec<Move> {
    let mut pos = position.clone();
    let mut moves = Vec::new();
    for word in words {
        let Some(m) = read_move(&pos, word) else {
            break;
        };
        moves.push(m);
        pos.play_unchecked(m);
    }
    moves
}

/// The most lines of an analysis: no position has as many moves.
const MOST_LINES: usize = 256;

/// One `info` line, `info depth 12 … multipv 2 score cp 31 … pv e2e4 e7e5 …`: its place among
/// the lines (1 the best), its depth and the line, the moves read from `position`. `None` for
/// the other lines, for a score that is only a bound, and for a place no line can have.
pub fn parse_info(text: &str, position: &Chess) -> Option<(usize, u32, Line)> {
    let mut words = text.split_whitespace();
    if words.next() != Some("info") {
        return None;
    }
    let (mut depth, mut multipv, mut score) = (None, 1, None);
    let mut moves = Vec::new();
    while let Some(word) = words.next() {
        match word {
            "depth" => depth = words.next()?.parse().ok(),
            "multipv" => multipv = words.next()?.parse().ok()?,
            "score" => {
                score = match (words.next()?, words.next()?.parse().ok()?) {
                    ("cp", cp) => Some(Score::Centipawns(cp)),
                    ("mate", n) => Some(Score::Mate(n)),
                    _ => return None,
                };
            }
            "lowerbound" | "upperbound" => return None,
            "pv" => moves = read_line(position, words.by_ref()),
            // Free text runs to the end of the line.
            "string" => break,
            _ => {}
        }
    }
    if moves.is_empty() || !(1..=MOST_LINES).contains(&multipv) {
        return None;
    }
    Some((multipv, depth?, Line { score, moves }))
}

/// Gathers the `info` lines of a search into its latest analysis.
#[derive(Clone, Debug, Default)]
pub struct InfoReader {
    analysis: Analysis,
}

impl InfoReader {
    /// Reads `text`; the analysis so far if it changed it.
    pub fn read(&mut self, text: &str, position: &Chess) -> Option<&Analysis> {
        let (place, depth, line) = parse_info(text, position)?;
        if place == 1 {
            self.analysis.depth = depth;
        }
        if self.analysis.lines.len() < place {
            self.analysis.lines.resize(place, line.clone());
        }
        self.analysis.lines[place - 1] = line;
        Some(&self.analysis)
    }

    /// The search's last analysis.
    pub fn into_analysis(self) -> Analysis {
        self.analysis
    }
}

/// An `info` line for a line of an analysis. A table's verdict is written as UCI engines write
/// theirs: a score of 20,000 centipawns less the distance to zeroing.
pub fn info_line(place: usize, depth: u32, line: &Line) -> String {
    let score = match line.score {
        Some(Score::Centipawns(cp)) => format!(" score cp {cp}"),
        Some(Score::Mate(n)) => format!(" score mate {n}"),
        Some(Score::Tablebase { wdl, dtz }) => {
            let cp = 20_000 - dtz.unwrap_or(0) as i32;
            format!(" score cp {}", cp * i32::from(wdl.signum()))
        }
        None => String::new(),
    };
    let pv: Vec<String> = line.moves.iter().map(|&m| uci(m)).collect();
    format!(
        "info depth {} multipv {place}{score} pv {}",
        depth.max(1),
        pv.join(" ")
    )
}

/// The `bestmove` line of a search's result.
pub fn bestmove_line(best: Option<Move>, ponder: Option<Move>) -> String {
    match (best, ponder) {
        (Some(best), Some(ponder)) => format!("bestmove {} ponder {}", uci(best), uci(ponder)),
        (Some(best), None) => format!("bestmove {}", uci(best)),
        // No legal move: UCI's null move.
        (None, _) => "bestmove 0000".to_string(),
    }
}

/// The `position` command for `position` reached by `history` (the game's positions, the
/// current one last): its first position and the moves since, so that the engine sees the
/// repetitions; the position alone if `history` does not lead to it.
pub fn position_command(position: &Chess, history: &[Chess]) -> String {
    let fen = |p: &Chess| Fen::from_position(p, EnPassantMode::Legal).to_string();
    let first = history.first().filter(|_| history.last() == Some(position));
    let moves: Option<Vec<String>> = first.and_then(|_| {
        history
            .windows(2)
            .map(|pair| move_between(&pair[0], &pair[1]).map(uci))
            .collect()
    });
    match (first, moves) {
        (Some(first), Some(moves)) if !moves.is_empty() => {
            format!("position fen {} moves {}", fen(first), moves.join(" "))
        }
        _ => format!("position fen {}", fen(position)),
    }
}

/// The `go` command for `limits`; a few seconds when nothing limits it.
pub fn go_command(limits: &Limits) -> String {
    let ms = |d: Duration| d.as_millis();
    if limits.infinite {
        return "go infinite".to_string();
    }
    let mut out = String::from("go");
    if let Some(depth) = limits.depth {
        let _ = write!(out, " depth {depth}");
    }
    if let Some(nodes) = limits.nodes {
        let _ = write!(out, " nodes {nodes}");
    }
    if let Some(movetime) = limits.movetime {
        let _ = write!(out, " movetime {}", ms(movetime));
    }
    if let Some(clock) = limits.clock {
        let _ = write!(
            out,
            " wtime {} btime {} winc {} binc {}",
            ms(clock.white),
            ms(clock.black),
            ms(clock.increment),
            ms(clock.increment)
        );
        if let Some(n) = clock.moves_to_go {
            let _ = write!(out, " movestogo {n}");
        }
    }
    if out == "go" {
        out += " movetime 3000";
    }
    out
}

/// The position and the game's positions of a `position` command's words (after `position`).
pub fn parse_position(words: &[&str]) -> Option<(Chess, Vec<Chess>)> {
    let (start, rest) = match *words.first()? {
        "startpos" => (Chess::default(), &words[1..]),
        "fen" => {
            let end = words
                .iter()
                .position(|&w| w == "moves")
                .unwrap_or(words.len());
            let fen: Fen = words[1..end].join(" ").parse().ok()?;
            (
                fen.into_position(CastlingMode::Standard).ok()?,
                &words[end..],
            )
        }
        _ => return None,
    };
    let mut position = start.clone();
    let mut history = vec![start];
    if rest.first() == Some(&"moves") {
        for word in &rest[1..] {
            let m = read_move(&position, word)?;
            position.play_unchecked(m);
            history.push(position.clone());
        }
    }
    Some((position, history))
}

/// The limits of a `go` command's words (after `go`).
pub fn parse_go(words: &[&str]) -> Limits {
    let mut limits = Limits::default();
    let mut clock = Clock {
        white: Duration::ZERO,
        black: Duration::ZERO,
        increment: Duration::ZERO,
        moves_to_go: None,
    };
    let (mut timed, mut increments) = (false, [Duration::ZERO; 2]);
    let mut words = words.iter();
    let ms = |w: Option<&&str>| {
        w.and_then(|w| w.parse::<u64>().ok())
            .map(Duration::from_millis)
    };
    while let Some(&word) = words.next() {
        match word {
            "infinite" => limits.infinite = true,
            "depth" => limits.depth = words.next().and_then(|w| w.parse().ok()),
            "nodes" => limits.nodes = words.next().and_then(|w| w.parse().ok()),
            "movetime" => limits.movetime = ms(words.next()),
            "wtime" => {
                clock.white = ms(words.next()).unwrap_or_default();
                timed = true;
            }
            "btime" => {
                clock.black = ms(words.next()).unwrap_or_default();
                timed = true;
            }
            "winc" => increments[0] = ms(words.next()).unwrap_or_default(),
            "binc" => increments[1] = ms(words.next()).unwrap_or_default(),
            "movestogo" => clock.moves_to_go = words.next().and_then(|w| w.parse().ok()),
            _ => {}
        }
    }
    if timed {
        clock.increment = increments[0].max(increments[1]);
        limits.clock = Some(clock);
    }
    limits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ucis(moves: &[Move]) -> Vec<String> {
        moves.iter().map(|&m| uci(m)).collect()
    }

    #[test]
    fn a_table_verdict_keeps_its_sign_and_distance_over_uci() {
        let pos = Chess::default();
        let first = read_move(&pos, "e2e4").expect("legal opening");
        for (wdl, dtz, cp) in [(2, Some(4), 19996), (-2, Some(7), -19993), (0, None, 0)] {
            let line = Line {
                score: Some(Score::Tablebase { wdl, dtz }),
                moves: vec![first],
            };
            let text = info_line(1, 0, &line);
            let (place, depth, found) = parse_info(&text, &pos).expect("UCI info");
            assert_eq!((place, depth), (1, 1));
            assert_eq!(found.score, Some(Score::Centipawns(cp)));
            assert_eq!(found.moves, [first]);
        }
        let next = pos.play(first).expect("legal opening");
        let reply = read_move(&next, "e7e5").expect("legal reply");
        assert_eq!(
            bestmove_line(Some(first), Some(reply)),
            "bestmove e2e4 ponder e7e5"
        );
    }

    #[test]
    fn info_lines() {
        let start = Chess::default();
        let line = "info depth 12 seldepth 18 multipv 2 score cp -31 nodes 1000 nps 5 hashfull 1 \
                    tbhits 0 time 2 pv e2e4 e7e5 g1f3";
        let (place, depth, read) = parse_info(line, &start).expect("a line");
        assert_eq!(
            (place, depth, read.score),
            (2, 12, Some(Score::Centipawns(-31)))
        );
        assert_eq!(ucis(&read.moves), ["e2e4", "e7e5", "g1f3"]);
        let mate = parse_info("info depth 5 score mate -2 pv e2e4", &start).expect("a line");
        assert_eq!(mate.2.score, Some(Score::Mate(-2)));
        // Bounds, lines without moves, other lines.
        assert!(parse_info("info depth 5 score cp 10 lowerbound pv e2e4", &start).is_none());
        assert!(parse_info("info depth 13 seldepth 35 nodes 10 nps 4 time 2", &start).is_none());
        assert!(parse_info("info string pv e2e4", &start).is_none());
        assert!(parse_info("bestmove e2e4", &start).is_none());
        // A line cut where a move is unknown.
        let cut = parse_info("info depth 3 score cp 0 pv e2e4 e2e4", &start).expect("a line");
        assert_eq!(cut.2.moves.len(), 1);
        // Written back as it was read.
        let written = info_line(2, 12, &read);
        assert_eq!(
            written,
            "info depth 12 multipv 2 score cp -31 pv e2e4 e7e5 g1f3"
        );
        assert_eq!(parse_info(&written, &start), Some((2, 12, read)));
    }

    #[test]
    fn the_reader_keeps_each_place() {
        let start = Chess::default();
        let mut reader = InfoReader::default();
        reader.read("info depth 4 multipv 1 score cp 20 pv e2e4", &start);
        let analysis = reader
            .read("info depth 4 multipv 2 score cp 10 pv d2d4", &start)
            .expect("read")
            .clone();
        assert_eq!((analysis.depth, analysis.lines.len()), (4, 2));
        assert!(reader.read("info nodes 5", &start).is_none());
    }

    /// The lines come from a computer on the network: a place is not a number of lines to hold.
    #[test]
    fn a_place_no_line_can_have() {
        let start = Chess::default();
        let mut reader = InfoReader::default();
        for place in ["0", "257", "4000000000", "18446744073709551615"] {
            let line = format!("info depth 4 multipv {place} score cp 20 pv e2e4");
            assert!(reader.read(&line, &start).is_none(), "{place}");
        }
    }

    /// The game goes as its moves, so that the engine sees repetitions; a position alone when
    /// the history does not lead to it.
    #[test]
    fn positions_both_ways() {
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for text in ["e2e4", "e7e5", "e1e2"] {
            let m = read_move(&position, text).expect("legal");
            position.play_unchecked(m);
            history.push(position.clone());
        }
        let command = position_command(&position, &history);
        assert_eq!(
            command,
            "position fen rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1 moves e2e4 \
             e7e5 e1e2"
        );
        let words: Vec<&str> = command.split_whitespace().skip(1).collect();
        let (read, read_history) = parse_position(&words).expect("a position");
        assert_eq!((read, read_history.len()), (position.clone(), 4));
        let alone = position_command(&position, &history[..2]);
        assert!(alone.starts_with("position fen rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPPKPPP/"));
        let words = ["startpos", "moves", "e2e4"];
        assert_eq!(parse_position(&words).expect("a position").1.len(), 2);
        assert!(parse_position(&["startpos", "moves", "e2e5"]).is_none());
    }

    #[test]
    fn go_both_ways() {
        let clock = Clock {
            white: Duration::from_secs(60),
            black: Duration::from_secs(50),
            increment: Duration::from_secs(2),
            moves_to_go: Some(20),
        };
        let limits = Limits {
            clock: Some(clock),
            ..Limits::default()
        };
        let command = go_command(&limits);
        assert_eq!(
            command,
            "go wtime 60000 btime 50000 winc 2000 binc 2000 movestogo 20"
        );
        let words: Vec<&str> = command.split_whitespace().skip(1).collect();
        assert_eq!(parse_go(&words).clock, Some(clock));
        assert_eq!(go_command(&Limits::default()), "go movetime 3000");
        let infinite = Limits {
            infinite: true,
            ..Limits::default()
        };
        assert!(parse_go(&["infinite"]).infinite);
        assert_eq!(go_command(&infinite), "go infinite");
        assert_eq!(parse_go(&["depth", "12"]).depth, Some(12));
    }

    #[test]
    fn bestmoves() {
        let start = Chess::default();
        let e4 = read_move(&start, "e2e4");
        assert_eq!(bestmove_line(e4, None), "bestmove e2e4");
        assert_eq!(bestmove_line(None, None), "bestmove 0000");
    }
}
