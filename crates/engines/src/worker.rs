//! Runs an engine on its own thread (on the board: the second core).

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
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
        engine: Box<dyn Engine>,
        replies: Sender<Reply>,
        min_time: Duration,
    ) -> std::io::Result<EngineWorker> {
        EngineWorker::spawn_on(engine, replies, min_time, |run| {
            thread::Builder::new().name("engine".into()).spawn(run)
        })
    }

    /// As [`EngineWorker::spawn`], on the thread `start` starts: a board gives it its stack size
    /// and its core.
    pub fn spawn_on(
        mut engine: Box<dyn Engine>,
        replies: Sender<Reply>,
        min_time: Duration,
        start: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>,
    ) -> std::io::Result<EngineWorker> {
        let name = engine.name().to_string();
        let (requests, inbox) = mpsc::channel();
        let thread = start(Box::new(move || {
            serve(engine.as_mut(), &inbox, &replies, min_time)
        }))?;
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

/// Answers the requests until the worker is dropped; between two, the engine works in the
/// background as long as it wants to ([`Engine::idle`]).
fn serve(
    engine: &mut dyn Engine,
    inbox: &Receiver<Request>,
    replies: &Sender<Reply>,
    min_time: Duration,
) {
    let mut idle = engine.idle();
    loop {
        let request = match idle {
            None => inbox.recv().ok(),
            Some(wait) => match inbox.recv_timeout(wait) {
                Ok(request) => Some(request),
                Err(RecvTimeoutError::Timeout) => {
                    idle = engine.idle();
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => None,
            },
        };
        let Some(request) = request else {
            return;
        };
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
                if !limits.stop.is_stopped() && replies.send(Reply { id, result }).is_err() {
                    return;
                }
            }
        }
        idle = engine.idle();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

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

    /// Notes the thread its searches run on.
    struct Where {
        engine: Provisional,
        thread: Arc<std::sync::Mutex<Option<String>>>,
    }

    impl Engine for Where {
        fn name(&self) -> &str {
            "where"
        }

        fn go(
            &mut self,
            position: &Chess,
            history: &[Chess],
            limits: &Limits,
        ) -> Option<SearchResult> {
            if let Ok(mut name) = self.thread.lock() {
                *name = thread::current().name().map(str::to_string);
            }
            self.engine.go(position, history, limits)
        }
    }

    /// A board starts the engine's thread its own way (its stack, its core).
    #[test]
    fn the_engine_runs_on_the_thread_the_board_starts() {
        let (tx, rx) = mpsc::channel();
        let thread = Arc::new(std::sync::Mutex::new(None));
        let engine = Where {
            engine: Provisional::new(3),
            thread: thread.clone(),
        };
        let mut worker = EngineWorker::spawn_on(Box::new(engine), tx, Duration::ZERO, |run| {
            thread::Builder::new()
                .name("second core".into())
                .stack_size(64 * 1024)
                .spawn(run)
        })
        .expect("thread");
        worker.search(
            1,
            Chess::default(),
            vec![Chess::default()],
            Limits::default(),
        );
        let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
        assert!(reply.result.is_some());
        let name = thread.lock().map(|n| n.clone()).unwrap_or_default();
        assert_eq!(name.as_deref(), Some("second core"));
    }

    /// An engine with work of its own between two requests (a vintage machine switched on):
    /// it counts the moments it is given, and tells when it is dropped.
    struct Busy {
        engine: Provisional,
        idled: Arc<AtomicUsize>,
        dropped: Arc<AtomicBool>,
    }

    impl Engine for Busy {
        fn name(&self) -> &str {
            "busy"
        }

        fn idle(&mut self) -> Option<Duration> {
            self.idled.fetch_add(1, Ordering::Relaxed);
            Some(Duration::from_millis(1))
        }

        fn go(
            &mut self,
            position: &Chess,
            history: &[Chess],
            limits: &Limits,
        ) -> Option<SearchResult> {
            self.engine.go(position, history, limits)
        }
    }

    impl Drop for Busy {
        fn drop(&mut self) {
            self.dropped.store(true, Ordering::Relaxed);
        }
    }

    /// Waits up to five seconds for `done`.
    fn soon(done: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if done() {
                return true;
            }
            thread::sleep(Duration::from_millis(1));
        }
        false
    }

    #[test]
    fn the_engine_works_between_requests_until_the_worker_is_dropped() {
        let (tx, rx) = mpsc::channel();
        let idled = Arc::new(AtomicUsize::new(0));
        let dropped = Arc::new(AtomicBool::new(false));
        let busy = Busy {
            engine: Provisional::new(3),
            idled: idled.clone(),
            dropped: dropped.clone(),
        };
        let mut worker = EngineWorker::spawn(Box::new(busy), tx, Duration::ZERO).expect("thread");
        assert!(soon(|| idled.load(Ordering::Relaxed) > 10));
        // A request still answered at once, and the engine back to its own work after it.
        worker.search(
            7,
            Chess::default(),
            vec![Chess::default()],
            Limits::default(),
        );
        let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
        assert_eq!(reply.id, 7);
        let before = idled.load(Ordering::Relaxed);
        assert!(soon(|| idled.load(Ordering::Relaxed) > before + 10));
        // The worker dropped: its thread ends, and the engine with it.
        drop(worker);
        assert!(soon(|| dropped.load(Ordering::Relaxed)));
    }
}
