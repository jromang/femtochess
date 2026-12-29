//! Validate the subset the machines can play before using the shared UCI parsers.
use std::time::{Duration, Instant};

use femtochess_engines::{Limits, uci};
use shakmaty::{Chess, Color};
use thiserror::Error;

pub(super) enum Command<'a> {
    Uci,
    Ready,
    Stop,
    Quit,
    Ignore,
    New,
    Set(&'a str),
    Position(&'a str),
    Go(&'a str),
}

impl<'a> Command<'a> {
    pub(super) fn parse(line: &'a str) -> Self {
        let line = line.trim();
        let (command, args) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let args = args.trim_start();
        match command {
            "uci" => Self::Uci,
            "isready" => Self::Ready,
            "ucinewgame" => Self::New,
            "setoption" => Self::Set(args),
            "position" => Self::Position(args),
            "go" => Self::Go(args),
            "stop" => Self::Stop,
            "quit" => Self::Quit,
            _ => Self::Ignore,
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub(super) enum Error {
    #[error("invalid position or illegal move")]
    Position,
    #[error("move list exceeds {MAX_PLIES} plies")]
    History,
    #[error("invalid time control")]
    Clock,
    #[error("unsupported search parameter")]
    Unsupported,
}

const MAX_PLIES: usize = 1024;
const FEN_FIELDS: usize = 6;

#[derive(Debug)]
pub(super) struct Game {
    pub(super) position: Chess,
    pub(super) history: Vec<Chess>,
}

impl Default for Game {
    fn default() -> Self {
        Self {
            position: Chess::default(),
            history: vec![Chess::default()],
        }
    }
}

impl Game {
    pub(super) fn read(args: &str) -> Result<Self, Error> {
        let words: Vec<_> = args
            .split_whitespace()
            .take(MAX_PLIES + FEN_FIELDS + 3)
            .collect();
        let start = match words.first() {
            Some(&"startpos") => 1,
            Some(&"fen") => 1 + FEN_FIELDS,
            _ => return Err(Error::Position),
        };
        let suffix = words.get(start..).ok_or(Error::Position)?;
        if words[..start].contains(&"moves") {
            return Err(Error::Position);
        }
        match suffix {
            [] => (),
            ["moves", moves @ ..] if moves.len() > MAX_PLIES => return Err(Error::History),
            ["moves", ..] => (),
            _ => return Err(Error::Position),
        }
        let (position, history) = uci::parse_position(&words).ok_or(Error::Position)?;
        Ok(Self { position, history })
    }

    pub(super) fn setup(&self) -> bool {
        self.history.first() != Some(&Chess::default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Deadline {
    At(Instant),
    Infinite,
    Machine,
}

pub(super) struct Request {
    pub(super) limits: Limits,
    pub(super) deadline: Deadline,
}

pub(super) fn search(args: &str, turn: Color, now: Instant) -> Result<Request, Error> {
    let words: Vec<_> = args.split_whitespace().take(13).collect();
    if words.is_empty() || words == ["infinite"] {
        return Ok(Request {
            limits: uci::parse_go(&words),
            deadline: if words.is_empty() {
                Deadline::Machine
            } else {
                Deadline::Infinite
            },
        });
    }
    let mut increment = Duration::ZERO;
    for (i, pair) in words.chunks(2).enumerate() {
        let [key, value] = pair else {
            return Err(Error::Clock);
        };
        if words[..i * 2].iter().step_by(2).any(|w| w == key) {
            return Err(Error::Clock);
        }
        let value = value.parse::<u32>().map_err(|_| Error::Clock)?;
        match *key {
            "winc" if turn == Color::White => increment = Duration::from_millis(value.into()),
            "binc" if turn == Color::Black => increment = Duration::from_millis(value.into()),
            "winc" | "binc" | "wtime" | "btime" | "movetime" => (),
            "movestogo" if value > 0 => (),
            "movestogo" => return Err(Error::Clock),
            _ => return Err(Error::Unsupported),
        }
    }
    let mut limits = uci::parse_go(&words);
    let remaining = limits.clock.as_mut().map(|clock| {
        clock.increment = increment;
        match turn {
            Color::White => clock.white,
            Color::Black => clock.black,
        }
    });
    let time = remaining
        .into_iter()
        .chain(limits.movetime)
        .min()
        .ok_or(Error::Clock)?;
    if time.is_zero() {
        return Err(Error::Clock);
    }
    let at = now.checked_add(time).ok_or(Error::Clock)?;
    Ok(Request {
        limits,
        deadline: Deadline::At(at),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::Position;

    #[test]
    fn illegal_history_never_becomes_a_different_position() {
        for args in [
            "startpos e2e4",
            "startpos moves e7e5",
            "startpos moves 0000",
            "fen bad",
        ] {
            assert_eq!(
                Game::read(args).expect_err("invalid position"),
                Error::Position
            );
        }
        let game = Game::read("startpos moves e2e4 c7c5 g1f3").expect("legal opening");
        assert_eq!(game.position.turn(), Color::Black);
        assert_eq!(game.history.len(), 4);
        assert!(!game.setup());
        let long = format!(
            "startpos moves {}",
            "g1f3 g8f6 f3g1 f6g8 ".repeat(MAX_PLIES / 4 + 1)
        );
        assert_eq!(
            Game::read(&long).expect_err("over the replay budget"),
            Error::History
        );
    }

    #[test]
    fn the_clock_and_increment_belong_to_the_side_to_move() {
        let now = Instant::now();
        let args = "wtime 300 btime 800 winc 50 binc 10 movetime 600 movestogo 3";
        for (turn, ms, inc) in [(Color::White, 300, 50), (Color::Black, 600, 10)] {
            let request = search(args, turn, now).expect("a clock");
            assert_eq!(
                request.deadline,
                Deadline::At(now + Duration::from_millis(ms))
            );
            let clock = request.limits.clock.expect("both clocks");
            assert_eq!(clock.increment, Duration::from_millis(inc));
            assert_eq!(clock.moves_to_go, Some(3));
        }
        for args in [
            "wtime 100",
            "btime 0",
            "nodes 300",
            "btime 5 btime 6",
            "movetime -1",
            "movetime",
            "ponder",
            "infinite movetime 20",
        ] {
            assert!(search(args, Color::Black, now).is_err());
        }
    }
}
