//! Lichess for the board, off the screen's thread: one thread signs in, keeps the token and
//! sends the requests; each stream (the account's events, the game, a seek) has its own thread.
//! The screen sends [`Request`]s and polls [`Event`]s, and never waits on the network.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Duration;

use femtochess_i18n::Language;
use femtochess_platform::{Clock, Http, LocalNetwork, Secrets, SystemClock, ThreadClass, Threads};
use log::{debug, error, info, warn};

use crate::board::{self, AiChallenge, Challenge, GameInfo, GameMessage, Seek};
use crate::client::Client;
use crate::signin::{self, SignIn};
use crate::{Error, TOKEN_KEY};

mod outbox;
mod streams;

use outbox::{Action, Outbox, Sent};
use streams::{Link, Stop};

/// What the screen asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Sign in from a phone: the board's pages in the phone's language, else in the device's,
    /// given.
    SignIn(Language),
    SignInBroadcast(Language),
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
    Broadcast(crate::broadcast::Submission),
    Share {
        id: crate::share::RequestId,
        submission: crate::share::Submission,
    },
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
    /// Lichess could not be reached, or is out of order.
    Unreachable,
    /// Too many requests: Lichess takes none for this long.
    Limited(Duration),
    /// The sign-in kept is no longer valid: sign in again.
    Expired,
    /// The board could not open its sign-in page, and why (the system's words).
    NoSignInPage(String),
    /// The sign-in could not be kept, and why (the system's words).
    NotKept(String),
    /// Lichess refused, and why (in English, from Lichess).
    Refused(String),
    /// Lichess's answer makes no sense to the board.
    Unexpected,
}

impl From<&Error> for Failure {
    fn from(e: &Error) -> Failure {
        match e {
            Error::Io(_) | Error::Server { .. } => Failure::Unreachable,
            Error::Limited { wait } => Failure::Limited(*wait),
            Error::Denied => Failure::Denied,
            Error::Unauthorized => Failure::Expired,
            Error::Refused { message, .. } => Failure::Refused(message.clone()),
            Error::Unreadable(_) | Error::TooLong => Failure::Unexpected,
        }
    }
}

impl Failure {
    /// What the player reads, on the screen or on the phone.
    pub fn text(&self, lang: Language) -> String {
        let with = |id: &str, detail: &String| lang.format(id, &[("detail", detail.into())]);
        match self {
            Failure::Denied => lang.text("lichess-denied"),
            Failure::NoNetwork => lang.text("lichess-no-network"),
            Failure::Unreachable => lang.text("lichess-unreachable"),
            Failure::Limited(wait) => {
                let minutes = u32::try_from(wait.as_secs().div_ceil(60)).unwrap_or(u32::MAX);
                lang.format("lichess-limited", &[("minutes", minutes.into())])
            }
            Failure::Expired => lang.text("lichess-expired"),
            Failure::NoSignInPage(detail) => with("lichess-no-page", detail),
            Failure::NotKept(detail) => with("lichess-not-kept", detail),
            Failure::Refused(detail) => with("lichess-refused", detail),
            Failure::Unexpected => lang.text("lichess-unexpected"),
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
    /// The game's connection dropped (`false`: its stream, or a move that did not get through and
    /// is sent again), or is back (`true`).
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
    Broadcast(crate::broadcast::Response),
    Shared {
        id: crate::share::RequestId,
        result: Result<crate::share::Link, Failure>,
    },
}

/// The screen's side.
#[derive(Debug)]
pub struct Service {
    inbox: Sender<Input>,
    events: Receiver<Event>,
}

impl Service {
    /// Starts the thread; it first checks a saved sign-in. `port`: where the sign-in page
    /// listens; `local` tells the board's address at sign-in time, including after failover.
    /// Fails without room for the thread; the streams' come from `threads` too.
    pub fn start(
        threads: Arc<dyn Threads>,
        http: Arc<dyn Http>,
        secrets: Box<dyn Secrets>,
        port: u16,
        local: Option<Arc<dyn LocalNetwork>>,
    ) -> std::io::Result<Service> {
        Service::start_on(
            threads,
            Arc::new(SystemClock::new()),
            http,
            secrets,
            port,
            local,
        )
    }

    /// The same, on a clock of the caller's.
    fn start_on(
        threads: Arc<dyn Threads>,
        clock: Arc<dyn Clock>,
        http: Arc<dyn Http>,
        secrets: Box<dyn Secrets>,
        port: u16,
        local: Option<Arc<dyn LocalNetwork>>,
    ) -> std::io::Result<Service> {
        let (inbox, input) = mpsc::channel();
        let (out, events) = mpsc::channel();
        let worker = Worker {
            threads: threads.clone(),
            local,
            client: Arc::new(Client::new(http, clock)),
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
            outbox: Outbox::default(),
        };
        threads.spawn(ThreadClass::Lichess, Box::new(move || worker.run(input)))?;
        Ok(Service { inbox, events })
    }

    pub fn send(&self, request: Request) {
        if self.inbox.send(Input::Request(request)).is_err() {
            warn!("Lichess: its thread is gone: a request is lost");
        }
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

impl Drop for Service {
    fn drop(&mut self) {
        // Fails when the thread is already gone.
        let _ = self.inbox.send(Input::Closed);
    }
}

/// The worker's inbox: the screen's requests, and news from the stream threads.
enum Input {
    Request(Request),
    Event(Box<board::Event>),
    EventsEnded(Stop),
    SeekEnded(Stop),
    GameEnded(String),
    /// A stream was refused the token.
    Unauthorized,
    /// The screen's side is gone: everything stops.
    Closed,
}

/// How often a thread that waits looks for something else to do.
const STEP: Duration = Duration::from_millis(50);

/// How long after a cancelled seek a game that starts anyway is aborted: the seek lasts until
/// its stream notices the cancel, at its next keep-alive.
const CANCELLED_SEEK: Duration = Duration::from_secs(20);

struct Worker {
    threads: Arc<dyn Threads>,
    local: Option<Arc<dyn LocalNetwork>>,
    client: Arc<Client>,
    secrets: Box<dyn Secrets>,
    port: u16,
    out: Sender<Event>,
    inbox: Sender<Input>,
    token: Option<String>,
    /// The account's id, for the challenges sent to it.
    user_id: Option<String>,
    sign_in: Option<SignIn>,
    /// The event stream, while it runs.
    listening: Option<Stop>,
    seeking: Option<Stop>,
    /// The followed game and its stream.
    game: Option<(String, Stop)>,
    /// A seek was cancelled: games starting before then are aborted.
    refuse_until: Option<Duration>,
    /// The actions of the game on their way to Lichess.
    outbox: Outbox,
}

impl Worker {
    fn say(&self, event: Event) {
        if self.out.send(event).is_err() {
            debug!("Lichess: the screen's side is gone");
        }
    }

    fn now(&self) -> Duration {
        self.client.clock().now()
    }

    fn run(mut self, input: Receiver<Input>) {
        if !self.check_saved() {
            self.say(Event::Account(Account::SignedOut));
        }
        loop {
            // While a sign-in is open, the phone's browser is served between inputs; while an
            // action waits for its next try, the inputs still come.
            let next = if self.sign_in.is_some() || !self.outbox.is_empty() {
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
            let idle = next.is_none();
            match next {
                Some(Input::Closed) => break,
                Some(input) => self.take(input),
                None => {}
            }
            self.serve_sign_in();
            let sent = self.send_action();
            if idle && !sent && self.sign_in.is_none() {
                self.client.clock().sleep(STEP);
            }
        }
        self.stop_all();
    }

    fn take(&mut self, input: Input) {
        match input {
            Input::Request(r) => self.handle(r),
            Input::Event(e) => self.on_event(*e),
            Input::EventsEnded(stop) => {
                if self.listening.as_ref() == Some(&stop) {
                    self.listening = None;
                }
            }
            Input::SeekEnded(stop) => {
                if self.seeking.as_ref() == Some(&stop) {
                    self.seeking = None;
                    self.say(Event::Seeking(false));
                }
            }
            Input::GameEnded(id) => {
                if self.game.as_ref().is_some_and(|(g, _)| *g == id) {
                    self.game = None;
                }
                // What it still had to say comes too late.
                self.outbox.forget(&id);
                self.say(Event::GameClosed { id });
            }
            Input::Unauthorized => self.failed(&Error::Unauthorized),
            Input::Closed => {}
        }
    }

    /// Tries the first action of the outbox, if its time has come; whether it was tried.
    fn send_action(&mut self) -> bool {
        let Some(token) = self.token.as_deref() else {
            self.outbox.clear();
            return false;
        };
        let Some(sent) = self.outbox.send_first(&self.client, token) else {
            return false;
        };
        match sent {
            Sent::Through { after_failures } => {
                if after_failures {
                    self.say(Event::Connection(true));
                }
            }
            Sent::Waits { first } => {
                if first {
                    self.say(Event::Connection(false));
                }
            }
            Sent::Failed {
                error,
                after_failures,
            } => {
                // The screen says why in place of "reconnecting".
                if after_failures {
                    self.say(Event::Connection(true));
                }
                self.failed(&error);
            }
        }
        true
    }

    /// Checks the saved token with Lichess; `true` if it says where things stand (signed in,
    /// or unknown), `false` if there is no valid token.
    fn check_saved(&mut self) -> bool {
        let Some(token) = self.secrets.get(TOKEN_KEY) else {
            return false;
        };
        self.say(Event::Account(Account::Checking));
        match crate::account(&self.client, &token) {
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
                info!("Lichess: the saved sign-in is no longer valid");
                self.forget_token();
                false
            }
            Err(e) => {
                warn!("Lichess: the saved sign-in is not checked: {e}");
                // Kept: the network may come back.
                self.token = Some(token);
                self.say(Event::Account(Account::Failed(Failure::from(&e))));
                true
            }
        }
    }

    fn forget_token(&mut self) {
        self.token = None;
        self.user_id = None;
        if let Err(e) = self.secrets.remove(TOKEN_KEY) {
            warn!("Lichess: could not forget the token: {e}");
        }
    }

    /// A request failed: says why; a refused token signs out.
    fn failed(&mut self, e: &Error) {
        warn!("Lichess: {e}");
        if let Error::Unauthorized = e {
            self.stop_all();
            self.forget_token();
            self.say(Event::Account(Account::SignedOut));
        } else {
            self.say(Event::Problem(Failure::from(e)));
        }
    }

    fn handle(&mut self, request: Request) {
        match request {
            Request::SignIn(language) => self.start_sign_in(language, false),
            Request::SignInBroadcast(language) => self.start_sign_in(language, true),
            Request::CancelSignIn => {
                if self.sign_in.take().is_some() {
                    self.say(Event::Account(Account::SignedOut));
                }
            }
            Request::SignOut => {
                self.stop_all();
                if let Some(token) = self.token.clone() {
                    if let Err(e) = crate::revoke(&self.client, &token) {
                        warn!("Lichess: could not revoke the token: {e}");
                    }
                    self.forget_token();
                }
                info!("Lichess: signed out");
                self.say(Event::Account(Account::SignedOut));
            }
            Request::Listen(true) => self.listen(),
            Request::Listen(false) => {
                if self.game.is_none()
                    && self.seeking.is_none()
                    && let Some(stop) = self.listening.take()
                {
                    stop.raise();
                }
            }
            Request::Seek(seek) => self.seek(seek),
            Request::CancelSeek => {
                if let Some(stop) = self.seeking.take() {
                    stop.raise();
                    self.refuse_until = Some(self.now() + CANCELLED_SEEK);
                    self.say(Event::Seeking(false));
                }
            }
            Request::ChallengeAi(challenge) => {
                let Some(token) = self.token.clone() else {
                    return;
                };
                self.listen();
                match board::challenge_ai(&self.client, &token, challenge) {
                    Ok(id) => self.follow(id),
                    Err(e) => self.failed(&e),
                }
            }
            Request::Play { game, uci } => self.outbox.push(game, Action::Play(uci)),
            Request::ClaimVictory(game) => self.outbox.push(game, Action::ClaimVictory),
            Request::AcceptChallenge(id) => {
                self.listen();
                self.act(|client, token| board::accept_challenge(client, token, &id));
                self.say(Event::ChallengeGone(id));
            }
            Request::DeclineChallenge(id) => {
                self.act(|client, token| board::decline_challenge(client, token, &id));
                self.say(Event::ChallengeGone(id));
            }
            // On its own thread: a few requests, which must not hold up a game's stream.
            Request::Broadcast(submission) => {
                let result =
                    submission.send(&self.client, self.user_id.as_deref(), self.token.as_deref());
                if matches!(result, Err(Failure::Expired)) {
                    self.failed(&Error::Unauthorized);
                }
                self.say(Event::Broadcast(crate::broadcast::Response {
                    id: submission.id,
                    result,
                }));
            }
            Request::Share { id, submission } => {
                let result =
                    submission.send(&self.client, self.user_id.as_deref(), self.token.as_deref());
                if matches!(result, Err(Failure::Expired)) {
                    self.failed(&Error::Unauthorized);
                }
                self.say(Event::Shared { id, result });
            }
            Request::Analyse { id, ask } => {
                let (client, token, out) =
                    (self.client.clone(), self.token.clone(), self.out.clone());
                let analyse = Box::new(move || {
                    let help = crate::analysis::help(&client, token.as_deref(), &ask);
                    if out.send(Event::Analysis { id, help }).is_err() {
                        debug!("Lichess: the screen's side is gone");
                    }
                });
                if let Err(e) = self.threads.spawn(ThreadClass::LichessAnalysis, analyse) {
                    error!("Lichess: no analysis thread: {e}");
                    // The screen waits for an answer: Lichess gave nothing.
                    let help = crate::analysis::Help::default();
                    self.say(Event::Analysis { id, help });
                }
            }
            Request::Resign(game) => self.outbox.push(game, Action::Resign),
            Request::Abort(game) => self.outbox.push(game, Action::Abort),
            Request::Draw { game, accept } => self.outbox.push(game, Action::Draw { accept }),
        }
    }

    /// A short request with the token, tried once: the player sees it fail, and may ask again.
    fn act(&mut self, request: impl FnOnce(&Client, &str) -> Result<(), Error>) {
        let Some(token) = self.token.clone() else {
            return;
        };
        if let Err(e) = request(&self.client, &token) {
            self.failed(&e);
        }
    }

    fn start_sign_in(&mut self, language: Language, broadcast: bool) {
        if self.sign_in.is_some() || !broadcast && self.check_saved() {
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
                let sign_in = if broadcast {
                    sign_in.for_broadcast()
                } else {
                    sign_in
                };
                info!(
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
        let Some(result) = sign_in.serve(&self.client, Duration::from_millis(200)) else {
            return;
        };
        self.sign_in = None;
        let mut ratings = None;
        let account = match result {
            Ok(signed) => match self.secrets.set(TOKEN_KEY, &signed.token) {
                Ok(()) => {
                    info!("Lichess: signed in as {}", signed.account.username);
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
                warn!("Lichess: not signed in: {e}");
                Account::Failed(Failure::from(&e))
            }
        };
        self.say(Event::Account(account));
        if let Some(ratings) = ratings {
            self.say(Event::Ratings(ratings));
        }
    }

    /// Starts the thread of a stream; how to stop it, or none without a token or a thread.
    fn start_stream(
        &self,
        name: &str,
        run: impl FnOnce(Link, String) + Send + 'static,
    ) -> Option<Stop> {
        let token = self.token.clone()?;
        let stop = Stop::default();
        let link = Link {
            client: self.client.clone(),
            stop: stop.clone(),
            inbox: self.inbox.clone(),
            out: self.out.clone(),
        };
        let follow = Box::new(move || run(link, token));
        match self.threads.spawn(ThreadClass::LichessStream, follow) {
            Ok(_) => Some(stop),
            Err(e) => {
                error!("Lichess: no thread for {name}: {e}");
                None
            }
        }
    }

    /// Opens the account's event stream, if it is not open.
    fn listen(&mut self) {
        if self.listening.is_none() {
            self.listening = self.start_stream("lichess-events", |link, token| {
                streams::follow_events(&link, &token);
            });
        }
    }

    fn seek(&mut self, seek: Seek) {
        if self.seeking.is_some() || self.game.is_some() || self.token.is_none() {
            return;
        }
        // The game starts on the event stream: it opens first.
        self.listen();
        self.refuse_until = None;
        self.seeking = self.start_stream("lichess-seek", move |link, token| {
            streams::hold_seek(&link, &token, seek);
        });
        if self.seeking.is_some() {
            self.say(Event::Seeking(true));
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
        if self.refuse_until.is_some_and(|t| self.now() < t) && self.seeking.is_none() {
            // Paired after the player cancelled the seek: not a game they want.
            info!(
                "Lichess: aborting {}, paired after the seek was cancelled",
                game.game_id
            );
            self.outbox.push(game.game_id, Action::Abort);
            return;
        }
        if self.game.is_none() {
            if let Some(stop) = self.seeking.take() {
                stop.raise();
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
        if let Some((_, stop)) = self.game.take() {
            stop.raise();
        }
        let game = id.clone();
        self.game = self
            .start_stream("lichess-game", move |link, token| {
                streams::follow_game(&link, &token, game);
            })
            .map(|stop| (id, stop));
    }

    /// Lets every stream close, and forgets what was still to be sent.
    fn stop_all(&mut self) {
        self.outbox.clear();
        for stop in [self.listening.take(), self.seeking.take()]
            .into_iter()
            .flatten()
            .chain(self.game.take().map(|(_, stop)| stop))
        {
            stop.raise();
        }
    }
}

#[cfg(test)]
mod tests;
