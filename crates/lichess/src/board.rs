//! The Board API: games played on a physical board.
//!
//! Lichess streams events and game states as NDJSON (one JSON object per line, empty lines to
//! keep the connection alive); moves and actions are short POST requests.

use std::time::Duration;

use serde::Deserialize;

use crate::client::{Call, Client, Stream};
use crate::{Error, form};

/// How long a stream may stay silent: Lichess sends an empty line every 7 s on the event and
/// game streams, so 20 s of silence means the connection is gone.
pub const IDLE: Duration = Duration::from_secs(20);

/// A seek's keep-alives are not documented: a longer patience.
pub const SEEK_IDLE: Duration = Duration::from_secs(60);

/// A side of the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    White,
    Black,
}

/// The colour a challenger asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColorWish {
    White,
    Black,
    #[default]
    Random,
}

impl ColorWish {
    /// Its name in Lichess's API.
    fn name(self) -> &'static str {
        match self {
            ColorWish::White => "white",
            ColorWish::Black => "black",
            ColorWish::Random => "random",
        }
    }
}

/// How fast a game is, by Lichess's names.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Speed {
    UltraBullet,
    Bullet,
    Blitz,
    Rapid,
    Classical,
    Correspondence,
    /// Anything newer.
    #[serde(untagged)]
    Other(String),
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
    Challenge {
        challenge: Challenge,
    },
    ChallengeCanceled {
        challenge: Challenge,
    },
    ChallengeDeclined {
        challenge: Challenge,
    },
    /// Anything newer.
    #[serde(other)]
    Other,
}

/// A challenge, sent or received.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Challenge {
    pub id: String,
    pub challenger: ChallengeUser,
    #[serde(default)]
    pub dest_user: Option<ChallengeUser>,
    #[serde(default)]
    pub variant: Option<Variant>,
    #[serde(default)]
    pub rated: bool,
    #[serde(default)]
    pub speed: Option<Speed>,
    pub time_control: ChallengeClock,
    /// The challenger's colour.
    #[serde(default)]
    pub color: ColorWish,
    #[serde(default)]
    pub initial_fen: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ChallengeUser {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub rating: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Variant {
    pub key: String,
}

/// Seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ChallengeClock {
    Clock {
        limit: u64,
        increment: u64,
    },
    /// Correspondence or unlimited.
    #[serde(other)]
    Other,
}

impl Challenge {
    /// A challenge the board can play for account `me`: sent to it, standard chess from the
    /// start position, with a clock.
    pub fn playable_by(&self, me: &str) -> bool {
        let to_me = self
            .dest_user
            .as_ref()
            .is_some_and(|u| u.id.eq_ignore_ascii_case(me));
        let standard = self.variant.as_ref().is_none_or(|v| v.key == "standard");
        let from_start = self.initial_fen.as_deref().is_none_or(|f| {
            f == "startpos" || f.starts_with("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w")
        });
        to_me && standard && from_start && matches!(self.time_control, ChallengeClock::Clock { .. })
    }
}

/// A game as the event stream describes it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    pub game_id: String,
    /// The side the account plays.
    #[serde(default)]
    pub color: Option<Side>,
    #[serde(default)]
    pub speed: Option<Speed>,
    #[serde(default)]
    pub rated: bool,
    #[serde(default)]
    pub compat: Option<Compat>,
}

impl GameInfo {
    /// A game the board can play now: the Board API allows it, and it is not by
    /// correspondence.
    pub fn playable(&self) -> bool {
        self.compat.as_ref().is_some_and(|c| c.board) && self.speed != Some(Speed::Correspondence)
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
    pub speed: Option<Speed>,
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

/// Where a game stands, by Lichess's names.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GameStatus {
    Created,
    Started,
    Aborted,
    Mate,
    Resign,
    Stalemate,
    /// A side left the game.
    Timeout,
    Draw,
    /// A side's clock ran out.
    #[serde(rename = "outoftime")]
    OutOfTime,
    Cheat,
    NoStart,
    UnknownFinish,
    InsufficientMaterialClaim,
    VariantEnd,
    /// Anything newer: an end, as only the first two are not.
    #[serde(untagged)]
    Other(String),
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
    pub status: GameStatus,
    #[serde(default)]
    pub winner: Option<Side>,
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
        matches!(self.status, GameStatus::Created | GameStatus::Started)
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
    /// The player's.
    pub color: ColorWish,
}

/// The account's events: games starting and finishing (the running ones first).
pub fn stream_events(client: &Client, token: &str) -> Result<Stream, Error> {
    client.open(Call::get(token, "/api/stream/event"), IDLE)
}

/// A game's states, from the full game first; it ends with the game.
pub fn stream_game(client: &Client, token: &str, game: &str) -> Result<Stream, Error> {
    let path = format!("/api/board/game/stream/{game}");
    client.open(Call::get(token, &path), IDLE)
}

/// Seeks a random opponent: the seek lasts while the stream is open, and the server closes it
/// once paired (the game then starts on the event stream).
pub fn seek(client: &Client, token: &str, seek: Seek) -> Result<Stream, Error> {
    let body = form(&[
        ("rated", if seek.rated { "true" } else { "false" }),
        ("time", &seek.minutes.to_string()),
        ("increment", &seek.increment.to_string()),
        ("variant", "standard"),
    ]);
    client.open(Call::post(token, "/api/board/seek", &body), SEEK_IDLE)
}

/// Starts a game against the Lichess AI; its id.
pub fn challenge_ai(client: &Client, token: &str, challenge: AiChallenge) -> Result<String, Error> {
    #[derive(Deserialize)]
    struct Created {
        id: String,
    }
    let body = form(&[
        ("level", &challenge.level.to_string()),
        ("clock.limit", &(challenge.minutes * 60).to_string()),
        ("clock.increment", &challenge.increment.to_string()),
        ("color", challenge.color.name()),
        ("variant", "standard"),
    ]);
    let created: Created = client.ask_json(Call::post(token, "/api/challenge/ai", &body))?;
    Ok(created.id)
}

/// A short request whose answer only says whether it worked.
fn act(client: &Client, token: &str, path: &str, form: &str) -> Result<(), Error> {
    client.ask(Call::post(token, path, form)).map(drop)
}

/// Plays a move (UCI, castling as the king's two-square move).
pub fn play(client: &Client, token: &str, game: &str, uci: &str) -> Result<(), Error> {
    let path = format!("/api/board/game/{game}/move/{uci}");
    act(client, token, &path, "")
}

pub fn resign(client: &Client, token: &str, game: &str) -> Result<(), Error> {
    act(client, token, &format!("/api/board/game/{game}/resign"), "")
}

/// Aborts a game that has not really started (before both sides moved).
pub fn abort(client: &Client, token: &str, game: &str) -> Result<(), Error> {
    act(client, token, &format!("/api/board/game/{game}/abort"), "")
}

/// Claims the win when the opponent has been gone long enough.
pub fn claim_victory(client: &Client, token: &str, game: &str) -> Result<(), Error> {
    let path = format!("/api/board/game/{game}/claim-victory");
    act(client, token, &path, "")
}

/// Accepts a challenge: the game then starts on the event stream.
pub fn accept_challenge(client: &Client, token: &str, challenge: &str) -> Result<(), Error> {
    act(
        client,
        token,
        &format!("/api/challenge/{challenge}/accept"),
        "",
    )
}

/// Declines a challenge ("not now").
pub fn decline_challenge(client: &Client, token: &str, challenge: &str) -> Result<(), Error> {
    let path = format!("/api/challenge/{challenge}/decline");
    act(client, token, &path, "reason=later")
}

/// Offers or accepts a draw (`accept`), or declines the opponent's offer.
pub fn draw(client: &Client, token: &str, game: &str, accept: bool) -> Result<(), Error> {
    let answer = if accept { "yes" } else { "no" };
    let path = format!("/api/board/game/{game}/draw/{answer}");
    act(client, token, &path, "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeLichess;

    /// From Lichess's API documentation.
    const GAME_FULL: &str = r#"{"id":"umaa1cYl","variant":{"key":"standard","name":"Standard","short":"Std"},"speed":"blitz","perf":{"name":"Blitz"},"rated":false,"createdAt":1796185037532,"white":{"id":"kenneth","name":"Kenneth","title":null,"rating":716},"black":{"id":"salma","name":"Salma","title":null,"rating":752,"provisional":true},"initialFen":"startpos","clock":{"initial":300000,"increment":0},"type":"gameFull","state":{"type":"gameState","moves":"","wtime":300000,"btime":300000,"winc":0,"binc":0,"status":"started"}}"#;
    const GAME_START: &str = r#"{"type":"gameStart","game":{"fullId":"iCy8DD3KxNmI","gameId":"iCy8DD3K","fen":"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1","color":"white","lastMove":"","source":"friend","status":{"id":20,"name":"started"},"variant":{"key":"standard","name":"Standard"},"speed":"blitz","perf":"blitz","rated":true,"hasMoved":false,"opponent":{"id":"aaron","username":"Aaron","rating":889},"isMyTurn":true,"secondsLeft":300,"rating":775,"compat":{"bot":false,"board":true},"id":"iCy8DD3K"}}"#;

    /// Lichess's documented example, with a clock.
    const CHALLENGE: &str = r#"{"type":"challenge","challenge":{"id":"cMB4MrbB","url":"https://lichess.org/game/cMB4MrbB","status":"created","challenger":{"name":"Adriana","flair":"symbols.input-symbols","id":"adriana","rating":737},"destUser":{"name":"Gabriela","id":"gabriela","rating":1532,"online":true},"variant":{"key":"standard","name":"Standard","short":"Std"},"rated":false,"speed":"rapid","timeControl":{"type":"clock","limit":600,"increment":5,"show":"10+5"},"color":"random","finalColor":"white","perf":{"icon":"","name":"Rapid"}},"compat":{"bot":false,"board":true}}"#;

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
        assert_eq!(state.winner, Some(Side::Black));
        assert_eq!(state.status, GameStatus::Resign);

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
        assert_eq!(game.color, Some(Side::White));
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
        let Event::Challenge { challenge } = serde_json::from_str(CHALLENGE).expect("challenge")
        else {
            panic!("challenge")
        };
        assert_eq!(challenge.challenger.name, "Adriana");
        assert_eq!(
            challenge.time_control,
            ChallengeClock::Clock {
                limit: 600,
                increment: 5
            }
        );
        assert!(challenge.playable_by("gabriela") && challenge.playable_by("Gabriela"));
        assert!(!challenge.playable_by("adriana"), "sent, not received");
        let unlimited = CHALLENGE.replace(
            r#"{"type":"clock","limit":600,"increment":5,"show":"10+5"}"#,
            r#"{"type":"unlimited"}"#,
        );
        let Event::Challenge { challenge } = serde_json::from_str(&unlimited).expect("challenge")
        else {
            panic!("challenge")
        };
        assert!(!challenge.playable_by("gabriela"));
        let newer: Event = serde_json::from_str(r#"{"type":"somethingNew"}"#).expect("other");
        assert_eq!(newer, Event::Other);
    }

    #[test]
    fn sends_requests_the_api_expects() {
        let lichess = FakeLichess::new(&[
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
            color: ColorWish::Random,
        };
        let http = lichess.client();
        assert_eq!(challenge_ai(&http, "tok", ai).expect("game"), "abcdefgh");
        play(&http, "tok", "abcdefgh", "e2e4").expect("move");
        draw(&http, "tok", "abcdefgh", true).expect("draw");
        assert!(matches!(
            resign(&http, "tok", "abcdefgh"),
            Err(Error::Refused { status: 400, message }) if message.starts_with("Not your turn")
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

        let asked = lichess.asked();
        let body = |url: &str| {
            asked
                .iter()
                .find(|a| a.url.ends_with(url))
                .map(|a| a.body.clone())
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

    /// Every status of Lichess's documentation, and one it may add: the message is still read.
    #[test]
    fn a_status_unknown_here_is_an_end() {
        let state = |status: &str| -> GameState {
            serde_json::from_str(&format!(
                r#"{{"moves":"","wtime":1,"btime":1,"status":"{status}"}}"#
            ))
            .expect("a state")
        };
        assert_eq!(state("outoftime").status, GameStatus::OutOfTime);
        assert_eq!(state("noStart").status, GameStatus::NoStart);
        assert_eq!(
            state("insufficientMaterialClaim").status,
            GameStatus::InsufficientMaterialClaim
        );
        let newer = state("abducted");
        assert_eq!(newer.status, GameStatus::Other("abducted".into()));
        assert!(!newer.ongoing());
        assert!(state("created").ongoing());
    }
}
