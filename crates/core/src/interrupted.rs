//! The game in progress, kept across a power cut: the session says what to keep after each
//! change of the game ([`crate::session::Effect::Persist`]), the board writes it where a power cut
//! cannot leave it half written (its NVS), and gives it back when it is switched on again
//! ([`crate::session::Session::offer_interrupted`]).
//!
//! A small versioned text: the starting position, the moves, the player's side and the board's
//! orientation, the time control and the mode, each side's time at the start of its turn and the
//! moves it made, and the engine's move still to be made on the board. The engine and its level
//! are the preferences', kept on the card whenever they change.

use std::time::Duration;

use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{Board, ByColor, CastlingMode, Chess, Color, EnPassantMode, Move, Position};

use crate::board::Orientation;
use crate::clock::Cadence;
use crate::commands::Mode;
use crate::game::Game;
use crate::preferences::{SAVED_MODES, mode_name};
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
        let mut t = toml::Table::new();
        t.insert("version".into(), VERSION.into());
        let start = &self.game.positions()[0];
        t.insert(
            "start".into(),
            Fen::from_position(start, EnPassantMode::Legal)
                .to_string()
                .into(),
        );
        let moves: Vec<String> = self.game.moves().iter().map(uci).collect();
        t.insert("moves".into(), moves.join(" ").into());
        t.insert("human".into(), color_name(self.human).into());
        let bottom = match self.orientation {
            Orientation::WhiteBottom => Color::White,
            Orientation::BlackBottom => Color::Black,
        };
        t.insert("bottom".into(), color_name(bottom).into());
        t.insert("cadence".into(), self.cadence.text().into());
        t.insert("mode".into(), mode_name(self.mode).into());
        for color in Color::ALL {
            let name = color_name(color);
            let ms = i64::try_from(self.time.get(color).as_millis()).unwrap_or(i64::MAX);
            t.insert(format!("{name}_ms"), ms.into());
            t.insert(
                format!("{name}_moves"),
                i64::from(*self.moves.get(color)).into(),
            );
        }
        if let Some(m) = &self.engine_move {
            t.insert("engine_move".into(), uci(m).into());
        }
        if self.aids != Aids::default() {
            t.insert("aids".into(), self.aids.to_text().into());
        }
        t.to_string()
    }

    /// Reads [`Interrupted::to_text`]'s text; `None` if it is not one, of another version, or
    /// its moves are not legal.
    pub fn parse(text: &str) -> Option<Interrupted> {
        let t: toml::Table = text.parse().ok()?;
        if t.get("version")?.as_integer()? != VERSION {
            return None;
        }
        let string = |key: &str| t.get(key).and_then(toml::Value::as_str);
        let start: Chess = string("start")?
            .parse::<Fen>()
            .ok()?
            .into_position(CastlingMode::Standard)
            .ok()?;
        let mut game = Game::from_position(start);
        for uci in string("moves")?.split_whitespace() {
            let m = uci.parse::<UciMove>().ok()?.to_move(game.current()).ok()?;
            game.play(m);
        }
        let engine_move = match string("engine_move") {
            Some(uci) => Some(uci.parse::<UciMove>().ok()?.to_move(game.current()).ok()?),
            None => None,
        };
        let orientation = match color_of(string("bottom")?)? {
            Color::White => Orientation::WhiteBottom,
            Color::Black => Orientation::BlackBottom,
        };
        let mode = SAVED_MODES
            .iter()
            .find(|(_, name)| Some(*name) == string("mode"))
            .map(|(mode, _)| *mode)?;
        let number = |key: &str| t.get(key).and_then(toml::Value::as_integer);
        let time = |color: Color| {
            number(&format!("{}_ms", color_name(color)))
                .and_then(|ms| u64::try_from(ms).ok())
                .map(Duration::from_millis)
        };
        let moves = |color: Color| {
            number(&format!("{}_moves", color_name(color))).and_then(|n| u32::try_from(n).ok())
        };
        Some(Interrupted {
            game,
            human: color_of(string("human")?)?,
            orientation,
            cadence: Cadence::parse(string("cadence")?)?,
            mode,
            time: ByColor {
                white: time(Color::White)?,
                black: time(Color::Black)?,
            },
            moves: ByColor {
                white: moves(Color::White)?,
                black: moves(Color::Black)?,
            },
            engine_move,
            aids: string("aids").map(Aids::parse).unwrap_or_default(),
        })
    }
}

fn color_name(color: Color) -> &'static str {
    match color {
        Color::White => "white",
        Color::Black => "black",
    }
}

fn color_of(name: &str) -> Option<Color> {
    match name {
        "white" => Some(Color::White),
        "black" => Some(Color::Black),
        _ => None,
    }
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
                black: Duration::from_millis(5_371_000),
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
        assert!(Interrupted::parse("").is_none());
        assert!(Interrupted::parse("version = 2").is_none());
        let kept = Interrupted {
            aids: Aids::default(),
            game: Game::new(),
            human: Color::White,
            orientation: Orientation::WhiteBottom,
            cadence: Cadence::Game(TimeControl::fischer(15, 10)),
            mode: Mode::Normal,
            time: ByColor {
                white: Duration::from_secs(900),
                black: Duration::from_secs(900),
            },
            moves: ByColor { white: 0, black: 0 },
            engine_move: None,
        };
        let text = kept.to_text().replace("moves = \"\"", "moves = \"e2e5\"");
        assert!(Interrupted::parse(&text).is_none(), "an illegal move");
    }
}
