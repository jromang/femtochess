//! The game in progress, kept across a power cut: the session says what to keep after each
//! change of the game ([`crate::session::Effect::Persist`]), the board writes it where a power cut
//! cannot leave it half written (its NVS), and gives it back when it is switched on again
//! ([`crate::session::Session::offer_interrupted`]).
//!
//! A small versioned text: the starting position, the moves, the player's side and the board's
//! orientation, the time control and the mode, each side's time at the start of its turn and the
//! moves it made, and the engine's move still to be made on the board. The engine and its level
//! are the preferences', kept on the card whenever they change.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{Board, ByColor, CastlingMode, Chess, Color, EnPassantMode, Move, Position};

use crate::board::Orientation;
use crate::clock::Cadence;
use crate::commands::Mode;
use crate::game::Game;
use crate::personal::{by_name, table_of};
use crate::preferences::file::Time;
use crate::session::Aids;

/// The key the game in progress is kept under.
pub const KEY: &str = "game";

/// The text's version: another is not read.
const VERSION: i64 = 1;

/// A game in progress, as kept.
#[derive(Clone, Debug)]
pub struct Interrupted {
    pub game: Game,
    pub human: Color,
    pub orientation: Orientation,
    pub cadence: Cadence,
    pub mode: Mode,
    /// Each side's time at the start of its turn: a turn the power cut stopped starts again.
    pub time: ByColor<Duration>,
    /// The moves each side completed on its clock (a tournament's periods count them).
    pub moves: ByColor<u32>,
    /// The engine's move, chosen and still to be made on the board.
    pub engine_move: Option<Move>,
    /// The help it had.
    pub aids: Aids,
}

impl Interrupted {
    /// Whether `board` shows the game: its position, or the engine's move already made on it.
    pub fn shown_by(&self, board: &Board) -> bool {
        let position = self.game.current();
        position.board() == board
            || self
                .engine_move
                .and_then(|m| position.clone().play(m).ok())
                .is_some_and(|after| after.board() == board)
    }

    /// The text kept.
    pub fn to_text(&self) -> String {
        let uci = |m: &Move| UciMove::from_standard(*m).to_string();
        let start = Fen::from_position(&self.game.positions()[0], EnPassantMode::Legal);
        // TOML's integers are signed.
        let most = i64::MAX.unsigned_abs();
        let ms = |time: Duration| u64::try_from(time.as_millis()).map_or(most, |ms| ms.min(most));
        let moves: Vec<String> = self.game.moves().iter().map(uci).collect();
        let kept = Kept {
            version: VERSION,
            start: start.to_string(),
            moves: moves.join(" "),
            human: self.human,
            bottom: match self.orientation {
                Orientation::WhiteBottom => Color::White,
                Orientation::BlackBottom => Color::Black,
            },
            cadence: Time(self.cadence),
            mode: self.mode,
            white_ms: ms(self.time.white),
            white_moves: self.moves.white,
            black_ms: ms(self.time.black),
            black_moves: self.moves.black,
            engine_move: self.engine_move.as_ref().map(uci),
            aids: (self.aids != Aids::default()).then(|| self.aids.to_text()),
        };
        table_of(&kept).to_string()
    }

    /// Reads [`Interrupted::to_text`]'s text. A game is given back whole or not at all.
    pub fn parse(text: &str) -> Result<Interrupted, Unreadable> {
        let table: toml::Table = text.parse().map_err(Unreadable::Text)?;
        // The version first: another's keys are its own.
        match table.get("version").and_then(toml::Value::as_integer) {
            Some(VERSION) => {}
            other => return Err(Unreadable::Version(other)),
        }
        let kept = Kept::deserialize(table).map_err(Unreadable::Text)?;
        let start: Chess = kept
            .start
            .parse::<Fen>()
            .ok()
            .and_then(|fen| fen.into_position(CastlingMode::Standard).ok())
            .ok_or(Unreadable::Start(kept.start))?;
        let mut game = Game::from_position(start);
        let legal = |uci: &str, game: &Game| {
            let m = uci.parse::<UciMove>().ok();
            m.and_then(|m| m.to_move(game.current()).ok())
                .ok_or_else(|| Unreadable::Move(uci.to_string()))
        };
        for uci in kept.moves.split_whitespace() {
            let m = legal(uci, &game)?;
            game.play(m);
        }
        let engine_move = match &kept.engine_move {
            Some(uci) => Some(legal(uci, &game)?),
            None => None,
        };
        Ok(Interrupted {
            game,
            human: kept.human,
            orientation: match kept.bottom {
                Color::White => Orientation::WhiteBottom,
                Color::Black => Orientation::BlackBottom,
            },
            cadence: kept.cadence.0,
            mode: kept.mode,
            time: ByColor {
                white: Duration::from_millis(kept.white_ms),
                black: Duration::from_millis(kept.black_ms),
            },
            moves: ByColor {
                white: kept.white_moves,
                black: kept.black_moves,
            },
            engine_move,
            aids: kept.aids.as_deref().map(Aids::parse).unwrap_or_default(),
        })
    }
}

/// Why a text kept gives no game back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// Not TOML, or a value missing or wrong.
    Text(toml::de::Error),
    /// Of another version, or without one.
    Version(Option<i64>),
    /// The starting position is none.
    Start(String),
    /// Not a legal move where it is.
    Move(String),
}

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unreadable::Text(e) => write!(f, "{}", e.message()),
            Unreadable::Version(Some(version)) => write!(f, "of version {version}"),
            Unreadable::Version(None) => write!(f, "without a version"),
            Unreadable::Start(fen) => write!(f, "{fen:?} is no position"),
            Unreadable::Move(uci) => write!(f, "{uci:?} is not legal"),
        }
    }
}

impl std::error::Error for Unreadable {}

/// The text's values.
#[derive(Serialize, Deserialize)]
struct Kept {
    version: i64,
    /// FEN.
    start: String,
    /// UCI, separated by spaces.
    moves: String,
    #[serde(with = "by_name")]
    human: Color,
    /// The side at the bottom of the board.
    #[serde(with = "by_name")]
    bottom: Color,
    cadence: Time,
    #[serde(with = "by_name")]
    mode: Mode,
    white_ms: u64,
    white_moves: u32,
    black_ms: u64,
    black_moves: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    engine_move: Option<String>,
    /// The help it had, by name: absent when it had none.
    #[serde(skip_serializing_if = "Option::is_none")]
    aids: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::TimeControl;

    fn game(start: &str, moves: &str) -> Game {
        let start: Chess = start
            .parse::<Fen>()
            .expect("FEN")
            .into_position(CastlingMode::Standard)
            .expect("legal");
        let mut game = Game::from_position(start);
        for uci in moves.split_whitespace() {
            let m = uci
                .parse::<UciMove>()
                .expect("UCI")
                .to_move(game.current())
                .expect("legal");
            game.play(m);
        }
        game
    }

    #[test]
    fn the_text_gives_the_game_back() {
        let game = game(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "e2e4 e7e5 g1f3 b8c6 f1c4 g8f6 e1g1",
        );
        let reply = "f8c5"
            .parse::<UciMove>()
            .expect("UCI")
            .to_move(game.current())
            .expect("legal");
        let kept = Interrupted {
            aids: Aids {
                hint: true,
                moved_now: true,
                ..Aids::default()
            },
            game,
            human: Color::White,
            orientation: Orientation::WhiteBottom,
            cadence: Cadence::tournament(40, 90, 30, 30),
            mode: Mode::Brain,
            time: ByColor {
                white: Duration::from_millis(5_398_500),
                black: Duration::from_secs(5371),
            },
            moves: ByColor { white: 4, black: 3 },
            engine_move: Some(reply),
        };
        let back = Interrupted::parse(&kept.to_text()).expect("read back");
        assert_eq!(back.game.moves(), kept.game.moves());
        assert_eq!(back.game.positions()[0], kept.game.positions()[0]);
        assert_eq!(back.human, Color::White);
        assert_eq!(back.orientation, Orientation::WhiteBottom);
        assert_eq!(back.cadence, kept.cadence);
        assert_eq!(back.mode, Mode::Brain);
        assert_eq!(back.time, kept.time);
        assert_eq!(back.moves, kept.moves);
        assert_eq!(back.engine_move, Some(reply));
        assert_eq!(back.aids, kept.aids);
    }

    /// A game from a position set up on the board, the player Black, the board turned round.
    #[test]
    fn a_set_up_position_and_black_are_kept() {
        let kept = Interrupted {
            aids: Aids::default(),
            game: game("4k3/8/8/8/8/8/4P3/4K3 b - - 0 1", "e8d7 e2e4"),
            human: Color::Black,
            orientation: Orientation::BlackBottom,
            cadence: Cadence::Game(TimeControl::fischer(5, 3)),
            mode: Mode::Normal,
            time: ByColor {
                white: Duration::from_secs(290),
                black: Duration::from_secs(301),
            },
            moves: ByColor { white: 1, black: 1 },
            engine_move: None,
        };
        let back = Interrupted::parse(&kept.to_text()).expect("read back");
        assert_eq!(back.game.ply_count(), 2);
        assert_eq!(back.game.current(), kept.game.current());
        assert_eq!(
            (back.human, back.orientation),
            (Color::Black, Orientation::BlackBottom)
        );
        assert!(back.shown_by(kept.game.current().board()));
    }

    #[test]
    fn another_text_is_not_read() {
        let parse = |text: &str| Interrupted::parse(text).map(|_| ());
        assert_eq!(parse(""), Err(Unreadable::Version(None)));
        assert_eq!(parse("version = 2"), Err(Unreadable::Version(Some(2))));
        assert!(matches!(parse("version = 1"), Err(Unreadable::Text(_))));
        let kept = Interrupted {
            aids: Aids::default(),
            game: Game::new(),
            human: Color::White,
            orientation: Orientation::WhiteBottom,
            cadence: Cadence::Game(TimeControl::fischer(15, 10)),
            mode: Mode::Normal,
            time: ByColor {
                white: Duration::from_mins(15),
                black: Duration::from_mins(15),
            },
            moves: ByColor { white: 0, black: 0 },
            engine_move: None,
        };
        let text = kept.to_text().replace("moves = \"\"", "moves = \"e2e5\"");
        assert_eq!(parse(&text), Err(Unreadable::Move("e2e5".into())));
    }
}
