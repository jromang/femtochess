//! Games as PGN text.

use std::fmt::Write as _;

use shakmaty::fen::Fen;
use shakmaty::san::SanPlus;
use shakmaty::{Chess, Color, EnPassantMode, Position};

use crate::game::{Game, GameEnd};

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
    pub time_control: Option<String>,
    /// "C70".
    pub eco: Option<String>,
    /// "Ruy Lopez: Morphy Defense".
    pub opening: Option<String>,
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

/// The whole game as PGN text, ending with a newline.
pub fn write(game: &Game, tags: &Tags, end: Option<GameEnd>) -> String {
    let result = result(end);
    let mut out = String::new();
    let mut tag = |name: &str, value: &str| {
        let value = if value.is_empty() { "?" } else { value };
        let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
        let _ = writeln!(out, "[{name} \"{escaped}\"]");
    };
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
        tag("TimeControl", tc);
    }
    if let Some(eco) = &tags.eco {
        tag("ECO", eco);
    }
    if let Some(opening) = &tags.opening {
        tag("Opening", opening);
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
    for (i, (&m, before)) in game.moves().iter().zip(game.positions()).enumerate() {
        let number = before.fullmoves().get();
        if before.turn() == Color::White {
            tokens.push(format!("{number}."));
        } else if i == 0 {
            tokens.push(format!("{number}..."));
        }
        tokens.push(SanPlus::from_move(before.clone(), m).to_string());
    }
    tokens.push(result.to_string());
    out.push_str(&wrap(&tokens, 80));
    out.push('\n');
    out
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
    use shakmaty::CastlingMode;
    use shakmaty::fen::Fen;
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
            time_control: Some("900+10".into()),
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

    #[test]
    fn unfinished_games_other_starts_and_long_lines() {
        let start: Chess = "4k3/8/8/8/8/8/4P3/4K3 b - - 0 30"
            .parse::<Fen>()
            .expect("fen")
            .into_position(CastlingMode::Standard)
            .expect("legal");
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
}
