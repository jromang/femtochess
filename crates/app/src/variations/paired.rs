//! Compare the analyst with paired UCI bridges. Only one extra thread, connection and
//! history can be outstanding, even if the player changes position during discovery.
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use femtochess_core::{game::Game, shakmaty::Position};
use femtochess_engines::{Engine, Limits, StopFlag};
use femtochess_platform::{ThreadClass, Threads};
use femtochess_remote::client::Connect;
use femtochess_web::api::{Choice, EngineResult, EngineSearch, WebError};
use log::warn;

use super::{LINES, PLIES, THINK, millis, reported_lines};
use crate::App;

pub(super) const MAX_EXTRA: usize = 3;

pub(super) struct Flight {
    revision: u32,
    stop: StopFlag,
    answer: Receiver<EngineSearch>,
}

impl Flight {
    pub(super) fn cancel(&self) {
        self.stop.stop();
    }

    fn launch(
        threads: &dyn Threads,
        revision: u32,
        line: Game,
        mut connect: Connect,
    ) -> std::io::Result<Self> {
        let stop = StopFlag::new();
        let flag = stop.clone();
        let (send, answer) = mpsc::sync_channel(1);
        threads.spawn(
            ThreadClass::Engine,
            Box::new(move || {
                if flag.is_stopped() {
                    return;
                }
                let result = match connect() {
                    Ok(mut engine) if !flag.is_stopped() => analyse(&mut engine, &line, flag),
                    Ok(_) => return,
                    Err(error) => {
                        warn!("comparison bridge unavailable: {error}");
                        EngineSearch::Unavailable
                    }
                };
                if send.send(result).is_err() {
                    log::debug!("comparison ended while the bridge was answering");
                }
            }),
        )?;
        Ok(Self {
            revision,
            stop,
            answer,
        })
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn analyse(engine: &mut dyn Engine, line: &Game, stop: StopFlag) -> EngineSearch {
    let limits = Limits {
        movetime: Some(THINK),
        stop,
        ..Limits::default()
    };
    let mut latest = None;
    let start = Instant::now();
    let result = engine.analyze(
        line.current(),
        line.positions(),
        &limits,
        LINES,
        &mut |mut info| {
            info.lines.truncate(LINES);
            for variation in &mut info.lines {
                variation.moves.truncate(PLIES);
            }
            if !info.lines.is_empty() {
                latest = Some(info);
            }
        },
    );
    let elapsed_ms = millis(start.elapsed());
    if let Some(error) = engine.failure() {
        warn!("comparison search failed: {error:?}");
        return EngineSearch::Unavailable;
    }
    let Some(result) = result else {
        return EngineSearch::Unavailable;
    };
    let report = latest.unwrap_or_else(|| femtochess_engines::Analysis {
        depth: 0,
        lines: vec![femtochess_engines::Line {
            moves: vec![result.best],
            score: result.score,
        }],
    });
    EngineSearch::Complete {
        depth: report.depth,
        elapsed_ms,
        lines: reported_lines(&report.lines, line.current().turn()),
    }
}

impl App {
    pub(super) fn analysis_computers(&self) -> impl Iterator<Item = Choice> {
        let engines = self.roster.engines();
        self.ui
            .paired_computers()
            .filter(move |pc| {
                engines.remote.is_some()
                    && engines
                        .computer
                        .as_ref()
                        .is_none_or(|current| current.id != pc.id)
            })
            .map(|pc| Choice {
                id: pc.id.clone(),
                name: if pc.engine.is_empty() {
                    pc.name.clone()
                } else {
                    format!("{} · {}", pc.name, pc.engine)
                },
            })
    }

    pub(super) fn choose_analysts(&self, ids: &[String]) -> Result<Vec<EngineResult>, WebError> {
        if ids.len() > MAX_EXTRA {
            return Err(WebError::NotOffered);
        }
        let mut selected = Vec::new();
        for (index, id) in ids.iter().enumerate() {
            if ids[..index].contains(id) {
                return Err(WebError::NotOffered);
            }
            let computer = self
                .analysis_computers()
                .find(|pc| pc.id == *id)
                .ok_or(WebError::NotOffered)?;
            selected.push(EngineResult {
                computer,
                search: EngineSearch::Queued,
            });
        }
        Ok(selected)
    }

    pub(super) fn follow_analysts(&mut self) {
        if let Some(flight) = &self.variations.paired {
            let search = match flight.answer.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if !flight.stop.is_stopped() {
                        warn!("comparison worker ended without a result");
                    }
                    EngineSearch::Unavailable
                }
            };
            if let Some(trial) = &mut self.variations.active
                && trial.revision == flight.revision
                && !flight.stop.is_stopped()
                && let Some(result) = trial
                    .others
                    .iter_mut()
                    .find(|r| r.search == EngineSearch::Searching)
            {
                result.search = search;
            }
            self.variations.paired = None;
        }
        let Some(trial) = &mut self.variations.active else {
            return;
        };
        let Some(next) = trial
            .others
            .iter_mut()
            .find(|r| r.search == EngineSearch::Queued)
        else {
            return;
        };
        let id = &next.computer.id;
        next.search = EngineSearch::Unavailable;
        let engines = self.roster.engines();
        if trial.line.current().is_game_over()
            || !self.ui.paired_computers().any(|pc| pc.id == *id)
            || engines.computer.as_ref().is_some_and(|pc| pc.id == *id)
        {
            return;
        }
        let Some(remote) = &engines.remote else {
            return;
        };
        match Flight::launch(
            self.threads.as_ref(),
            trial.revision,
            trial.line.clone(),
            self.services.comparison_bridge(remote, id),
        ) {
            Ok(worker) => {
                self.variations.paired = Some(worker);
                next.search = EngineSearch::Searching;
            }
            Err(error) => warn!("no thread for comparison: {error}"),
        }
    }
}
