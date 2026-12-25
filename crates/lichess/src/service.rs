//! Lichess for the board, off the screen's thread: one thread signs in, keeps the token and
//! sends the requests; each stream (the account's events, the game, a seek) has its own thread.
//! The screen sends [`Request`]s and polls [`Event`]s, and never waits on the network.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use femtochess_i18n::Language;
use femtochess_platform::{Http, LocalNetwork, Secrets};

use crate::board::{self, AiChallenge, Challenge, GameInfo, GameMessage, Seek};
use crate::signin::{self, SignIn};
use crate::{Error, TOKEN_KEY};

/// What the screen asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Sign in from a phone: the board's pages in the phone's language, else in the device's,
    /// given.
    SignIn(Language),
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
    /// Claim the win: the opponent has been gone long enough.
    ClaimVictory(String),
    AcceptChallenge(String),
    DeclineChallenge(String),
    /// Lichess's help to the analysis of a position: the answer carries `id`.
    Analyse {
        id: u64,
        ask: crate::analysis::Ask,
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
    /// The sign-in kept is no longer valid: sign in again.
    Expired,
    /// The board could not open its sign-in page, and why (the system's words).
    NoSignInPage(String),
    /// The sign-in could not be kept, and why (the system's words).
    NotKept(String),
    /// Lichess refused, and why (in English, from Lichess).
    Refused(String),
}

impl From<Error> for Failure {
    fn from(e: Error) -> Failure {
        match e {
            Error::Io(_) => Failure::Unreachable,
            Error::Denied => Failure::Denied,
            Error::Unauthorized => Failure::Expired,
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
    /// That game's stream closed for good: the game is over, or it was left.
    GameClosed {
        id: String,
    },
    /// The game's connection dropped (`false`, reconnecting), or is back (`true`).
    Connection(bool),
    /// A challenge the board can play, sent to the account.
    Challenge(Challenge),
    /// That challenge was cancelled, declined or answered.
    ChallengeGone(String),
    /// A request failed.
    Problem(Failure),
    /// Lichess's help to the analysis asked with `id`.
    Analysis {
        id: u64,
        help: crate::analysis::Help,
    },
    /// The account's ratings, once signed in.
    Ratings(crate::Ratings),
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
        Self::start_with_network(http, secrets, port, None)
    }

    /// Query the current default route at sign-in time, including after failover.
    pub fn start_with_network(
        http: Arc<dyn Http>,
        secrets: Box<dyn Secrets>,
        port: u16,
        local: Option<Arc<dyn LocalNetwork>>,
    ) -> Service {
        let (inbox, input) = mpsc::channel();
        let (out, events) = mpsc::channel();
        let worker = Worker {
            local,
            http,
            secrets,
            port,
            out,
            inbox: inbox.clone(),
            token: None,
            user_id: None,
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

    /// The next event, waiting for it at most `timeout` (for the tests and the scripted runs).
    pub fn wait(&self, timeout: Duration) -> Option<Event> {
        self.events.recv_timeout(timeout).ok()
    }
}

/// The worker's inbox: the screen's requests, and news from the stream threads.
enum Input {
    Request(Request),
    Event(Box<board::Event>),
    EventsEnded(Arc<AtomicBool>),
    SeekEnded(Arc<AtomicBool>),
    GameEnded(String),
    /// A stream was refused the token.
    Unauthorized,
}

/// Waits before reopening a stream: from the first to the last, doubling.
const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);

/// Waits `delay`, or less if `stop` is raised; whether it was.
fn pause(delay: Duration, stop: &AtomicBool) -> bool {
    let until = Instant::now() + delay;
    while Instant::now() < until {
        if stop.load(Ordering::Relaxed) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    stop.load(Ordering::Relaxed)
}

/// The least wait after an error: a minute when Lichess asks to slow down (429).
fn retry_after(e: &Error) -> Duration {
    match e {
        Error::Lichess { status: 429, .. } => Duration::from_secs(60),
        _ => FIRST_RETRY,
    }
}

/// Whether a game message says the game is over.
fn ends(message: &GameMessage) -> bool {
    match message {
        GameMessage::GameFull(full) => !full.state.ongoing(),
        GameMessage::GameState(state) => !state.ongoing(),
        _ => false,
    }
}

/// How long after a cancelled seek a game that starts anyway is aborted: the seek lasts until
/// its stream notices the cancel, at its next keep-alive.
const CANCELLED_SEEK: Duration = Duration::from_secs(20);

struct Worker {
    local: Option<Arc<dyn LocalNetwork>>,
    http: Arc<dyn Http>,
    secrets: Box<dyn Secrets>,
    port: u16,
    out: Sender<Event>,
    inbox: Sender<Input>,
    token: Option<String>,
    /// The account's id, for the challenges sent to it.
    user_id: Option<String>,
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
                Some(Input::Event(e)) => self.on_event(*e),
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
                Some(Input::Unauthorized) => self.failed(Error::Unauthorized),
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
                self.user_id = Some(account.id);
                self.say(Event::Account(Account::SignedIn {
                    user: account.username,
                }));
                self.say(Event::Ratings(account.perfs));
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
        self.user_id = None;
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
            Request::SignIn(language) => self.start_sign_in(language),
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
            Request::Play { game, uci } => self.play(&game, &uci),
            Request::ClaimVictory(game) => {
                self.act(|http, token| board::claim_victory(http, token, &game));
            }
            Request::AcceptChallenge(id) => {
                self.listen();
                self.act(|http, token| board::accept_challenge(http, token, &id));
                self.say(Event::ChallengeGone(id));
            }
            Request::DeclineChallenge(id) => {
                self.act(|http, token| board::decline_challenge(http, token, &id));
                self.say(Event::ChallengeGone(id));
            }
            // On its own thread: a few requests, which must not hold up a game's stream.
            Request::Analyse { id, ask } => {
                let (http, token, out) = (self.http.clone(), self.token.clone(), self.out.clone());
                let spawned = std::thread::Builder::new()
                    .name("lichess-analysis".into())
                    .spawn(move || {
                        let help = crate::analysis::help(http.as_ref(), token.as_deref(), &ask);
                        let _ = out.send(Event::Analysis { id, help });
                    });
                if let Err(e) = spawned {
                    eprintln!("Lichess: no analysis thread: {e}");
                }
            }
            Request::Resign(game) => self.act(|http, token| board::resign(http, token, &game)),
            Request::Abort(game) => self.act(|http, token| board::abort(http, token, &game)),
            Request::Draw { game, accept } => {
                self.act(|http, token| board::draw(http, token, &game, accept));
            }
        }
    }

    /// Sends a move, again if the network failed (3 tries).
    fn play(&mut self, game: &str, uci: &str) {
        let Some(token) = self.token.clone() else {
            return;
        };
        for attempt in 0..3 {
            match board::play(self.http.as_ref(), &token, game, uci) {
                Ok(()) => return,
                Err(Error::Io(e)) if attempt < 2 => {
                    eprintln!("Lichess: move {uci} not sent ({e}), sending it again");
                    std::thread::sleep(Duration::from_secs(1));
                }
                // The try that failed on the network may have reached Lichess: the game's state
                // will tell.
                Err(Error::Lichess { .. }) if attempt > 0 => return,
                Err(e) => {
                    self.failed(e);
                    return;
                }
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

    fn start_sign_in(&mut self, language: Language) {
        if self.sign_in.is_some() || self.check_saved() {
            return;
        }
        let Some(ip) = self
            .local
            .as_ref()
            .and_then(|n| n.local_ip())
            .or_else(signin::local_ip)
        else {
            self.say(Event::Account(Account::Failed(Failure::NoNetwork)));
            return;
        };
        match SignIn::start(ip, self.port, language) {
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
            Err(e) => self.say(Event::Account(Account::Failed(Failure::NoSignInPage(
                format!("port {}: {e}", self.port),
            )))),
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
        let mut ratings = None;
        let account = match result {
            Ok(signed) => match self.secrets.set(TOKEN_KEY, &signed.token) {
                Ok(()) => {
                    eprintln!("Lichess: signed in as {}", signed.account.username);
                    self.token = Some(signed.token);
                    self.user_id = Some(signed.account.id);
                    ratings = Some(signed.account.perfs);
                    Account::SignedIn {
                        user: signed.account.username,
                    }
                }
                Err(e) => Account::Failed(Failure::NotKept(e.to_string())),
            },
            Err(e) => {
                eprintln!("Lichess: {e}");
                Account::Failed(e.into())
            }
        };
        self.say(Event::Account(account));
        if let Some(ratings) = ratings {
            self.say(Event::Ratings(ratings));
        }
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
                // Reopened while wanted: a silent, closed or failed stream is retried.
                let mut delay = FIRST_RETRY;
                while !flag.load(Ordering::Relaxed) {
                    match board::stream_events(http.as_ref(), &token) {
                        Ok(mut stream) => {
                            delay = FIRST_RETRY;
                            while !flag.load(Ordering::Relaxed) {
                                match stream.next_line() {
                                    Ok(Some(line)) if line.is_empty() => {}
                                    Ok(Some(line)) => {
                                        if let Ok(event) = serde_json::from_str(&line) {
                                            let _ = inbox.send(Input::Event(Box::new(event)));
                                        }
                                    }
                                    Ok(None) => break,
                                    Err(e) => {
                                        eprintln!("Lichess: event stream lost: {e}");
                                        break;
                                    }
                                }
                            }
                        }
                        Err(Error::Unauthorized) => {
                            let _ = inbox.send(Input::Unauthorized);
                            break;
                        }
                        Err(e) => {
                            eprintln!("Lichess: no event stream: {e}");
                            delay = delay.max(retry_after(&e));
                        }
                    }
                    if pause(delay, &flag) {
                        break;
                    }
                    delay = (delay * 2).min(LAST_RETRY);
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
        match event {
            board::Event::GameStart { game } => self.game_started(game),
            board::Event::Challenge { challenge } => {
                if self
                    .user_id
                    .as_deref()
                    .is_some_and(|me| challenge.playable_by(me))
                {
                    self.say(Event::Challenge(challenge));
                }
            }
            board::Event::ChallengeCanceled { challenge }
            | board::Event::ChallengeDeclined { challenge } => {
                self.say(Event::ChallengeGone(challenge.id));
            }
            board::Event::GameFinish { .. } | board::Event::Other => {}
        }
    }

    fn game_started(&mut self, game: GameInfo) {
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
                // Reopened until the game is over: the full game sent again resynchronises it.
                let (mut delay, mut over, mut lost) = (FIRST_RETRY, false, false);
                while !flag.load(Ordering::Relaxed) && !over {
                    match board::stream_game(http.as_ref(), &token, &game) {
                        Ok(mut stream) => {
                            delay = FIRST_RETRY;
                            if lost {
                                lost = false;
                                let _ = out.send(Event::Connection(true));
                            }
                            while !flag.load(Ordering::Relaxed) {
                                match stream.next_line() {
                                    Ok(Some(line)) if line.is_empty() => {}
                                    Ok(Some(line)) => match serde_json::from_str(&line) {
                                        Ok(message) => {
                                            over |= ends(&message);
                                            let _ = out.send(Event::Game {
                                                id: game.clone(),
                                                message,
                                            });
                                        }
                                        Err(e) => {
                                            eprintln!("Lichess: unreadable game message: {e}");
                                        }
                                    },
                                    Ok(None) => break,
                                    Err(e) => {
                                        eprintln!("Lichess: game stream lost: {e}");
                                        break;
                                    }
                                }
                            }
                        }
                        Err(Error::Unauthorized) => {
                            let _ = inbox.send(Input::Unauthorized);
                            break;
                        }
                        Err(Error::Lichess { status: 404, .. }) => {
                            eprintln!("Lichess: no game {game}");
                            break;
                        }
                        Err(e) => {
                            eprintln!("Lichess: no game stream: {e}");
                            delay = delay.max(retry_after(&e));
                        }
                    }
                    if over || flag.load(Ordering::Relaxed) {
                        break;
                    }
                    if !lost {
                        lost = true;
                        let _ = out.send(Event::Connection(false));
                    }
                    if pause(delay, &flag) {
                        break;
                    }
                    delay = (delay * 2).min(LAST_RETRY);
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
    const OVER: &str = r#"{"type":"gameState","moves":"e2e4","wtime":598000,"btime":600000,"winc":5000,"binc":5000,"status":"resign","winner":"white"}"#;
    const CHALLENGE: &str = r#"{"type":"challenge","challenge":{"id":"c1","status":"created","challenger":{"id":"friend","name":"Friend","rating":1600},"destUser":{"id":"me","name":"Me"},"variant":{"key":"standard"},"rated":false,"speed":"rapid","timeControl":{"type":"clock","limit":600,"increment":5},"color":"white"}}"#;

    fn signed_in(answers: &[(&str, u16, &str)]) -> (Arc<FakeHttp>, Service) {
        let mut all = vec![(
            "Get https://lichess.org/api/account",
            200,
            r#"{"id":"me","username":"Me"}"#,
        )];
        all.extend_from_slice(answers);
        let http = Arc::new(FakeHttp::new(&all));
        let mut secrets = MemorySecrets::default();
        secrets.set(TOKEN_KEY, "t").expect("set");
        let service = Service::start(http.clone(), Box::new(secrets), 0);
        wait(&service, |e| {
            matches!(e, Event::Account(Account::SignedIn { .. }))
        });
        (http, service)
    }

    #[test]
    fn reconnects_a_game_whose_stream_dropped() {
        // The stream ends while the game goes on: it is opened again.
        let game = format!("{FULL}\n");
        let (http, service) = signed_in(&[
            (
                "Get https://lichess.org/api/stream/event",
                200,
                &format!("{START}\n"),
            ),
            (
                "Get https://lichess.org/api/board/game/stream/g1",
                200,
                &game,
            ),
        ]);
        service.send(Request::Listen(true));
        wait(&service, |e| *e == Event::Connection(false));
        let seen = wait(&service, |e| *e == Event::Connection(true));
        assert!(!seen.iter().any(|e| matches!(e, Event::GameClosed { .. })));
        service.send(Request::SignOut);
        wait(&service, |e| matches!(e, Event::GameClosed { .. }));
        let opened = http
            .asked
            .lock()
            .expect("lock")
            .iter()
            .filter(|(_, url, _, _)| url.ends_with("/game/stream/g1"))
            .count();
        assert!(opened >= 2, "opened {opened} times");
    }

    #[test]
    fn shows_and_accepts_a_challenge_from_a_friend() {
        let (http, service) = signed_in(&[
            (
                "Get https://lichess.org/api/stream/event",
                200,
                &format!("{CHALLENGE}\n"),
            ),
            (
                "Post https://lichess.org/api/challenge/c1/accept",
                200,
                r#"{"ok":true}"#,
            ),
        ]);
        service.send(Request::Listen(true));
        let seen = wait(&service, |e| matches!(e, Event::Challenge(_)));
        let Some(Event::Challenge(challenge)) = seen.last() else {
            panic!("challenge")
        };
        assert_eq!(challenge.challenger.name, "Friend");
        service.send(Request::AcceptChallenge("c1".into()));
        wait(&service, |e| *e == Event::ChallengeGone("c1".into()));
        assert!(
            http.asked
                .lock()
                .expect("lock")
                .iter()
                .any(|(_, url, _, _)| url.ends_with("/api/challenge/c1/accept"))
        );
        service.send(Request::SignOut);
    }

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
                &format!("{FULL}\n\n{STATE}\n{OVER}\n"),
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
            [
                GameMessage::GameFull(_),
                GameMessage::GameState(_),
                GameMessage::GameState(_)
            ]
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
