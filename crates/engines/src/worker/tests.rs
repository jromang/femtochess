use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use super::*;
use crate::SearchResult;
use crate::polyglot::{Book, WithBook};
use crate::provisional::Provisional;

fn spawn<Id: Copy + Send + Sync + 'static>(
    engine: Box<dyn Engine>,
    replies: Sender<Reply<Id>>,
) -> std::io::Result<EngineWorker<Id>> {
    EngineWorker::spawn_on(engine, replies, |run| thread::Builder::new().spawn(run))
}

#[test]
fn a_worker_with_no_panel_refuses_input_even_after_an_open_request() {
    use crate::panel::{Action, Failure, Input};
    let (tx, _rx) = mpsc::channel::<Reply>();
    let worker = spawn(Box::new(Provisional::new(1)), tx).expect("worker");
    let open = worker.panel(Action::Open(Box::default()));
    assert!(matches!(open.recv(), Ok(Err(Failure::Unsupported))));
    let key = worker.panel(Action::Input(Input::Down(0)));
    assert!(matches!(key.recv(), Ok(Err(Failure::Position))));
    assert!(worker.panel(Action::Close).recv().is_err());
    worker.close();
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

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        if let Ok(mut name) = self.thread.lock() {
            *name = thread::current().name().map(str::to_string);
        }
        self.engine.go(position, history, limits)
    }
}

/// Takes up the games of `side` alone, and only once it has seen `ready` raised.
struct Follows {
    side: Color,
    ready: StopFlag,
}

impl Engine for Follows {
    fn name(&self) -> &'static str {
        "follows"
    }

    fn take_up(
        &mut self,
        history: &[Chess],
        side: Color,
        limits: &Limits,
    ) -> Result<(), EngineError> {
        while !self.ready.is_stopped() && !limits.stop.is_stopped() {
            thread::yield_now();
        }
        if side == self.side && history.len() == 1 {
            Ok(())
        } else {
            Err(EngineError::other_game("not its side"))
        }
    }

    fn go(&mut self, _: &Chess, _: &[Chess], _: &Limits) -> Option<SearchResult> {
        None
    }
}

/// The reply to a game taken up has no move; one that cannot be says why, and one cancelled
/// says nothing.
#[test]
fn a_game_is_taken_up_refused_or_left() {
    let (tx, rx) = mpsc::channel();
    let ready = StopFlag::default();
    let follows = Follows {
        side: Color::Black,
        ready: ready.clone(),
    };
    // As the application holds it, behind a book.
    let slot = Arc::new(std::sync::Mutex::new(None::<Book<Cursor<Vec<u8>>>>));
    let engine = WithBook::shared(Box::new(follows) as Box<dyn Engine>, slot, 1);
    let mut worker = spawn(Box::new(engine), tx).expect("thread");
    let game = || vec![Chess::default()];
    worker.take_up(1, game(), Color::Black, Limits::default());
    worker.take_up(2, game(), Color::Black, Limits::default());
    ready.stop();
    let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
    assert_eq!((reply.id, reply.engine.as_str()), (2, "follows"));
    assert!(matches!(reply.result, Ok(None)));
    worker.take_up(3, game(), Color::White, Limits::default());
    let reply = rx.recv_timeout(Duration::from_secs(5)).expect("a reply");
    assert_eq!(reply.id, 3);
    assert!(matches!(reply.result, Err(EngineError::OtherGame(_))));
}

/// Most engines need nothing but the position that they search.
#[test]
fn an_engine_takes_up_any_game_by_default() {
    let mut engine = Provisional::new(1);
    let taken = engine.take_up(&[Chess::default()], Color::White, &Limits::default());
    assert!(taken.is_ok());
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
    let name = thread.lock().map_or_default(|n| n.clone());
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

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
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
    let name = built_on.lock().map_or_default(|n| n.clone());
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

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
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
        vec![reply.result.expect("no failure").expect("a move").best()]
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
    let worker =
        EngineWorker::build_on(make, tx, |run| thread::Builder::new().spawn(run)).expect("thread");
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
