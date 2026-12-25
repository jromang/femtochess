//! A stand-in for Lichess: an account signed in, and a game against its AI, which the player
//! starts and nobody plays.

use std::io::{Cursor, Read};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use femtochess_app::NewsFrom;
use femtochess_lichess::HOST;
use femtochess_platform::{Http, HttpRequest, HttpResponse};
use femtochess_ui_model::{Account, Command};

use super::{Device, HANG, locked};

const ACCOUNT: &str = r#"{"id":"me","username":"Me"}"#;
const GAME: &str = concat!(
    r#"{"type":"gameFull","id":"g1","rated":false,"speed":"blitz","#,
    r#""white":{"id":"me","name":"Me","rating":1400},"black":{"aiLevel":3},"#,
    r#""initialFen":"startpos","clock":{"initial":300000,"increment":0},"#,
    r#""state":{"type":"gameState","moves":"","wtime":300000,"btime":300000,"#,
    r#""winc":0,"binc":0,"status":"started"}}"#,
    "\n"
);

/// Lichess, whose streams stay open until it is dropped.
#[derive(Clone, Debug, Default)]
pub(crate) struct Lichess(Arc<Mutex<Vec<Sender<()>>>>);

impl Http for Lichess {
    fn send(&self, request: &HttpRequest<'_>) -> std::io::Result<HttpResponse> {
        let path = request.url.strip_prefix(HOST).unwrap_or(request.url);
        let whole = |text: &'static str| Box::new(Cursor::new(text)) as Box<dyn Read + Send>;
        let open = |first: &'static str| {
            let (stay, closed) = mpsc::channel();
            locked(&self.0).push(stay);
            Box::new(Cursor::new(first).chain(Open(closed))) as Box<dyn Read + Send>
        };
        let (status, body) = match path {
            "/api/account" => (200, whole(ACCOUNT)),
            "/api/challenge/ai" => (201, whole(r#"{"id":"g1"}"#)),
            "/api/stream/event" => (200, open("")),
            "/api/board/game/stream/g1" => (200, open(GAME)),
            _ => (404, whole("")),
        };
        Ok(HttpResponse {
            status,
            headers: Vec::new(),
            body,
        })
    }
}

/// A stream on which nothing comes any more, until it is closed.
struct Open(Receiver<()>);

impl Read for Open {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        self.0.recv().expect_err("nothing is ever sent");
        Ok(0)
    }
}

impl Device {
    /// Starts a game against Lichess's AI, the player White, once signed in.
    pub(crate) fn play_online(&mut self) {
        while !matches!(self.ui().lichess(), Account::SignedIn { .. }) {
            assert!(self.wait_for(NewsFrom::Lichess, HANG), "no sign-in");
        }
        for command in [Command::OpenLichess, Command::OpenAi, Command::StartAi] {
            self.touch(command);
        }
        while !self.session().remote() {
            assert!(self.wait_for(NewsFrom::Lichess, HANG), "no game");
        }
    }
}
