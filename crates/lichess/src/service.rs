//! Lichess for the board, off the screen's thread: one thread signs in, keeps the token and
//! sends the requests; each stream (the account's events, the game, a seek) has its own thread.
//! The screen sends [`Request`]s and polls [`Event`]s, and never waits on the network.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use femtochess_platform::{Http, Secrets};

use crate::board::{self, AiChallenge, GameMessage, Seek};
use crate::signin::{self, SignIn};
use crate::{Error, TOKEN_KEY};

/// What the screen asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    SignIn,
    CancelSignIn,
    SignOut,
    /// Keep the account's event stream open (the lobby is on screen), or let it close.
    Listen(bool),
    Seek(Seek),
    CancelSeek,
    ChallengeAi(AiChallenge),
    /// A move of the followed game, in UCI.
    Play {
        game: String,
        uci: String,
    },
    Resign(String),
    Abort(String),
    /// Offer or accept a draw (`accept`), or decline the opponent's offer.
    Draw {
        game: String,
        accept: bool,
    },
}

/// Why something failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The player refused on Lichess's page.
    Denied,
    /// The board is on no network.
    NoNetwork,
    /// Lichess could not be reached.
    Unreachable,
    /// Lichess refused, and why (in English, from Lichess).
    Refused(String),
}

impl From<Error> for Failure {
    fn from(e: Error) -> Failure {
        match e {
            Error::Io(_) => Failure::Unreachable,
            Error::Denied => Failure::Denied,
            Error::Unauthorized => Failure::Refused("the sign-in is no longer valid".into()),
            Error::Lichess { message, .. } => Failure::Refused(message),
        }
    }
}

/// Where the board stands with the account.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Account {
    /// Checking a saved sign-in.
    #[default]
    Checking,
    SignedOut,
    /// A sign-in is open: what the QR code holds, and the page's address.
    Waiting {
        qr_text: String,
        address: String,
    },
    SignedIn {
        user: String,
    },
    Failed(Failure),
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Account(Account),
    /// A seek is open, or no longer.
    Seeking(bool),
    /// A message of the game the board follows (one at a time).
    Game {
        id: String,
        message: GameMessage,
    },
    /// That game's stream closed: the game is over, or the connection dropped.
    GameClosed {
        id: String,
    },
    /// A request failed.
    Problem(Failure),
}

/// The screen's side.
#[derive(Debug)]
pub struct Service {
    inbox: Sender<Input>,
    events: Receiver<Event>,
}

impl Service {
    /// Starts the thread; it first checks a saved sign-in. `port`: where the sign-in page
    /// listens.
    pub fn start(http: Arc<dyn Http>, secrets: Box<dyn Secrets>, port: u16) -> Service {
        let (inbox, input) = mpsc::channel();
        let (out, events) = mpsc::channel();
        let worker = Worker {
            http,
            secrets,
            port,
            out,
            inbox: inbox.clone(),
            token: None,
            sign_in: None,
            listening: None,
            seeking: None,
            game: None,
            refuse_until: None,
        };
        if let Err(e) = std::thread::Builder::new()
            .name("lichess".into())
            .spawn(move || worker.run(input))
        {
            eprintln!("Lichess: no thread: {e}");
        }
        Service { inbox, events }
    }

    pub fn send(&self, request: Request) {
        let _ = self.inbox.send(Input::Request(request));
    }

    /// The next event, if any; never blocks.
    pub fn poll(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

/// The worker's inbox: the screen's requests, and news from the stream threads.
enum Input {
    Request(Request),
    Event(board::Event),
    EventsEnded(Arc<AtomicBool>),
    SeekEnded(Arc<AtomicBool>),
    GameEnded(String),
}

/// How long after a cancelled seek a game that starts anyway is aborted: the seek lasts until
/// its stream notices the cancel, at its next keep-alive.
const CANCELLED_SEEK: Duration = Duration::from_secs(20);

struct Worker {
    http: Arc<dyn Http>,
    secrets: Box<dyn Secrets>,
    port: u16,
    out: Sender<Event>,
    inbox: Sender<Input>,
    token: Option<String>,
    sign_in: Option<SignIn>,
    /// The stop flag of the event stream, while it runs.
    listening: Option<Arc<AtomicBool>>,
    seeking: Option<Arc<AtomicBool>>,
    /// The followed game and its stream's stop flag.
    game: Option<(String, Arc<AtomicBool>)>,
    /// A seek was cancelled: games starting before then are aborted.
    refuse_until: Option<Instant>,
}

impl Worker {
    fn say(&self, event: Event) {
        let _ = self.out.send(event);
    }

    fn run(mut self, input: Receiver<Input>) {
        if !self.check_saved() {
            self.say(Event::Account(Account::SignedOut));
        }
        loop {
            // While a sign-in is open, the phone's browser is served between inputs.
            let next = if self.sign_in.is_some() {
                match input.try_recv() {
                    Ok(i) => Some(i),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => break,
                }
            } else {
                match input.recv() {
                    Ok(i) => Some(i),
                    Err(_) => break,
                }
            };
            match next {
                Some(Input::Request(r)) => self.handle(r),
                Some(Input::Event(e)) => self.on_event(e),
                Some(Input::EventsEnded(flag)) => {
                    if self
                        .listening
                        .as_ref()
                        .is_some_and(|f| Arc::ptr_eq(f, &flag))
                    {
                        self.listening = None;
                    }
                }
                Some(Input::SeekEnded(flag)) => {
                    if self.seeking.as_ref().is_some_and(|f| Arc::ptr_eq(f, &flag)) {
                        self.seeking = None;
                        self.say(Event::Seeking(false));
                    }
                }
                Some(Input::GameEnded(id)) => {
                    if self.game.as_ref().is_some_and(|(g, _)| *g == id) {
                        self.game = None;
                    }
                    self.say(Event::GameClosed { id });
                }
                None => {}
            }
            self.serve_sign_in();
        }
        self.stop_all();
    }

    /// Checks the saved token with Lichess; `true` if it says where things stand (signed in,
    /// or unknown), `false` if there is no valid token.
    fn check_saved(&mut self) -> bool {
        let Some(token) = self.secrets.get(TOKEN_KEY) else {
            return false;
        };
        self.say(Event::Account(Account::Checking));
        match crate::account(self.http.as_ref(), &token) {
            Ok(account) => {
                self.token = Some(token);
                self.say(Event::Account(Account::SignedIn {
                    user: account.username,
                }));
                true
            }
            Err(Error::Unauthorized) => {
                eprintln!("Lichess: the saved sign-in is no longer valid");
                self.forget_token();
                false
            }
            Err(e) => {
                eprintln!("Lichess: {e}");
                // Kept: the network may come back.
                self.token = Some(token);
                self.say(Event::Account(Account::Failed(Failure::Unreachable)));
                true
            }
        }
    }

    fn forget_token(&mut self) {
        self.token = None;
        if let Err(e) = self.secrets.remove(TOKEN_KEY) {
            eprintln!("Lichess: could not forget the token: {e}");
        }
    }

    /// A request failed: says why; a refused token signs out.
    fn failed(&mut self, e: Error) {
        eprintln!("Lichess: {e}");
        if let Error::Unauthorized = e {
            self.stop_all();
            self.forget_token();
            self.say(Event::Account(Account::SignedOut));
        } else {
            self.say(Event::Problem(e.into()));
        }
    }

    fn handle(&mut self, request: Request) {
        match request {
            Request::SignIn => self.start_sign_in(),
            Request::CancelSignIn => {
                if self.sign_in.take().is_some() {
                    self.say(Event::Account(Account::SignedOut));
                }
            }
            Request::SignOut => {
                self.stop_all();
                if let Some(token) = self.token.clone() {
                    if let Err(e) = crate::revoke(self.http.as_ref(), &token) {
                        eprintln!("Lichess: could not revoke the token: {e}");
                    }
                    self.forget_token();
                }
                eprintln!("Lichess: signed out");
                self.say(Event::Account(Account::SignedOut));
            }
            Request::Listen(true) => self.listen(),
            Request::Listen(false) => {
                if self.game.is_none()
                    && self.seeking.is_none()
                    && let Some(flag) = self.listening.take()
                {
                    flag.store(true, Ordering::Relaxed);
                }
            }
            Request::Seek(seek) => self.seek(seek),
            Request::CancelSeek => {
                if let Some(flag) = self.seeking.take() {
                    flag.store(true, Ordering::Relaxed);
                    self.refuse_until = Some(Instant::now() + CANCELLED_SEEK);
                    self.say(Event::Seeking(false));
                }
            }
            Request::ChallengeAi(challenge) => {
                let Some(token) = self.token.clone() else {
                    return;
                };
                self.listen();
                match board::challenge_ai(self.http.as_ref(), &token, challenge) {
                    Ok(id) => self.follow(id),
                    Err(e) => self.failed(e),
                }
            }
            Request::Play { game, uci } => {
                self.act(|http, token| board::play(http, token, &game, &uci));
            }
            Request::Resign(game) => self.act(|http, token| board::resign(http, token, &game)),
            Request::Abort(game) => self.act(|http, token| board::abort(http, token, &game)),
            Request::Draw { game, accept } => {
                self.act(|http, token| board::draw(http, token, &game, accept));
            }
        }
    }

    /// A short request with the token.
    fn act(&mut self, request: impl FnOnce(&dyn Http, &str) -> Result<(), Error>) {
        let Some(token) = self.token.clone() else {
            return;
        };
        if let Err(e) = request(self.http.as_ref(), &token) {
            self.failed(e);
        }
    }

    fn start_sign_in(&mut self) {
        if self.sign_in.is_some() || self.check_saved() {
            return;
        }
        let Some(ip) = signin::local_ip() else {
            self.say(Event::Account(Account::Failed(Failure::NoNetwork)));
            return;
        };
        match SignIn::start(ip, self.port) {
            Ok(sign_in) => {
                eprintln!(
                    "Lichess: scan the code on the screen, or open {}",
                    sign_in.address()
                );
                self.say(Event::Account(Account::Waiting {
                    qr_text: sign_in.qr_text(),
                    address: sign_in.address(),
                }));
                self.sign_in = Some(sign_in);
            }
            Err(e) => self.say(Event::Account(Account::Failed(Failure::Refused(format!(
                "cannot listen on port {}: {e}",
                self.port
            ))))),
        }
    }

    /// Serves the phone's browser for a moment, and keeps the token once Lichess granted it.
    fn serve_sign_in(&mut self) {
        let Some(sign_in) = self.sign_in.as_mut() else {
            return;
        };
        let Some(result) = sign_in.serve(self.http.as_ref(), Duration::from_millis(200)) else {
            return;
        };
        self.sign_in = None;
        let account = match result {
            Ok(signed) => match self.secrets.set(TOKEN_KEY, &signed.token) {
                Ok(()) => {
                    eprintln!("Lichess: signed in as {}", signed.account.username);
                    self.token = Some(signed.token);
                    Account::SignedIn {
                        user: signed.account.username,
                    }
                }
                Err(e) => {
                    Account::Failed(Failure::Refused(format!("could not keep the sign-in: {e}")))
                }
            },
            Err(e) => {
                eprintln!("Lichess: {e}");
                Account::Failed(e.into())
            }
        };
        self.say(Event::Account(account));
    }

    /// Opens the account's event stream, if it is not open.
    fn listen(&mut self) {
        if self.listening.is_some() {
            return;
        }
        let Some(token) = self.token.clone() else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (http, inbox, flag) = (self.http.clone(), self.inbox.clone(), stop.clone());
        let spawned = std::thread::Builder::new()
            .name("lichess-events".into())
            .spawn(move || {
                match board::stream_events(http.as_ref(), &token) {
                    Ok(mut stream) => {
                        while !flag.load(Ordering::Relaxed) {
                            match stream.next_line() {
                                Ok(Some(line)) if line.is_empty() => {}
                                Ok(Some(line)) => {
                                    if let Ok(event) = serde_json::from_str(&line) {
                                        let _ = inbox.send(Input::Event(event));
                                    }
                                }
                                Ok(None) | Err(_) => break,
                            }
                        }
                    }
                    Err(e) => eprintln!("Lichess: no event stream: {e}"),
                }
                let _ = inbox.send(Input::EventsEnded(flag));
            });
        match spawned {
            Ok(_) => self.listening = Some(stop),
            Err(e) => eprintln!("Lichess: no thread: {e}"),
        }
    }

    fn seek(&mut self, seek: Seek) {
        if self.seeking.is_some() || self.game.is_some() {
            return;
        }
        let Some(token) = self.token.clone() else {
            return;
        };
        // The game starts on the event stream: it opens first.
        self.listen();
        self.refuse_until = None;
        let stop = Arc::new(AtomicBool::new(false));
        let (http, inbox, out, flag) = (
            self.http.clone(),
            self.inbox.clone(),
            self.out.clone(),
            stop.clone(),
        );
        let spawned = std::thread::Builder::new()
            .name("lichess-seek".into())
            .spawn(move || {
                match board::seek(http.as_ref(), &token, seek) {
                    // Empty lines until paired, then the server closes the stream; dropping
                    // it cancels the seek.
                    Ok(mut stream) => {
                        while !flag.load(Ordering::Relaxed) {
                            match stream.next_line() {
                                Ok(Some(_)) => {}
                                Ok(None) | Err(_) => break,
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("Lichess: seek refused: {e}");
                        let _ = out.send(Event::Problem(e.into()));
                    }
                }
                let _ = inbox.send(Input::SeekEnded(flag));
            });
        match spawned {
            Ok(_) => {
                self.seeking = Some(stop);
                self.say(Event::Seeking(true));
            }
            Err(e) => eprintln!("Lichess: no thread: {e}"),
        }
    }

    fn on_event(&mut self, event: board::Event) {
        let board::Event::GameStart { game } = event else {
            return;
        };
        if self
            .game
            .as_ref()
            .is_some_and(|(id, _)| *id == game.game_id)
            || !game.playable()
        {
            return;
        }
        if self.refuse_until.is_some_and(|t| Instant::now() < t) && self.seeking.is_none() {
            // Paired after the player cancelled the seek: not a game they want.
            eprintln!(
                "Lichess: aborting {}, paired after the seek was cancelled",
                game.game_id
            );
            let id = game.game_id;
            self.act(|http, token| board::abort(http, token, &id));
            return;
        }
        if self.game.is_none() {
            if let Some(flag) = self.seeking.take() {
                flag.store(true, Ordering::Relaxed);
                self.say(Event::Seeking(false));
            }
            self.follow(game.game_id);
        }
    }

    /// Follows a game: its stream's messages go to the screen.
    fn follow(&mut self, id: String) {
        if self.game.as_ref().is_some_and(|(g, _)| *g == id) {
            return;
        }
        if let Some((_, flag)) = self.game.take() {
            flag.store(true, Ordering::Relaxed);
        }
        let Some(token) = self.token.clone() else {
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (http, inbox, out, flag, game) = (
            self.http.clone(),
            self.inbox.clone(),
            self.out.clone(),
            stop.clone(),
            id.clone(),
        );
        let spawned = std::thread::Builder::new()
            .name("lichess-game".into())
            .spawn(move || {
                match board::stream_game(http.as_ref(), &token, &game) {
                    Ok(mut stream) => {
                        while !flag.load(Ordering::Relaxed) {
                            match stream.next_line() {
                                Ok(Some(line)) if line.is_empty() => {}
                                Ok(Some(line)) => match serde_json::from_str(&line) {
                                    Ok(message) => {
                                        let _ = out.send(Event::Game {
                                            id: game.clone(),
                                            message,
                                        });
                                    }
                                    Err(e) => eprintln!("Lichess: unreadable game message: {e}"),
                                },
                                Ok(None) | Err(_) => break,
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("Lichess: no game stream: {e}");
                        let _ = out.send(Event::Problem(e.into()));
                    }
                }
                let _ = inbox.send(Input::GameEnded(game));
            });
        match spawned {
            Ok(_) => self.game = Some((id, stop)),
            Err(e) => eprintln!("Lichess: no thread: {e}"),
        }
    }

    /// Lets every stream close.
    fn stop_all(&mut self) {
        for flag in [self.listening.take(), self.seeking.take()]
            .into_iter()
            .flatten()
            .chain(self.game.take().map(|(_, f)| f))
        {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::FakeHttp;
    use std::collections::HashMap;

    #[derive(Debug, Default)]
    struct MemorySecrets(HashMap<String, String>);

    impl Secrets for MemorySecrets {
        fn get(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set(&mut self, key: &str, value: &str) -> std::io::Result<()> {
            self.0.insert(key.into(), value.into());
            Ok(())
        }
        fn remove(&mut self, key: &str) -> std::io::Result<()> {
            self.0.remove(key);
            Ok(())
        }
    }

    fn wait(service: &Service, mut wanted: impl FnMut(&Event) -> bool) -> Vec<Event> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut seen = Vec::new();
        while Instant::now() < deadline {
            match service.poll() {
                Some(event) => {
                    let done = wanted(&event);
                    seen.push(event);
                    if done {
                        return seen;
                    }
                }
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        panic!("not seen; saw {seen:?}")
    }

    const START: &str = r#"{"type":"gameStart","game":{"gameId":"g1","color":"black","speed":"rapid","rated":false,"compat":{"bot":false,"board":true}}}"#;
    const FULL: &str = r#"{"type":"gameFull","id":"g1","rated":false,"speed":"rapid","white":{"id":"a","name":"A","rating":1500},"black":{"id":"me","name":"Me","rating":1400},"initialFen":"startpos","clock":{"initial":600000,"increment":5000},"state":{"type":"gameState","moves":"","wtime":600000,"btime":600000,"winc":5000,"binc":5000,"status":"started"}}"#;
    const STATE: &str = r#"{"type":"gameState","moves":"e2e4","wtime":598000,"btime":600000,"winc":5000,"binc":5000,"status":"started"}"#;

    #[test]
    fn follows_a_game_from_the_event_stream_and_plays() {
        let http = Arc::new(FakeHttp::new(&[
            (
                "Get https://lichess.org/api/account",
                200,
                r#"{"id":"me","username":"Me"}"#,
            ),
            (
                "Get https://lichess.org/api/stream/event",
                200,
                &format!("\n{START}\n"),
            ),
            (
                "Get https://lichess.org/api/board/game/stream/g1",
                200,
                &format!("{FULL}\n\n{STATE}\n"),
            ),
            (
                "Post https://lichess.org/api/board/game/g1/move/e7e5",
                200,
                r#"{"ok":true}"#,
            ),
            (
                "Post https://lichess.org/api/board/game/g1/resign",
                401,
                r#"{"error":"No such token"}"#,
            ),
        ]));
        let mut secrets = MemorySecrets::default();
        secrets.set(TOKEN_KEY, "lio_saved").expect("set");
        let service = Service::start(http.clone(), Box::new(secrets), 0);

        wait(&service, |e| {
            *e == Event::Account(Account::SignedIn { user: "Me".into() })
        });
        service.send(Request::Listen(true));
        let seen = wait(&service, |e| matches!(e, Event::GameClosed { .. }));
        let messages: Vec<&GameMessage> = seen
            .iter()
            .filter_map(|e| match e {
                Event::Game { id, message } if id == "g1" => Some(message),
                _ => None,
            })
            .collect();
        assert!(matches!(
            messages[..],
            [GameMessage::GameFull(_), GameMessage::GameState(_)]
        ));

        service.send(Request::Play {
            game: "g1".into(),
            uci: "e7e5".into(),
        });
        // A refused token signs out.
        service.send(Request::Resign("g1".into()));
        wait(&service, |e| *e == Event::Account(Account::SignedOut));
        let asked = http.asked.lock().expect("lock");
        assert!(
            asked
                .iter()
                .any(|(_, url, headers, _)| url.ends_with("/move/e7e5")
                    && headers.contains(&("Authorization".into(), "Bearer lio_saved".into())))
        );
    }

    #[test]
    fn a_failed_seek_says_why() {
        let http = Arc::new(FakeHttp::new(&[
            (
                "Get https://lichess.org/api/account",
                200,
                r#"{"id":"me","username":"Me"}"#,
            ),
            ("Get https://lichess.org/api/stream/event", 200, ""),
            (
                "Post https://lichess.org/api/board/seek",
                400,
                r#"{"error":"Invalid time control"}"#,
            ),
        ]));
        let mut secrets = MemorySecrets::default();
        secrets.set(TOKEN_KEY, "t").expect("set");
        let service = Service::start(http, Box::new(secrets), 0);
        wait(&service, |e| {
            matches!(e, Event::Account(Account::SignedIn { .. }))
        });
        service.send(Request::Seek(Seek {
            minutes: 0,
            increment: 0,
            rated: false,
        }));
        let seen = wait(&service, |e| *e == Event::Seeking(false));
        assert!(seen.contains(&Event::Seeking(true)));
        assert!(seen.contains(&Event::Problem(Failure::Refused(
            "Invalid time control".into()
        ))));
    }
}
