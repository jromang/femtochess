//! Runs an engine on its own thread (on the board: the second core).

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use shakmaty::Chess;

use crate::{Analysis, Engine, Limits, SearchResult, StopFlag};

/// A finished search.
#[derive(Clone, Debug)]
pub struct Reply {
    /// The id given to [`EngineWorker::search`].
    pub id: u64,
    /// `None` when there was no legal move or the search was cancelled before any result.
    pub result: Option<SearchResult>,
}

/// An analysis's news.
#[derive(Clone, Debug)]
pub struct Info {
    /// The id given to [`EngineWorker::analyze`].
    pub id: u64,
    pub analysis: Analysis,
}

enum Request {
    Search(Box<Search>),
    Analyze(Box<Search>, usize, Sender<Info>),
    NewGame,
    SetOption { name: String, value: String },
}

/// A search to run.
struct Search {
    id: u64,
    position: Chess,
    history: Vec<Chess>,
    limits: Limits,
}

/// An engine running on its own thread.
#[derive(Debug)]
pub struct EngineWorker {
    requests: Sender<Request>,
    current: Option<StopFlag>,
    name: String,
    _thread: JoinHandle<()>,
}

impl EngineWorker {
    /// Starts the thread. Replies go to `replies`; none comes back sooner than `min_time`
    /// after the request, so that an instant engine still looks like it thinks.
    pub fn spawn(
        mut engine: Box<dyn Engine>,
        replies: Sender<Reply>,
        min_time: Duration,
    ) -> std::io::Result<EngineWorker> {
        let name = engine.name().to_string();
        let (requests, inbox) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("engine".into())
            .spawn(move || serve(engine.as_mut(), &inbox, &replies, min_time))?;
        Ok(EngineWorker {
            requests,
            current: None,
            name,
            _thread: thread,
        })
    }

    /// The engine's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Starts a search within `limits` (their stop flag is the worker's own), cancelling the
    /// previous one.
    pub fn search(&mut self, id: u64, position: Chess, history: Vec<Chess>, limits: Limits) {
        self.cancel();
        let limits = Limits {
            stop: StopFlag::default(),
            ..limits
        };
        self.current = Some(limits.stop.clone());
        // A send error means the thread is gone; there is nobody left to reply.
        let _ = self.requests.send(Request::Search(Box::new(Search {
            id,
            position,
            history,
            limits,
        })));
    }

    /// Cancels the current search.
    pub fn cancel(&mut self) {
        if let Some(stop) = self.current.take() {
            stop.stop();
        }
    }

    /// Sets an engine option (applied between searches).
    pub fn set_option(&mut self, name: &str, value: &str) {
        let _ = self.requests.send(Request::SetOption {
            name: name.to_string(),
            value: value.to_string(),
        });
    }

    /// Analyses `position` (until stopped, with infinite `limits`), its `lines` best lines:
    /// the news go to `infos`, no reply comes. Cancels the previous search or analysis.
    pub fn analyze(
        &mut self,
        id: u64,
        position: Chess,
        history: Vec<Chess>,
        limits: Limits,
        lines: usize,
        infos: Sender<Info>,
    ) {
        self.cancel();
        let limits = Limits {
            stop: StopFlag::default(),
            ..limits
        };
        self.current = Some(limits.stop.clone());
        let search = Search {
            id,
            position,
            history,
            limits,
        };
        let _ = self
            .requests
            .send(Request::Analyze(Box::new(search), lines.max(1), infos));
    }

    /// Tells the engine a new game starts.
    pub fn new_game(&mut self) {
        self.cancel();
        let _ = self.requests.send(Request::NewGame);
    }
}

impl Drop for EngineWorker {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn serve(
    engine: &mut dyn Engine,
    inbox: &Receiver<Request>,
    replies: &Sender<Reply>,
    min_time: Duration,
) {
    while let Ok(request) = inbox.recv() {
        match request {
            Request::NewGame => engine.new_game(),
            Request::Analyze(search, lines, infos) => {
                let Search {
                    id,
                    position,
                    history,
                    limits,
                } = *search;
                let mut report = |analysis: Analysis| {
                    if !limits.stop.is_stopped() {
                        let _ = infos.send(Info { id, analysis });
                    }
                };
                engine.analyze(&position, &history, &limits, lines, &mut report);
            }
            Request::SetOption { name, value } => engine.set_option(&name, &value),
            Request::Search(search) => {
                let Search {
                    id,
                    position,
                    history,
                    limits,
                } = *search;
                let started = Instant::now();
                let result = engine.go(&position, &history, &limits);
                while started.elapsed() < min_time && !limits.stop.is_stopped() {
                    thread::sleep(Duration::from_millis(10));
                }
                if limits.stop.is_stopped() {
                    continue;
                }
                if replies.send(Reply { id, result }).is_err() {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provisional::Provisional;

    #[test]
    fn replies_with_the_request_id() {
        let (tx, rx) = mpsc::channel();
        let mut worker =
            EngineWorker::spawn(Box::new(Provisional::new(3)), tx, Duration::ZERO).expect("thread");
        worker.search(
            42,
            Chess::default(),
            vec![Chess::default()],
            Limits::default(),
        );
        let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
        assert_eq!(reply.id, 42);
        assert!(reply.result.is_some());
    }
}
