//! Runs an engine on its own thread (on the board: the second core), built there or before.

use std::error::Error;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use log::warn;
use shakmaty::{Chess, Color, Move};

use crate::{Analysis, Choice, Engine, EngineError, Limits, StopFlag};

/// A finished search. Whoever asks chooses what identifies a request (`Id`), as for
/// [`EngineWorker`].
#[derive(Clone, Debug)]
pub struct Reply<Id = u64> {
    /// The id given to [`EngineWorker::search`].
    pub id: Id,
    /// `None` when there was no legal move, when the engine gives up, and for a game taken up.
    pub result: Result<Option<Choice>, EngineError>,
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
    Panel(crate::panel::Request),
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

    pub fn panel(&self, action: crate::panel::Action) -> Receiver<crate::panel::Response> {
        let (reply, receive) = mpsc::channel();
        self.ask(Request::Panel(crate::panel::Request { action, reply }));
        receive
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
    let mut panel = None;
    while let Some(request) = next_request(engine, inbox) {
        if !matches!(request, Request::Panel(_)) {
            panel = None;
        }
        match request {
            Request::Panel(manual) => manual.run(engine, &mut panel),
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
                let mut find = |engine: &mut dyn Engine, limits: &Limits| {
                    engine.choose(
                        &position,
                        &history,
                        limits,
                        report.as_mut().map(|r| r as crate::Reporter<'_>),
                    )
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
mod tests;
