//! Runs an engine on its own thread (on the board: the second core).

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use shakmaty::Chess;

use crate::{Engine, Limits, SearchResult, StopFlag};

/// A finished search.
#[derive(Clone, Debug)]
pub struct Reply {
    /// The id given to [`EngineWorker::search`].
    pub id: u64,
    /// `None` when there was no legal move or the search was cancelled before any result.
    pub result: Option<SearchResult>,
}

enum Request {
    Search(Box<Search>),
    NewGame,
    SetOption { name: String, value: String },
}

/// A search to run.
struct Search {
    id: u64,
    position: Chess,
    history: Vec<Chess>,
    limits: Limits,
    /// Raised with the stop flag by [`EngineWorker::move_now`]: the result is wanted.
    hurry: StopFlag,
}

/// An engine running on its own thread.
#[derive(Debug)]
pub struct EngineWorker {
    requests: Sender<Request>,
    /// The current search's stop flag and hurry flag.
    current: Option<(StopFlag, StopFlag)>,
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
        let hurry = StopFlag::default();
        self.current = Some((limits.stop.clone(), hurry.clone()));
        // A send error means the thread is gone; there is nobody left to reply.
        let _ = self.requests.send(Request::Search(Box::new(Search {
            id,
            position,
            history,
            limits,
            hurry,
        })));
    }

    /// Cancels the current search.
    pub fn cancel(&mut self) {
        if let Some((stop, _)) = self.current.take() {
            stop.stop();
        }
    }

    /// The current search stops and replies at once with what it found. An engine that has
    /// nothing yet (a historical machine stopped mid-thought) searches again in full: a move
    /// still comes, never a resignation.
    pub fn move_now(&mut self) {
        if let Some((stop, hurry)) = &self.current {
            hurry.stop();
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
            Request::SetOption { name, value } => engine.set_option(&name, &value),
            Request::Search(search) => {
                let Search {
                    id,
                    position,
                    history,
                    limits,
                    hurry,
                } = *search;
                let started = Instant::now();
                let mut result = engine.go(&position, &history, &limits);
                while started.elapsed() < min_time && !limits.stop.is_stopped() {
                    thread::sleep(Duration::from_millis(10));
                }
                if hurry.is_stopped() && result.is_none() {
                    let again = Limits {
                        stop: StopFlag::default(),
                        ..limits.clone()
                    };
                    result = engine.go(&position, &history, &again);
                } else if limits.stop.is_stopped() && !hurry.is_stopped() {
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

    /// Thinks until stopped, then plays its first legal move, or (`empty_when_stopped`) gives
    /// nothing, as a historical machine stopped before it chose.
    struct Slow {
        empty_when_stopped: bool,
    }

    impl Engine for Slow {
        fn name(&self) -> &str {
            "Slow"
        }

        fn go(&mut self, position: &Chess, _: &[Chess], limits: &Limits) -> Option<SearchResult> {
            use shakmaty::Position;
            let started = Instant::now();
            while !limits.stop.is_stopped() && started.elapsed() < Duration::from_millis(300) {
                thread::sleep(Duration::from_millis(5));
            }
            if limits.stop.is_stopped() && self.empty_when_stopped {
                return None;
            }
            Some(SearchResult {
                best: position.legal_moves()[0],
                ponder: None,
                score: None,
            })
        }
    }

    fn slow_search(empty_when_stopped: bool) -> (EngineWorker, Receiver<Reply>) {
        let (tx, rx) = mpsc::channel();
        let mut worker =
            EngineWorker::spawn(Box::new(Slow { empty_when_stopped }), tx, Duration::ZERO)
                .expect("thread");
        let limits = Limits {
            movetime: Some(Duration::from_secs(60)),
            ..Limits::default()
        };
        worker.search(7, Chess::default(), vec![Chess::default()], limits);
        thread::sleep(Duration::from_millis(20));
        (worker, rx)
    }

    #[test]
    fn move_now_replies_at_once_and_cancel_never() {
        let (mut worker, rx) = slow_search(false);
        let asked = Instant::now();
        worker.move_now();
        let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
        assert_eq!(reply.id, 7);
        assert!(reply.result.is_some());
        assert!(asked.elapsed() < Duration::from_millis(250), "at once");

        let (mut worker, rx) = slow_search(false);
        worker.cancel();
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
    }

    /// An engine with nothing when stopped searches again: a move comes, not a resignation.
    #[test]
    fn move_now_never_makes_an_engine_resign() {
        let (mut worker, rx) = slow_search(true);
        worker.move_now();
        let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
        assert!(reply.result.is_some());
    }
}
