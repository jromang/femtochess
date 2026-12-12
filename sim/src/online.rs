//! Lichess for the simulator: a thread that signs in from a phone and keeps the token, so that
//! the screen never waits on the network.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::Duration;

use femtochess_lichess::signin::{self, SignIn};
use femtochess_lichess::{self as lichess, Error, TOKEN_KEY};
use femtochess_platform::{Http, Secrets};
use femtochess_ui_model::{Failure, LichessStatus, OnlineRequest};

/// The screen's side: requests out, statuses in.
#[derive(Debug)]
pub struct Online {
    requests: Sender<OnlineRequest>,
    statuses: Receiver<LichessStatus>,
}

impl Online {
    /// Starts the thread; it first checks a saved sign-in.
    pub fn start(http: Arc<dyn Http>, secrets: Box<dyn Secrets>, port: u16) -> Online {
        let (requests, inbox) = mpsc::channel();
        let (out, statuses) = mpsc::channel();
        let worker = Worker {
            http,
            secrets,
            port,
            out,
            sign_in: None,
        };
        if let Err(e) = std::thread::Builder::new()
            .name("lichess".into())
            .spawn(move || worker.run(inbox))
        {
            eprintln!("Lichess: no thread: {e}");
        }
        Online { requests, statuses }
    }

    pub fn send(&self, request: OnlineRequest) {
        let _ = self.requests.send(request);
    }

    /// The next status, if any; never blocks.
    pub fn poll(&self) -> Option<LichessStatus> {
        self.statuses.try_recv().ok()
    }
}

/// What a saved token turned out to be.
enum Saved {
    SignedIn,
    /// None, or no longer valid (then forgotten).
    None,
    /// Lichess could not tell.
    Unknown,
}

struct Worker {
    http: Arc<dyn Http>,
    secrets: Box<dyn Secrets>,
    port: u16,
    out: Sender<LichessStatus>,
    sign_in: Option<SignIn>,
}

impl Worker {
    fn say(&self, status: LichessStatus) {
        let _ = self.out.send(status);
    }

    fn run(mut self, inbox: Receiver<OnlineRequest>) {
        if let Saved::None = self.check_saved() {
            self.say(LichessStatus::SignedOut);
        }
        loop {
            // While a sign-in is open, browsers are served between requests.
            let request = if self.sign_in.is_some() {
                match inbox.try_recv() {
                    Ok(r) => Some(r),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => return,
                }
            } else {
                match inbox.recv() {
                    Ok(r) => Some(r),
                    Err(_) => return,
                }
            };
            if let Some(request) = request {
                self.handle(request);
            }
            self.serve();
        }
    }

    /// Checks the saved token with Lichess, and says where things stand (except when there
    /// is none).
    fn check_saved(&mut self) -> Saved {
        let Some(token) = self.secrets.get(TOKEN_KEY) else {
            return Saved::None;
        };
        self.say(LichessStatus::Checking);
        match lichess::account(self.http.as_ref(), &token) {
            Ok(account) => {
                self.say(LichessStatus::SignedIn {
                    user: account.username,
                });
                Saved::SignedIn
            }
            Err(Error::Unauthorized) => {
                eprintln!("Lichess: the saved sign-in is no longer valid");
                if let Err(e) = self.secrets.remove(TOKEN_KEY) {
                    eprintln!("Lichess: could not forget the token: {e}");
                }
                Saved::None
            }
            Err(e) => {
                eprintln!("Lichess: {e}");
                self.say(LichessStatus::Failed(Failure::Unreachable));
                Saved::Unknown
            }
        }
    }

    fn handle(&mut self, request: OnlineRequest) {
        match request {
            OnlineRequest::SignIn => {
                if self.sign_in.is_some() {
                    return;
                }
                match self.check_saved() {
                    Saved::SignedIn | Saved::Unknown => return,
                    Saved::None => {}
                }
                let Some(ip) = signin::local_ip() else {
                    self.say(LichessStatus::Failed(Failure::NoNetwork));
                    return;
                };
                match SignIn::start(ip, self.port) {
                    Ok(sign_in) => {
                        eprintln!(
                            "Lichess: scan the code on the screen, or open {}",
                            sign_in.address()
                        );
                        self.say(LichessStatus::Waiting {
                            qr_text: sign_in.qr_text(),
                            address: sign_in.address(),
                        });
                        self.sign_in = Some(sign_in);
                    }
                    Err(e) => self.say(LichessStatus::Failed(Failure::Other(format!(
                        "Cannot listen on port {}: {e}",
                        self.port
                    )))),
                }
            }
            OnlineRequest::CancelSignIn => {
                if self.sign_in.take().is_some() {
                    self.say(LichessStatus::SignedOut);
                }
            }
            OnlineRequest::SignOut => {
                if let Some(token) = self.secrets.get(TOKEN_KEY) {
                    if let Err(e) = lichess::revoke(self.http.as_ref(), &token) {
                        eprintln!("Lichess: could not revoke the token: {e}");
                    }
                    if let Err(e) = self.secrets.remove(TOKEN_KEY) {
                        eprintln!("Lichess: could not forget the token: {e}");
                    }
                }
                eprintln!("Lichess: signed out");
                self.say(LichessStatus::SignedOut);
            }
        }
    }

    /// Serves the phone's browser for a moment, and keeps the token once Lichess granted it.
    fn serve(&mut self) {
        let Some(sign_in) = self.sign_in.as_mut() else {
            return;
        };
        let Some(result) = sign_in.serve(self.http.as_ref(), Duration::from_millis(200)) else {
            return;
        };
        self.sign_in = None;
        let status = match result {
            Ok(signed) => match self.secrets.set(TOKEN_KEY, &signed.token) {
                Ok(()) => {
                    eprintln!("Lichess: signed in as {}", signed.account.username);
                    LichessStatus::SignedIn {
                        user: signed.account.username,
                    }
                }
                Err(e) => LichessStatus::Failed(Failure::Other(format!(
                    "Could not keep the sign-in: {e}"
                ))),
            },
            Err(Error::Denied) => LichessStatus::Failed(Failure::Denied),
            Err(Error::Io(e)) => {
                eprintln!("Lichess: {e}");
                LichessStatus::Failed(Failure::Unreachable)
            }
            Err(e) => LichessStatus::Failed(Failure::Other(e.to_string())),
        };
        self.say(status);
    }
}
