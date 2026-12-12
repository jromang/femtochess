//! The Board API: games played on a physical board.
//!
//! Lichess streams events and game states as NDJSON (one JSON object per line, empty lines to
//! keep the connection alive); moves and actions are short POST requests.

use std::io::{self, BufRead, BufReader, Read};

use femtochess_platform::{Http, HttpRequest, HttpResponse, Method};
use serde::Deserialize;

use crate::{Error, HOST, error_message, form, json, text};

/// An endless answer, read line by line.
pub struct Stream {
    reader: BufReader<Box<dyn Read + Send>>,
}

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stream").finish_non_exhaustive()
    }
}

impl Stream {
    pub fn new(body: Box<dyn Read + Send>) -> Stream {
        Stream {
            reader: BufReader::new(body),
        }
    }

    /// The next line, empty for a keep-alive; `None` once the server closed the stream.
    pub fn next_line(&mut self) -> io::Result<Option<String>> {
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        Ok(Some(line.trim().to_string()))
    }
}

/// An event of the account's stream.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    GameStart {
        game: GameInfo,
    },
    GameFinish {
        game: GameInfo,
    },
    /// Challenges, and anything newer.
    #[serde(other)]
    Other,
}

/// A game as the event stream describes it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    pub game_id: String,
    /// "white" or "black": the side the account plays.
    #[serde(default)]
    pub color: Option<String>,
    /// "bullet", "blitz", "rapid", "classical", "correspondence"…
    #[serde(default)]
    pub speed: Option<String>,
    #[serde(default)]
    pub rated: bool,
    #[serde(default)]
    pub compat: Option<Compat>,
}

impl GameInfo {
    /// A game the board can play now: the Board API allows it, and it is not by
    /// correspondence.
    pub fn playable(&self) -> bool {
        self.compat.as_ref().is_some_and(|c| c.board)
            && self.speed.as_deref() != Some("correspondence")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Compat {
    #[serde(default)]
    pub board: bool,
}

/// A message of a game's stream.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum GameMessage {
    /// Always first: the players, the clock and the state.
    GameFull(Box<GameFull>),
    /// After each move, draw offer, and at the end.
    GameState(GameState),
    #[serde(rename_all = "camelCase")]
    OpponentGone {
        gone: bool,
        #[serde(default)]
        claim_win_in_seconds: Option<u32>,
    },
    /// The chat, and anything newer.
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameFull {
    pub id: String,
    #[serde(default)]
    pub rated: bool,
    #[serde(default)]
    pub speed: String,
    pub white: Player,
    pub black: Player,
    /// "startpos", or a FEN.
    #[serde(default)]
    pub initial_fen: String,
    /// `None` for correspondence.
    #[serde(default)]
    pub clock: Option<ClockSetting>,
    pub state: GameState,
}

/// A player: an account, or the Lichess AI.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub rating: Option<u32>,
    #[serde(default)]
    pub ai_level: Option<u8>,
}

/// Milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct ClockSetting {
    pub initial: u64,
    pub increment: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GameState {
    /// The moves since the start, in UCI, separated by spaces.
    #[serde(default)]
    pub moves: String,
    /// Milliseconds left.
    pub wtime: u64,
    pub btime: u64,
    #[serde(default)]
    pub winc: u64,
    #[serde(default)]
    pub binc: u64,
    /// "started", "mate", "resign", "outoftime", "draw", "aborted"…
    pub status: String,
    /// "white" or "black".
    #[serde(default)]
    pub winner: Option<String>,
    #[serde(default)]
    pub wdraw: bool,
    #[serde(default)]
    pub bdraw: bool,
}

impl GameState {
    pub fn moves(&self) -> impl Iterator<Item = &str> {
        self.moves.split_whitespace()
    }

    /// Whether the game goes on.
    pub fn ongoing(&self) -> bool {
        matches!(self.status.as_str(), "created" | "started")
    }
}

/// A seek for a random opponent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seek {
    pub minutes: u32,
    pub increment: u32,
    pub rated: bool,
}

/// A game against the Lichess AI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiChallenge {
    /// 1 to 8.
    pub level: u8,
    pub minutes: u32,
    pub increment: u32,
    /// "white", "black" or "random".
    pub color: &'static str,
}

fn request(
    http: &dyn Http,
    token: &str,
    method: Method,
    path: &str,
    body: &str,
) -> Result<HttpResponse, Error> {
    let auth = format!("Bearer {token}");
    let url = format!("{HOST}{path}");
    let mut headers = vec![("Authorization", auth.as_str())];
    if method == Method::Post {
        headers.push(("Content-Type", "application/x-www-form-urlencoded"));
    }
    Ok(http.send(&HttpRequest {
        method,
        url: &url,
        headers: &headers,
        body: body.as_bytes(),
    })?)
}

/// A streamed answer, or the error Lichess gave.
fn stream(response: HttpResponse) -> Result<Stream, Error> {
    match response.status {
        200..=299 => Ok(Stream::new(response.body)),
        401 => Err(Error::Unauthorized),
        status => Err(Error::Lichess {
            status,
            message: error_message(&text(response)?),
        }),
    }
}

/// A short answer that only says whether it worked.
fn done(response: HttpResponse) -> Result<(), Error> {
    match response.status {
        200..=299 => Ok(()),
        401 => Err(Error::Unauthorized),
        status => Err(Error::Lichess {
            status,
            message: error_message(&text(response)?),
        }),
    }
}

/// The account's events: games starting and finishing (the running ones first).
pub fn stream_events(http: &dyn Http, token: &str) -> Result<Stream, Error> {
    stream(request(http, token, Method::Get, "/api/stream/event", "")?)
}

/// A game's states, from the full game first; it ends with the game.
pub fn stream_game(http: &dyn Http, token: &str, game: &str) -> Result<Stream, Error> {
    let path = format!("/api/board/game/stream/{game}");
    stream(request(http, token, Method::Get, &path, "")?)
}

/// Seeks a random opponent: the seek lasts while the stream is open, and the server closes it
/// once paired (the game then starts on the event stream).
pub fn seek(http: &dyn Http, token: &str, seek: Seek) -> Result<Stream, Error> {
    let body = form(&[
        ("rated", if seek.rated { "true" } else { "false" }),
        ("time", &seek.minutes.to_string()),
        ("increment", &seek.increment.to_string()),
        ("variant", "standard"),
    ]);
    stream(request(
        http,
        token,
        Method::Post,
        "/api/board/seek",
        &body,
    )?)
}

/// Starts a game against the Lichess AI; its id.
pub fn challenge_ai(http: &dyn Http, token: &str, challenge: AiChallenge) -> Result<String, Error> {
    #[derive(Deserialize)]
    struct Created {
        id: String,
    }
    let body = form(&[
        ("level", &challenge.level.to_string()),
        ("clock.limit", &(challenge.minutes * 60).to_string()),
        ("clock.increment", &challenge.increment.to_string()),
        ("color", challenge.color),
        ("variant", "standard"),
    ]);
    let created: Created = json(request(
        http,
        token,
        Method::Post,
        "/api/challenge/ai",
        &body,
    )?)?;
    Ok(created.id)
}

/// Plays a move (UCI, castling as the king's two-square move).
pub fn play(http: &dyn Http, token: &str, game: &str, uci: &str) -> Result<(), Error> {
    let path = format!("/api/board/game/{game}/move/{uci}");
    done(request(http, token, Method::Post, &path, "")?)
}

pub fn resign(http: &dyn Http, token: &str, game: &str) -> Result<(), Error> {
    let path = format!("/api/board/game/{game}/resign");
    done(request(http, token, Method::Post, &path, "")?)
}

/// Aborts a game that has not really started (before both sides moved).
pub fn abort(http: &dyn Http, token: &str, game: &str) -> Result<(), Error> {
    let path = format!("/api/board/game/{game}/abort");
    done(request(http, token, Method::Post, &path, "")?)
}

/// Offers or accepts a draw (`accept`), or declines the opponent's offer.
pub fn draw(http: &dyn Http, token: &str, game: &str, accept: bool) -> Result<(), Error> {
    let answer = if accept { "yes" } else { "no" };
    let path = format!("/api/board/game/{game}/draw/{answer}");
    done(request(http, token, Method::Post, &path, "")?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::FakeHttp;

    /// From Lichess's API documentation.
    const GAME_FULL: &str = r#"{"id":"umaa1cYl","variant":{"key":"standard","name":"Standard","short":"Std"},"speed":"blitz","perf":{"name":"Blitz"},"rated":false,"createdAt":1796185037532,"white":{"id":"kenneth","name":"Kenneth","title":null,"rating":716},"black":{"id":"salma","name":"Salma","title":null,"rating":752,"provisional":true},"initialFen":"startpos","clock":{"initial":300000,"increment":0},"type":"gameFull","state":{"type":"gameState","moves":"","wtime":300000,"btime":300000,"winc":0,"binc":0,"status":"started"}}"#;
    const GAME_START: &str = r#"{"type":"gameStart","game":{"fullId":"iCy8DD3KxNmI","gameId":"iCy8DD3K","fen":"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1","color":"white","lastMove":"","source":"friend","status":{"id":20,"name":"started"},"variant":{"key":"standard","name":"Standard"},"speed":"blitz","perf":"blitz","rated":true,"hasMoved":false,"opponent":{"id":"aaron","username":"Aaron","rating":889},"isMyTurn":true,"secondsLeft":300,"rating":775,"compat":{"bot":false,"board":true},"id":"iCy8DD3K"}}"#;

    #[test]
    fn reads_the_documented_messages() {
        let GameMessage::GameFull(full) = serde_json::from_str(GAME_FULL).expect("gameFull") else {
            panic!("gameFull")
        };
        assert_eq!(full.white.name.as_deref(), Some("Kenneth"));
        assert_eq!(full.black.rating, Some(752));
        assert_eq!(
            full.clock,
            Some(ClockSetting {
                initial: 300_000,
                increment: 0
            })
        );
        assert!(full.state.ongoing() && full.state.moves().count() == 0);

        let state: GameMessage = serde_json::from_str(
            r#"{"type":"gameState","moves":"e2e4 e7e5","wtime":299000,"btime":300000,"winc":0,"binc":0,"status":"resign","winner":"black","bdraw":true}"#,
        )
        .expect("gameState");
        let GameMessage::GameState(state) = state else {
            panic!("gameState")
        };
        assert_eq!(state.moves().collect::<Vec<_>>(), ["e2e4", "e7e5"]);
        assert!(!state.ongoing() && state.bdraw && !state.wdraw);
        assert_eq!(state.winner.as_deref(), Some("black"));

        let gone: GameMessage =
            serde_json::from_str(r#"{"type":"opponentGone","gone":true,"claimWinInSeconds":50}"#)
                .expect("opponentGone");
        assert_eq!(
            gone,
            GameMessage::OpponentGone {
                gone: true,
                claim_win_in_seconds: Some(50)
            }
        );
        let chat: GameMessage = serde_json::from_str(
            r#"{"type":"chatLine","room":"player","username":"x","text":"hi"}"#,
        )
        .expect("chat");
        assert_eq!(chat, GameMessage::Other);

        let Event::GameStart { game } = serde_json::from_str(GAME_START).expect("gameStart") else {
            panic!("gameStart")
        };
        assert_eq!(game.game_id, "iCy8DD3K");
        assert_eq!(game.color.as_deref(), Some("white"));
        assert!(game.playable());
        let ai: GameMessage = serde_json::from_str(&GAME_FULL.replace(
            r#"{"id":"salma","name":"Salma","title":null,"rating":752,"provisional":true}"#,
            r#"{"aiLevel":3}"#,
        ))
        .expect("AI game");
        let GameMessage::GameFull(ai) = ai else {
            panic!("gameFull")
        };
        assert_eq!(ai.black.ai_level, Some(3));
        let challenge: Event =
            serde_json::from_str(r#"{"type":"challenge","challenge":{"id":"x"}}"#).expect("other");
        assert_eq!(challenge, Event::Other);
    }

    #[test]
    fn sends_requests_the_api_expects() {
        let http = FakeHttp::new(&[
            (
                "Post https://lichess.org/api/challenge/ai",
                201,
                r#"{"id":"abcdefgh","rated":false}"#,
            ),
            (
                "Post https://lichess.org/api/board/game/abcdefgh/move/e2e4",
                200,
                r#"{"ok":true}"#,
            ),
            (
                "Post https://lichess.org/api/board/game/abcdefgh/draw/yes",
                200,
                r#"{"ok":true}"#,
            ),
            (
                "Post https://lichess.org/api/board/game/abcdefgh/resign",
                400,
                r#"{"error":"Not your turn, or game already over"}"#,
            ),
            ("Post https://lichess.org/api/board/seek", 200, "\n\n"),
            (
                "Get https://lichess.org/api/stream/event",
                200,
                &format!("\n{GAME_START}\n"),
            ),
        ]);
        let ai = AiChallenge {
            level: 2,
            minutes: 10,
            increment: 5,
            color: "random",
        };
        assert_eq!(challenge_ai(&http, "tok", ai).expect("game"), "abcdefgh");
        play(&http, "tok", "abcdefgh", "e2e4").expect("move");
        draw(&http, "tok", "abcdefgh", true).expect("draw");
        assert!(matches!(
            resign(&http, "tok", "abcdefgh"),
            Err(Error::Lichess { status: 400, message }) if message.starts_with("Not your turn")
        ));
        let mut seeking = seek(
            &http,
            "tok",
            Seek {
                minutes: 15,
                increment: 10,
                rated: false,
            },
        )
        .expect("seek");
        assert_eq!(seeking.next_line().expect("line").as_deref(), Some(""));
        let mut events = stream_events(&http, "tok").expect("events");
        assert_eq!(events.next_line().expect("line").as_deref(), Some(""));
        let line = events.next_line().expect("line").expect("event");
        assert!(matches!(
            serde_json::from_str(&line),
            Ok(Event::GameStart { .. })
        ));
        assert_eq!(events.next_line().expect("end"), None);

        let asked = http.asked.lock().expect("lock");
        let body = |url: &str| {
            asked
                .iter()
                .find(|(_, u, _, _)| u.ends_with(url))
                .map(|(_, _, _, b)| b.clone())
                .expect("asked")
        };
        assert_eq!(
            body("/api/challenge/ai"),
            "level=2&clock.limit=600&clock.increment=5&color=random&variant=standard"
        );
        assert_eq!(
            body("/api/board/seek"),
            "rated=false&time=15&increment=10&variant=standard"
        );
    }
}
