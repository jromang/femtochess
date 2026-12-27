//! A browser owns the scoresheet. The device answers one independent turn at a time.
//! Keep the worker warm between turns, never queue a game behind the player's back.

use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::time::{Duration, Instant};

use femtochess_core::shakmaty::{Color, Position, uci::UciMove};
use femtochess_engines::{Engine, Limits, StopFlag};
use femtochess_platform::{ThreadClass, Threads};
use femtochess_retro::{
    microchess::{Level, MicroChess},
    turochamp,
};
use femtochess_web::{
    Outcome,
    api::{Answer, VintageMachine, VintageReply, VintageTurn, WebError},
};

use super::{Activity, App, replayed};
use crate::variations::millis;

const IDLE: Duration = Duration::from_secs(15);
type ResultOfTurn = Result<VintageReply, WebError>;

struct Job {
    turn: VintageTurn,
    stop: StopFlag,
    answer: SyncSender<ResultOfTurn>,
}

fn search(micro: &mut MicroChess, turn: &VintageTurn, stop: StopFlag) -> ResultOfTurn {
    let line = replayed(&turn.fen, &turn.moves)?;
    let played = line
        .ply_count()
        .checked_sub(usize::from(turn.opening_plies))
        .ok_or(WebError::InvalidMoves)?;
    let position = line.current();
    let started = Instant::now();
    let best = match turn.machine {
        VintageMachine::Microchess => {
            let limits = Limits {
                stop,
                ..Limits::default()
            };
            let found = micro.go(position, line.positions(), &limits);
            if let Some(error) = micro.failure() {
                log::warn!("MicroChess search failed: {error}");
                return Err(WebError::VintageFailure);
            }
            found.map(|reply| reply.best)
        }
        VintageMachine::Turochamp => {
            // Turochamp starts with Black as the previous mover. Once it has
            // played a turn, recover its colour from the line even after a reboot.
            let last = if played < 2 {
                Color::Black
            } else {
                position.turn()
            };
            turochamp::choose(position, line.positions(), last).map(|(mv, ..)| mv)
        }
    };
    let elapsed_ms = millis(started.elapsed());
    if best.is_some_and(|mv| !position.is_legal(mv)) {
        return Err(WebError::VintageFailure);
    }
    Ok(VintageReply {
        best: best.map(|mv| UciMove::from_standard(mv).to_string()),
        elapsed_ms,
    })
}

enum State {
    Thinking {
        stop: StopFlag,
        answer: Receiver<ResultOfTurn>,
    },
    Ready(ResultOfTurn),
}

struct Worker {
    jobs: SyncSender<Job>,
    state: State,
    expires: Duration,
}

impl Worker {
    fn launch(threads: &dyn Threads) -> Result<SyncSender<Job>, WebError> {
        let (jobs, input) = mpsc::sync_channel::<Job>(1);
        threads
            .spawn(
                ThreadClass::Engine,
                Box::new(move || {
                    let mut micro = MicroChess::new(Level::SuperBlitz);
                    for job in input {
                        let result = search(&mut micro, &job.turn, job.stop);
                        if job.answer.send(result).is_err() {
                            log::debug!("browser left during a vintage turn");
                        }
                    }
                }),
            )
            .map_err(|error| {
                log::warn!("cannot start vintage worker: {error}");
                WebError::VintageFailure
            })?;
        Ok(jobs)
    }

    fn result(&mut self) -> Result<Option<VintageReply>, WebError> {
        if let State::Thinking { answer, .. } = &self.state {
            self.state = State::Ready(match answer.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return Ok(None),
                Err(TryRecvError::Disconnected) => {
                    log::warn!("vintage worker exited during search");
                    Err(WebError::VintageFailure)
                }
            });
        }
        match &self.state {
            State::Ready(result) => result.clone().map(Some),
            State::Thinking { .. } => Ok(None),
        }
    }
}

#[derive(Default)]
pub(super) struct Service {
    ticket: u32,
    worker: Option<Box<Worker>>,
    // Turochamp cannot be interrupted. Keep its slot until the turn ends.
    retiring: Option<Receiver<ResultOfTurn>>,
}

impl Service {
    pub(super) fn stop(&mut self) {
        if let Some(worker) = self.worker.take()
            && let State::Thinking { stop, answer } = worker.state
        {
            stop.stop();
            self.retiring = Some(answer);
        }
    }

    fn start(&mut self, threads: &dyn Threads, turn: VintageTurn, now: Duration) -> Outcome {
        if self
            .retiring
            .as_ref()
            .is_some_and(|answer| matches!(answer.try_recv(), Err(TryRecvError::Empty)))
        {
            return Err(WebError::BoardBusy);
        }
        self.retiring = None;
        let jobs = if let Some(worker) = &mut self.worker {
            if matches!(worker.result(), Ok(None)) {
                return Err(WebError::BoardBusy);
            }
            worker.jobs.clone()
        } else {
            Worker::launch(threads)?
        };
        let (send, answer) = mpsc::sync_channel(1);
        let stop = StopFlag::new();
        let job = Job {
            turn,
            stop: stop.clone(),
            answer: send,
        };
        if let Err(error) = jobs.try_send(job) {
            log::warn!("cannot dispatch vintage turn: {error}");
            self.stop();
            return Err(WebError::VintageFailure);
        }
        self.ticket = self.ticket.wrapping_add(1);
        self.worker = Some(Box::new(Worker {
            jobs,
            state: State::Thinking { stop, answer },
            expires: now + IDLE,
        }));
        Ok(Answer::VintageTurn(self.ticket).into())
    }
}

impl App {
    fn may_duel(&self) -> Result<(), WebError> {
        self.no_game_in_progress()?;
        if self.variations.active() || !matches!(self.activity(), Activity::Idle | Activity::Paused)
        {
            return Err(WebError::BoardBusy);
        }
        Ok(())
    }

    pub(super) fn poll_duel(&mut self) {
        if let Some(worker) = &self.web.duel.worker
            && (self.now() >= worker.expires || self.may_duel().is_err())
        {
            self.web.duel.stop();
        }
    }

    pub(super) fn vintage_turn(&mut self, turn: VintageTurn) -> Outcome {
        self.may_duel()?;
        self.web.duel.start(self.threads.as_ref(), turn, self.now())
    }

    pub(super) fn vintage_status(&mut self, ticket: u32) -> Outcome {
        self.may_duel()?;
        let now = self.now();
        let service = &mut self.web.duel;
        let worker = service
            .worker
            .as_mut()
            .filter(|_| ticket == service.ticket)
            .ok_or(WebError::StaleTrial)?;
        worker.expires = now + IDLE;
        Ok(Answer::VintageStatus(worker.result()?).into())
    }
}
