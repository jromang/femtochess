//! Runs an engine on its own thread (on the board: the second core), built there or before.

use std::error::Error;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use log::warn;
use shakmaty::{Chess, Color, Move};

use crate::{Analysis, Engine, EngineError, Limits, SearchResult, StopFlag};

/// A finished search. Whoever asks chooses what identifies a request (`Id`), as for
/// [`EngineWorker`].
#[derive(Clone, Debug)]
pub struct Reply<Id = u64> {
    /// The id given to [`EngineWorker::search`].
    pub id: Id,
    /// `None` when there was no legal move, when the engine gives up, and for a game taken up.
    pub result: Result<Option<SearchResult>, EngineError>,
    /// The engine that answered: one of a computer of the network may have been replaced by the
    /// device's own.
    pub engine: String,
}

/// An analysis's news.
#[derive(Clone, Debug)]
pub struct Info<Id = u64> {
    /// The id given to [`EngineWorker::analyze`] (or [`EngineWorker::search_reporting`]).
    pub id: Id,
    pub analysis: Analysis,
}

/// A human-like engine's policy ([`Engine::policy`]): the moves players play, with their
/// probabilities.
#[derive(Clone, Debug)]
pub struct Policy<Id = u64> {
    /// The id given to [`EngineWorker::policy`].
    pub id: Id,
    /// `None` from an engine without a policy.
    pub moves: Option<Vec<(Move, f32)>>,
}

enum Request<Id> {
    /// A search, telling what it sees to the sender if there is one.
    Search(Box<Search<Id>>, Option<Sender<Info<Id>>>),
    Analyze(Box<Search<Id>>, usize, Box<dyn FnMut(Info<Id>) + Send>),
    Policy(Box<Search<Id>>, (u32, u32), Sender<Policy<Id>>),
    /// The engine takes up the game of this side.
    TakeUp(Box<Search<Id>>, Color),
    NewGame,
    SetOption {
        name: String,
        value: String,
    },
}

/// Why an engine was not built.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum BuildError {
    /// Its worker was closed meanwhile.
    #[error("given up")]
    GivenUp,
    /// It panicked.
    #[error("the engine's thread ended")]
    Ended,
    /// In the terms of what builds it.
    #[error(transparent)]
    Engine(#[from] Box<dyn Error + Send + Sync>),
}

impl BuildError {
    pub fn engine(cause: impl Into<Box<dyn Error + Send + Sync>>) -> BuildError {
        BuildError::Engine(cause.into())
    }
}

/// An engine built on its thread: its name, and the time it took.
type Built = (String, Duration);

/// A search to run.
struct Search<Id> {
    id: Id,
    position: Chess,
    history: Vec<Chess>,
    limits: Limits,
    /// Raised by [`EngineWorker::move_now`].
    hurry: StopFlag,
}

/// What builds an engine on its worker's thread: the engine, or why it could not be built. The
/// flag is raised when the worker is closed meanwhile: an engine that can give up its
/// construction (Maia between two of its weights' reads) may.
pub type Make = Box<dyn FnOnce(&StopFlag) -> Result<Box<dyn Engine>, BuildError> + Send>;

/// An engine running on its own thread, asked by requests that each have an id.
#[derive(Debug)]
pub struct EngineWorker<Id = u64> {
    requests: Sender<Request<Id>>,
    /// The request in progress or waiting: its id, its stop flag and its "move now", until it
    /// is cancelled.
    current: Option<(Id, StopFlag, StopFlag)>,
    name: String,
    /// Once built on the thread, or why it was not: until it is read.
    built: Option<Receiver<Result<Built, BuildError>>>,
    /// Raised to have the engine being built on the thread give up.
    building: StopFlag,
    thread: Option<JoinHandle<()>>,
}

impl<Id: Copy + Send + Sync + 'static> EngineWorker<Id> {
    /// The engine served on the thread `start` starts: a board gives it its stack size and its
    /// core. Its replies go to `replies`.
    pub fn spawn_on(
        mut engine: Box<dyn Engine>,
        replies: Sender<Reply<Id>>,
        start: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>,
    ) -> std::io::Result<EngineWorker<Id>> {
        let name = engine.name().to_string();
        let (requests, inbox) = mpsc::channel();
        let thread = start(Box::new(move || {
            serve(engine.as_mut(), &inbox, &replies);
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
        replies: Sender<Reply<Id>>,
        start: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>,
    ) -> std::io::Result<EngineWorker<Id>> {
        let (requests, inbox) = mpsc::channel();
        let (told, built) = mpsc::channel();
        let building = StopFlag::default();
        let given_up = building.clone();
        let thread = start(Box::new(move || {
            let started = Instant::now();
            // Whoever closed the worker meanwhile does not wait for the outcome.
            match make(&given_up) {
                Ok(mut engine) => {
                    let _ = told.send(Ok((engine.name().to_string(), started.elapsed())));
                    serve(engine.as_mut(), &inbox, &replies);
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
    pub fn wait_built(&mut self) -> Result<&str, BuildError> {
        if let Some(built) = self.built.take() {
            let outcome = built.recv().unwrap_or_else(|_| Err(BuildError::Ended));
            self.name = outcome?.0;
        }
        Ok(&self.name)
    }

    /// The engine built on the thread, without waiting: the time its construction took, or why
    /// it could not be built, once (`None` before, and after).
    pub fn try_built(&mut self) -> Option<Result<Duration, BuildError>> {
        let outcome = match self.built.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(BuildError::Ended),
            Ok(outcome) => outcome,
        };
        self.built = None;
        Some(outcome.map(|(name, took)| {
            self.name = name;
            took
        }))
    }

    /// Whether the engine is still being built on the thread, as far as was read
    /// ([`EngineWorker::try_built`]).
    pub fn is_building(&self) -> bool {
        self.built.is_some()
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
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            warn!("engine {:?}: its thread panicked", self.name);
        }
    }

    /// Hands a request to the thread.
    fn ask(&self, request: Request<Id>) {
        if self.requests.send(request).is_err() {
            warn!(
                "engine {:?}: its thread has ended, a request goes unanswered",
                self.name
            );
        }
    }

    /// Starts a search within `limits` (their stop flag is the worker's own), cancelling the
    /// previous one.
    pub fn search(&mut self, id: Id, position: Chess, history: Vec<Chess>, limits: Limits) {
        let search = self.start(id, position, history, limits);
        self.ask(Request::Search(search, None));
    }

    /// As [`EngineWorker::search`], the engine telling what it sees as it goes deeper to `infos`
    /// ([`Engine::go_reporting`]), with the same id: the search is the same, its reply too.
    pub fn search_reporting(
        &mut self,
        id: Id,
        position: Chess,
        history: Vec<Chess>,
        limits: Limits,
        infos: Sender<Info<Id>>,
    ) {
        let search = self.start(id, position, history, limits);
        self.ask(Request::Search(search, Some(infos)));
    }

    /// Has the engine take up the game `history`, which it did not play so far, with `side` its own
    /// ([`Engine::take_up`]): a reply without a move says that it has, or why it cannot. Cancels the
    /// previous request.
    pub fn take_up(&mut self, id: Id, history: Vec<Chess>, side: Color, limits: Limits) {
        let position = history.last().cloned().unwrap_or_default();
        let search = self.start(id, position, history, limits);
        self.ask(Request::TakeUp(search, side));
    }

    /// The moves players rated `rating` play in `position` against `opponent`'s rating, with
    /// their probabilities ([`Engine::policy`]): the reply goes to `replies`, with `id`, unless
    /// the request is cancelled first. Cancels the previous search or analysis.
    pub fn policy(
        &mut self,
        id: Id,
        position: Chess,
        history: Vec<Chess>,
        ratings: (u32, u32),
        replies: Sender<Policy<Id>>,
    ) {
        let search = self.start(id, position, history, Limits::default());
        self.ask(Request::Policy(search, ratings, replies));
    }

    /// The previous request cancelled, the next one's, with a stop flag of its own.
    fn start(
        &mut self,
        id: Id,
        position: Chess,
        history: Vec<Chess>,
        limits: Limits,
    ) -> Box<Search<Id>> {
        self.cancel();
        let limits = Limits {
            stop: StopFlag::default(),
            ..limits
        };
        let hurry = StopFlag::default();
        self.current = Some((id, limits.stop.clone(), hurry.clone()));
        Box::new(Search {
            id,
            position,
            history,
            limits,
            hurry,
        })
    }

    /// The current search is to give its move now: what it found so far, or what the engine makes
    /// of it ([`Engine::hurried_by`]). An engine that found nothing yet searches on, in full: a
    /// move still comes.
    pub fn move_now(&self) {
        if let Some((_, _, hurry)) = &self.current {
            hurry.stop();
        }
    }

    /// The id of the last search, analysis or policy asked for, until it is cancelled (it may be
    /// over): another request in its place, or a cancel, and it is no longer the worker's.
    pub fn current_id(&self) -> Option<Id> {
        self.current.as_ref().map(|(id, _, _)| *id)
    }

    /// Sets an engine option (applied between searches).
    pub fn set_option(&mut self, name: &str, value: &str) {
        self.ask(Request::SetOption {
            name: name.to_string(),
            value: value.to_string(),
        });
    }

    /// Analyses `position` (until stopped, with infinite `limits`), its `lines` best lines:
    /// the news go to `infos`, no reply comes. Cancels the previous search or analysis.
    pub fn analyze(
        &mut self,
        id: Id,
        position: Chess,
        history: Vec<Chess>,
        limits: Limits,
        lines: usize,
        infos: Sender<Info<Id>>,
    ) {
        self.analyze_with(id, position, history, limits, lines, move |info| {
            // Nobody reads the analysis any more: its stop comes.
            let _ = infos.send(info);
        });
    }

    /// Like `analyze`, with a non-blocking receiver on the engine thread.
    /// A slow display can replace its last frame instead of queuing every depth.
    pub fn analyze_with(
        &mut self,
        id: Id,
        position: Chess,
        history: Vec<Chess>,
        limits: Limits,
        lines: usize,
        report: impl FnMut(Info<Id>) + Send + 'static,
    ) {
        let search = self.start(id, position, history, limits);
        self.ask(Request::Analyze(search, lines.max(1), Box::new(report)));
    }

    /// Tells the engine a new game starts.
    pub fn new_game(&mut self) {
        self.cancel();
        self.ask(Request::NewGame);
    }
}

impl<Id> EngineWorker<Id> {
    /// Cancels the current search.
    pub fn cancel(&mut self) {
        if let Some((_, stop, _)) = self.current.take() {
            stop.stop();
        }
    }
}

impl<Id> Drop for EngineWorker<Id> {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// The engine's reply once it has taken up a game, or failed to; `None` if it was stopped.
fn taken_up<Id: Copy>(
    engine: &mut dyn Engine,
    search: &Search<Id>,
    side: Color,
) -> Option<Reply<Id>> {
    let result = engine.take_up(&search.history, side, &search.limits);
    (!search.limits.stop.is_stopped()).then(|| Reply {
        id: search.id,
        result: result.map(|()| None),
        engine: engine.name().to_string(),
    })
}

/// Answers the requests until the worker is dropped; between two, the engine works in the
/// background as long as it wants to ([`Engine::idle`]).
fn serve<Id: Copy + Send + Sync>(
    engine: &mut dyn Engine,
    inbox: &Receiver<Request<Id>>,
    replies: &Sender<Reply<Id>>,
) {
    while let Some(request) = next_request(engine, inbox) {
        match request {
            Request::NewGame => engine.new_game(),
            Request::Analyze(search, lines, mut report_info) => {
                let Search {
                    id,
                    position,
                    history,
                    limits,
                    ..
                } = *search;
                let mut report = |analysis: Analysis| {
                    if !limits.stop.is_stopped() {
                        report_info(Info { id, analysis });
                    }
                };
                engine.analyze(&position, &history, &limits, lines, &mut report);
            }
            Request::SetOption { name, value } => engine.set_option(&name, &value),
            Request::TakeUp(search, side) => {
                if let Some(reply) = taken_up(engine, &search, side)
                    && replies.send(reply).is_err()
                {
                    return;
                }
            }
            Request::Policy(search, (rating, opponent), replies) => {
                let Search {
                    id,
                    position,
                    history,
                    limits,
                    ..
                } = *search;
                let moves = engine.policy(&position, &history, rating, opponent, &limits.stop);
                // Nobody reading the policies any more is no reason to stop the searches.
                if !limits.stop.is_stopped() {
                    let _ = replies.send(Policy { id, moves });
                }
            }
            Request::Search(search, infos) => {
                let Search {
                    id,
                    position,
                    history,
                    limits,
                    hurry,
                } = *search;
                let stop = limits.stop.clone();
                let mut report = infos.map(|infos| {
                    let stop = stop.clone();
                    move |analysis: Analysis| {
                        if !stop.is_stopped() {
                            // Nobody reading its lines, the search still owes its reply.
                            let _ = infos.send(Info { id, analysis });
                        }
                    }
                });
                let mut find = |engine: &mut dyn Engine, limits: &Limits| match report.as_mut() {
                    Some(report) => engine.go_reporting(&position, &history, limits, report),
                    None => engine.go(&position, &history, limits),
                };
                let hurried = Limits {
                    stop: if engine.hurried_by(&hurry) {
                        stop.clone()
                    } else {
                        stop.or(&hurry)
                    },
                    ..limits.clone()
                };
                let mut result = find(engine, &hurried);
                if result.is_none() && hurry.is_stopped() && !stop.is_stopped() {
                    engine.hurried_by(&StopFlag::default());
                    result = find(engine, &limits);
                }
                if !stop.is_stopped() {
                    let result = match (result, engine.failure()) {
                        (None, Some(failure)) => Err(failure),
                        (result, _) => Ok(result),
                    };
                    let engine = engine.name().to_string();
                    if replies.send(Reply { id, result, engine }).is_err() {
                        return;
                    }
                }
            }
        }
    }
}

/// The next request, the engine at work in the background meanwhile; `None` once the worker is
/// dropped.
fn next_request<Id>(engine: &mut dyn Engine, inbox: &Receiver<Request<Id>>) -> Option<Request<Id>> {
    loop {
        let Some(wait) = engine.idle() else {
            return inbox.recv().ok();
        };
        match inbox.recv_timeout(wait) {
            Ok(request) => return Some(request),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread;

    use super::*;
    use crate::provisional::Provisional;

    fn spawn<Id: Copy + Send + Sync + 'static>(
        engine: Box<dyn Engine>,
        replies: Sender<Reply<Id>>,
    ) -> std::io::Result<EngineWorker<Id>> {
        EngineWorker::spawn_on(engine, replies, |run| thread::Builder::new().spawn(run))
    }

    #[test]
    fn replies_with_the_request_id() {
        let (tx, rx) = mpsc::channel();
        let mut worker = spawn(Box::new(Provisional::new(3)), tx).expect("thread");
        worker.search(
            42,
            Chess::default(),
            vec![Chess::default()],
            Limits::default(),
        );
        let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
        assert_eq!(reply.id, 42);
        assert!(matches!(reply.result, Ok(Some(_))));
    }

    /// Notes the thread its searches run on.
    struct Where {
        engine: Provisional,
        thread: Arc<std::sync::Mutex<Option<String>>>,
    }

    impl Engine for Where {
        fn name(&self) -> &'static str {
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

    /// Thinks until it is stopped; then gives a move, or none (`empty`) as an engine stopped
    /// before it found one. One that `presses` looks at "move now" itself.
    struct Slow {
        empty: bool,
        presses: Option<StopFlag>,
        searches: Arc<AtomicUsize>,
    }

    impl Engine for Slow {
        fn name(&self) -> &'static str {
            "slow"
        }

        fn hurried_by(&mut self, hurry: &StopFlag) -> bool {
            let presses = self.presses.is_some();
            self.presses = presses.then(|| hurry.clone());
            presses
        }

        fn go(&mut self, position: &Chess, _: &[Chess], limits: &Limits) -> Option<SearchResult> {
            use shakmaty::Position;
            let first = self.searches.fetch_add(1, Ordering::Relaxed) == 0;
            let pressed = || self.presses.as_ref().is_some_and(StopFlag::is_stopped);
            let started = Instant::now();
            while first
                && !limits.stop.is_stopped()
                && !pressed()
                && started.elapsed() < Duration::from_secs(20)
            {
                thread::sleep(Duration::from_millis(5));
            }
            (!(first && self.empty)).then(|| SearchResult {
                best: position.legal_moves()[0],
                ponder: None,
                score: None,
            })
        }
    }

    /// "Move now": the move found so far comes at once; from an engine that has its own way too;
    /// one that has found nothing searches again. A cancelled search still gives none.
    #[test]
    fn move_now() {
        for (empty, presses, searches) in [(false, false, 1), (false, true, 1), (true, false, 2)] {
            let (tx, rx) = mpsc::channel();
            let count = Arc::new(AtomicUsize::new(0));
            let engine = Slow {
                empty,
                presses: presses.then(StopFlag::default),
                searches: count.clone(),
            };
            let mut worker = spawn(Box::new(engine), tx).expect("thread");
            worker.move_now();
            let ask = |worker: &mut EngineWorker, id| {
                let start = Chess::default();
                worker.search(id, start.clone(), vec![start], Limits::default());
            };
            ask(&mut worker, 7);
            assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
            worker.move_now();
            let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
            assert!(reply.id == 7 && matches!(reply.result, Ok(Some(_))));
            assert_eq!(count.load(Ordering::Relaxed), searches);
            count.store(0, Ordering::Relaxed);
            ask(&mut worker, 8);
            worker.cancel();
            worker.move_now();
            assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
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
        let mut worker = EngineWorker::spawn_on(Box::new(engine), tx, |run| {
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
        assert!(matches!(reply.result, Ok(Some(_))));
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
        fn name(&self) -> &'static str {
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
        let mut worker = spawn(Box::new(busy), tx).expect("thread");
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
        let mut worker = EngineWorker::build_on(make, tx, |run| {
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
        assert!(matches!(worker.wait_built(), Ok("busy")));
        let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
        assert_eq!(reply.id, 9);
        let name = built_on.lock().map(|n| n.clone()).unwrap_or_default();
        assert_eq!(name.as_deref(), Some("big engine"));
        worker.close();
        assert!(dropped.load(Ordering::Relaxed), "gone before close returns");
    }

    /// A human-like stand-in: its policy, the legal moves in turn, the first twice as likely; its
    /// searches tell their one line.
    struct Human(Provisional);

    impl Engine for Human {
        fn name(&self) -> &'static str {
            "human"
        }

        fn go(
            &mut self,
            position: &Chess,
            history: &[Chess],
            limits: &Limits,
        ) -> Option<SearchResult> {
            self.0.go(position, history, limits)
        }

        fn go_reporting(
            &mut self,
            position: &Chess,
            history: &[Chess],
            limits: &Limits,
            report: &mut (dyn FnMut(Analysis) + Send),
        ) -> Option<SearchResult> {
            let result = self.go(position, history, limits)?;
            report(Analysis {
                depth: 7,
                lines: vec![crate::Line {
                    score: Some(crate::Score::Centipawns(12)),
                    moves: vec![result.best],
                }],
            });
            Some(result)
        }

        fn policy(
            &mut self,
            position: &Chess,
            _history: &[Chess],
            rating: u32,
            opponent: u32,
            stop: &StopFlag,
        ) -> Option<Vec<(Move, f32)>> {
            if stop.is_stopped() || (rating, opponent) != (1500, 1800) {
                return None;
            }
            use shakmaty::Position;
            let moves = position.legal_moves();
            let total = moves.len() as f32 + 1.0;
            Some(
                moves
                    .iter()
                    .enumerate()
                    .map(|(i, &m)| (m, if i == 0 { 2.0 } else { 1.0 } / total))
                    .collect(),
            )
        }
    }

    /// A policy asked for comes back with its id; a search can tell what it sees, and replies
    /// as usual; the worker knows its request until it is replaced or cancelled.
    #[test]
    fn a_policy_and_a_search_that_reports() {
        let (tx, rx) = mpsc::channel();
        let mut worker = spawn(Box::new(Human(Provisional::new(3))), tx).expect("thread");
        let (policies, policy_rx) = mpsc::channel();
        worker.policy(
            5,
            Chess::default(),
            vec![Chess::default()],
            (1500, 1800),
            policies,
        );
        assert_eq!(worker.current_id(), Some(5));
        let policy = policy_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("a policy");
        assert_eq!(policy.id, 5);
        let moves = policy.moves.expect("its moves");
        assert_eq!(moves.len(), 20);
        assert!((moves.iter().map(|m| m.1).sum::<f32>() - 1.0).abs() < 1e-5);
        let (infos, info_rx) = mpsc::channel();
        worker.search_reporting(
            6,
            Chess::default(),
            vec![Chess::default()],
            Limits::default(),
            infos,
        );
        assert_eq!(worker.current_id(), Some(6), "the policy's place taken");
        let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
        let info = info_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("its line");
        assert_eq!((reply.id, info.id, info.analysis.depth), (6, 6, 7));
        assert_eq!(
            info.analysis.lines[0].moves,
            vec![reply.result.expect("no failure").expect("a move").best]
        );
        worker.cancel();
        assert_eq!(worker.current_id(), None);
    }

    /// Why a test's engine cannot be built.
    #[derive(Debug, PartialEq, Eq, thiserror::Error)]
    #[error("{0} missing")]
    struct Missing(&'static str);

    /// What `error` says is missing.
    fn missing(error: &BuildError) -> Option<&Missing> {
        match error {
            BuildError::Engine(cause) => cause.downcast_ref(),
            _ => None,
        }
    }

    /// An engine that cannot be built says why, waited for or not; one whose construction can be
    /// given up gives it up when its worker is closed.
    #[test]
    fn an_engine_not_built_says_why_or_gives_up() {
        let (tx, _rx) = mpsc::channel();
        let make: Make = Box::new(|_| Err(BuildError::engine(Missing("weights"))));
        let mut worker: EngineWorker =
            EngineWorker::build_on(make, tx.clone(), |run| thread::Builder::new().spawn(run))
                .expect("thread");
        let error = worker.wait_built().expect_err("no weights");
        assert_eq!(missing(&error), Some(&Missing("weights")));
        let make: Make = Box::new(|_| Err(BuildError::engine(Missing("network"))));
        let mut worker: EngineWorker =
            EngineWorker::build_on(make, tx.clone(), |run| thread::Builder::new().spawn(run))
                .expect("thread");
        let mut outcome = None;
        assert!(soon(|| {
            outcome = worker.try_built();
            outcome.is_some()
        }));
        let error = outcome.expect("told").expect_err("no network");
        assert_eq!(missing(&error), Some(&Missing("network")));
        assert!(worker.try_built().is_none(), "told once");
        // A long construction, given up when the worker is closed.
        let make: Make = Box::new(|stop| {
            let started = Instant::now();
            while !stop.is_stopped() && started.elapsed() < Duration::from_secs(30) {
                thread::sleep(Duration::from_millis(1));
            }
            Err(BuildError::GivenUp)
        });
        let worker = EngineWorker::build_on(make, tx, |run| thread::Builder::new().spawn(run))
            .expect("thread");
        let closing = Instant::now();
        worker.close();
        assert!(closing.elapsed() < Duration::from_secs(5));
    }

    /// A thread that ends before the engine is built: that is why, and what is asked of it next is
    /// logged as unanswered.
    #[test]
    fn a_thread_that_ended_is_told_and_logged() {
        let (tx, _rx) = mpsc::channel();
        let make: Make = Box::new(|_| Err(BuildError::GivenUp));
        // The thread never runs what it is given.
        let mut worker: EngineWorker = EngineWorker::build_on(make, tx, |run| {
            drop(run);
            thread::Builder::new().spawn(|| {})
        })
        .expect("thread");
        assert!(matches!(worker.wait_built(), Err(BuildError::Ended)));
        let ((), logged) = femtochess_test_support::warnings(|| worker.new_game());
        assert_eq!(logged.len(), 1, "{logged:?}");
    }
}
