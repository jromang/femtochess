//! Runs an engine on its own thread (on the board: the second core), built there or before.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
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

/// Why an engine to be built on its thread never was: the thread ended first.
const ENDED: &str = "the engine's thread ended";

/// A search to run.
struct Search {
    id: u64,
    position: Chess,
    history: Vec<Chess>,
    limits: Limits,
}

/// What builds an engine on its worker's thread: the engine, or why it could not be built. The
/// flag is raised when the worker is closed meanwhile: an engine that can give up its
/// construction (Maia between two of its weights' reads) may.
pub type Make = Box<dyn FnOnce(&StopFlag) -> Result<Box<dyn Engine>, String> + Send>;

/// An engine running on its own thread.
#[derive(Debug)]
pub struct EngineWorker {
    requests: Sender<Request>,
    current: Option<StopFlag>,
    name: String,
    /// The engine's name and the time it took once built on the thread, or why it was not:
    /// until it is read.
    built: Option<Receiver<Result<(String, Duration), String>>>,
    /// Raised to have the engine being built on the thread give up.
    building: StopFlag,
    thread: Option<JoinHandle<()>>,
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
            built: None,
            building: StopFlag::default(),
            thread: Some(thread),
        })
    }

    /// As [`EngineWorker::spawn_on`], the engine built by `make` on the thread itself: an engine
    /// whose construction needs that thread's stack (Gaia builds its search's data on the stack),
    /// or whose memory must only be taken once the engine before it has given its own back. It
    /// returns at once: the requests made meanwhile wait for the engine, and
    /// [`EngineWorker::wait_built`] waits for it. An engine that cannot be built ends the thread:
    /// its requests go unanswered.
    pub fn build_on(
        make: Make,
        replies: Sender<Reply>,
        min_time: Duration,
        start: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>,
    ) -> std::io::Result<EngineWorker> {
        let (requests, inbox) = mpsc::channel();
        let (told, built) = mpsc::channel();
        let building = StopFlag::default();
        let given_up = building.clone();
        let thread = start(Box::new(move || {
            let started = Instant::now();
            match make(&given_up) {
                Ok(mut engine) => {
                    let _ = told.send(Ok((engine.name().to_string(), started.elapsed())));
                    serve(engine.as_mut(), &inbox, &replies, min_time);
                }
                Err(e) => {
                    let _ = told.send(Err(e));
                }
            }
        }))?;
        Ok(EngineWorker {
            requests,
            current: None,
            name: String::new(),
            built: Some(built),
            building,
            thread: Some(thread),
        })
    }

    /// Waits for the engine to be built on the thread ([`EngineWorker::build_on`]): its name,
    /// or why it could not be built. At once for an engine built before.
    pub fn wait_built(&mut self) -> Result<&str, String> {
        if let Some(built) = self.built.take() {
            let outcome = built.recv().unwrap_or_else(|_| Err(ENDED.into()));
            self.name = outcome?.0;
        }
        Ok(&self.name)
    }

    /// The engine built on the thread, without waiting: the time its construction took, or why
    /// it could not be built, once (`None` before, and after).
    pub fn try_built(&mut self) -> Option<Result<Duration, String>> {
        let outcome = match self.built.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(ENDED.into()),
            Ok(outcome) => outcome,
        };
        self.built = None;
        Some(outcome.map(|(name, took)| {
            self.name = name;
            took
        }))
    }

    /// The engine's name; empty while it is being built ([`EngineWorker::wait_built`]).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Stops the engine and waits for its thread to end: the engine is dropped, its memory given
    /// back, before this returns (a search stops within its engine's time to stop; an engine
    /// being built gives up if it can, else is built first). Dropping the worker only asks the
    /// thread to end.
    pub fn close(mut self) {
        self.building.stop();
        self.cancel();
        // No more requests: the thread ends after the one it serves.
        drop(std::mem::replace(&mut self.requests, mpsc::channel().0));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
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
    fn soon(mut done: impl FnMut() -> bool) -> bool {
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

    /// An engine built on the worker's thread: built there, its requests made meanwhile answered
    /// once it is; closed, it is gone (its memory given back) when `close` returns.
    #[test]
    fn an_engine_built_on_its_thread_is_gone_once_closed() {
        let (tx, rx) = mpsc::channel();
        let built_on = Arc::new(std::sync::Mutex::new(None));
        let dropped = Arc::new(AtomicBool::new(false));
        let (on, gone) = (built_on.clone(), dropped.clone());
        let make: Make = Box::new(move |_stop| {
            if let Ok(mut name) = on.lock() {
                *name = thread::current().name().map(str::to_string);
            }
            thread::sleep(Duration::from_millis(50));
            Ok(Box::new(Busy {
                engine: Provisional::new(3),
                idled: Arc::new(AtomicUsize::new(0)),
                dropped: gone,
            }))
        });
        let mut worker = EngineWorker::build_on(make, tx, Duration::ZERO, |run| {
            thread::Builder::new()
                .name("big engine".into())
                .stack_size(256 * 1024)
                .spawn(run)
        })
        .expect("thread");
        assert_eq!(worker.name(), "", "not built yet");
        worker.search(
            9,
            Chess::default(),
            vec![Chess::default()],
            Limits::default(),
        );
        assert_eq!(worker.wait_built(), Ok("busy"));
        let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
        assert_eq!(reply.id, 9);
        let name = built_on.lock().map(|n| n.clone()).unwrap_or_default();
        assert_eq!(name.as_deref(), Some("big engine"));
        worker.close();
        assert!(dropped.load(Ordering::Relaxed), "gone before close returns");
    }

    /// An engine that cannot be built says why, waited for or not; one whose construction can be
    /// given up gives it up when its worker is closed.
    #[test]
    fn an_engine_not_built_says_why_or_gives_up() {
        let (tx, _rx) = mpsc::channel();
        let make: Make = Box::new(|_| Err("no weights".to_string()));
        let mut worker = EngineWorker::build_on(make, tx.clone(), Duration::ZERO, |run| {
            thread::Builder::new().spawn(run)
        })
        .expect("thread");
        assert_eq!(worker.wait_built(), Err("no weights".to_string()));
        let make: Make = Box::new(|_| Err("no network".to_string()));
        let mut worker = EngineWorker::build_on(make, tx.clone(), Duration::ZERO, |run| {
            thread::Builder::new().spawn(run)
        })
        .expect("thread");
        let mut outcome = None;
        assert!(soon(|| {
            outcome = worker.try_built();
            outcome.is_some()
        }));
        assert_eq!(outcome, Some(Err("no network".to_string())));
        assert_eq!(worker.try_built(), None, "told once");
        // A long construction, given up when the worker is closed.
        let make: Make = Box::new(|stop| {
            let started = Instant::now();
            while !stop.is_stopped() && started.elapsed() < Duration::from_secs(30) {
                thread::sleep(Duration::from_millis(1));
            }
            Err("given up".to_string())
        });
        let worker = EngineWorker::build_on(make, tx, Duration::ZERO, |run| {
            thread::Builder::new().spawn(run)
        })
        .expect("thread");
        let closing = Instant::now();
        worker.close();
        assert!(closing.elapsed() < Duration::from_secs(5));
    }
}
