//! A stand-in for Lichess: an account signed in, and a game against its AI, which answers 1. e4
//! with 1... e5 and lets the player resign.

use std::io::{Cursor, Read};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use femtochess_app::NewsFrom;
use femtochess_lichess::{HOST, TOKEN_KEY};
use femtochess_platform::{Http, HttpRequest, HttpResponse, Secrets};
use femtochess_ui_model::{Account, Command};

use super::{Device, HANG, Setup, Silent, locked, network_of};

const ACCOUNT: &str = r#"{"id":"me","username":"Me","perfs":{"rapid":{"games":40,"rating":1720}}}"#;
const GAME: &str = concat!(
    r#"{"type":"gameFull","id":"g1","rated":false,"speed":"blitz","#,
    r#""white":{"id":"me","name":"Me","rating":1400},"black":{"aiLevel":3},"#,
    r#""initialFen":"startpos","clock":{"initial":300000,"increment":0},"#,
    r#""state":{"type":"gameState","moves":"","wtime":300000,"btime":300000,"#,
    r#""winc":0,"binc":0,"status":"started"}}"#,
);
const ANSWERED: &str = concat!(
    r#"{"type":"gameState","moves":"e2e4 e7e5","wtime":290000,"btime":295000,"#,
    r#""winc":0,"binc":0,"status":"started"}"#,
);
const RESIGNED: &str = concat!(
    r#"{"type":"gameState","moves":"e2e4 e7e5","wtime":280000,"btime":295000,"#,
    r#""winc":0,"binc":0,"status":"resign","winner":"black"}"#,
);

/// Lichess, whose streams stay open until it is dropped.
#[derive(Clone, Debug, Default)]
pub(crate) struct Lichess(Arc<Mutex<Streams>>);

#[derive(Debug, Default)]
struct Streams {
    scores: Vec<String>,
    tournaments: usize,
    imports: usize,
    game: Option<Sender<&'static str>>,
    others: Vec<Sender<&'static str>>,
}

impl Lichess {
    pub(crate) fn signed_in(&self, mut setup: Setup<'_>) -> Device {
        setup.capabilities.wifi = true;
        setup
            .secrets
            .set(TOKEN_KEY, "token")
            .expect("the fake accepts a token");
        setup.network = Some(network_of(Silent, self.clone()));
        let mut device = setup.play();
        device.until_lichess(|device| matches!(device.ui().lichess(), Account::SignedIn { .. }));
        device
    }

    pub(crate) fn scores(&self) -> Vec<String> {
        locked(&self.0).scores.clone()
    }

    pub(crate) fn tournaments(&self) -> usize {
        locked(&self.0).tournaments
    }

    pub(crate) fn imports(&self) -> usize {
        locked(&self.0).imports
    }
}

impl Streams {
    /// A line on the game's stream.
    fn tell(&self, line: &'static str) {
        let game = self.game.as_ref().expect("the game's stream is open");
        game.send(line).expect("the device follows the game");
    }
}

impl Http for Lichess {
    fn send(&self, request: &HttpRequest<'_>) -> std::io::Result<HttpResponse> {
        let path = request.url.strip_prefix(HOST).unwrap_or(request.url);
        let mut streams = locked(&self.0);
        let whole = |text: &'static str| Box::new(Cursor::new(text)) as Box<dyn Read + Send>;
        let done = || whole(r#"{"ok":true}"#);
        let (status, body) = match path {
            "/broadcast/new" => {
                streams.tournaments += 1;
                (200, whole(r#"{"tour":{"id":"a1b2c3d4"}}"#))
            }
            "/broadcast/a1b2c3d4/new" => (
                200,
                whole(
                    r#"{"tour":{"id":"a1b2c3d4"},"round":{"id":"abcdefgh","url":"https://lichess.org/broadcast/open/first/abcdefgh"}}"#,
                ),
            ),
            "/api/broadcast/round/abcdefgh/push" => {
                streams.scores.push(
                    std::str::from_utf8(request.body)
                        .expect("PGN should be UTF-8")
                        .into(),
                );
                (200, whole(r#"{"games":[{"moves":1}]}"#))
            }
            "/api/import" => {
                streams.imports += 1;
                (200, whole(r#"{"id":"aBCd12Ef"}"#))
            }
            "/api/account" => (200, whole(ACCOUNT)),
            "/api/challenge/ai" => (201, whole(r#"{"id":"g1"}"#)),
            "/api/stream/event" => {
                let (stay, lines) = mpsc::channel();
                streams.others.push(stay);
                (200, Box::new(Lines::from(lines)) as Box<dyn Read + Send>)
            }
            "/api/board/game/stream/g1" => {
                let (game, lines) = mpsc::channel();
                streams.game = Some(game);
                streams.tell(GAME);
                (200, Box::new(Lines::from(lines)) as Box<dyn Read + Send>)
            }
            "/api/board/game/g1/move/e2e4" => {
                streams.tell(ANSWERED);
                (200, done())
            }
            "/api/board/game/g1/resign" => {
                streams.tell(RESIGNED);
                (200, done())
            }
            _ => (404, whole("")),
        };
        Ok(HttpResponse {
            status,
            headers: Vec::new(),
            body,
        })
    }
}

/// A stream: the lines it is told, until it is closed.
struct Lines {
    told: Receiver<&'static str>,
    line: Cursor<Vec<u8>>,
}

impl From<Receiver<&'static str>> for Lines {
    fn from(told: Receiver<&'static str>) -> Lines {
        Lines {
            told,
            line: Cursor::default(),
        }
    }
}

impl Read for Lines {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let read = self.line.read(out)?;
        if read > 0 {
            return Ok(read);
        }
        // Closed: its end.
        let Ok(line) = self.told.recv() else {
            return Ok(0);
        };
        self.line = Cursor::new(format!("{line}\n").into_bytes());
        self.line.read(out)
    }
}

impl Device {
    /// Starts a game against Lichess's AI, the player White, once signed in.
    pub(crate) fn play_online(&mut self) {
        self.until_lichess(|device| matches!(device.ui().lichess(), Account::SignedIn { .. }));
        for command in [Command::OpenLichess, Command::OpenAi, Command::StartAi] {
            self.touch(command);
        }
        self.until_lichess(|device| device.session().remote());
    }

    /// Follows Lichess's news until `done`.
    #[track_caller]
    pub(crate) fn until_lichess(&mut self, done: impl Fn(&Device) -> bool) {
        while !done(self) {
            assert!(self.wait_for(NewsFrom::Lichess, HANG), "no news of Lichess");
        }
    }
}
