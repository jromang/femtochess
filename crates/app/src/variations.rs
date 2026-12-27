//! A browser explores one diagram at a time. Only the browser keeps alternative branches.
//! Neither engine news nor card lookups enter the game's reply or tutor queues.
use std::sync::PoisonError;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use femtochess_core::shakmaty::{CastlingMode, Color, Move, Position};
use femtochess_core::{
    game::Game,
    preferences::{ELO_MAX, ELO_MIN},
};
use femtochess_engines::{Analysis, Limits, Line, Score};
use femtochess_platform::ThreadClass;
use femtochess_ui_model::{self as ui_model, Command};
use femtochess_web::Outcome;
use femtochess_web::api::{
    self, Answer, Candidate, Confirmation, EloRange, EngineLine, Exploration, Reply, TreeMove,
    Verdict, WebError,
};
use log::warn;

use crate::activity::Activity;
use crate::request::{Info, Policy, RequestId};
use crate::roster::Role;
use crate::{App, web};

const TIMEOUT: Duration = Duration::from_secs(15);
const REVIEW_THINK: Duration = Duration::from_millis(700);
const THINK: Duration = Duration::from_secs(4);
const CANDIDATES: usize = 8;
const LINES: usize = 3;
const PLIES: usize = 10;

mod paired;

#[derive(Default)]
pub(super) struct Explorer {
    revision: u32,
    active: Option<Box<Trial>>,
    // Even when the browser steps through positions faster than the SD card or
    // UCI bridge, wait for the previous job to finish before dispatching another.
    policy: Option<Receiver<Policy>>,
    reading: Option<Receiver<Card>>,
    /// The analyst's news of a trial, until it lets go of its end: its search is then over.
    search: Option<Receiver<Info>>,
    paired: Option<paired::Flight>,
}

impl Explorer {
    pub(super) fn active(&self) -> bool {
        self.active.is_some()
    }

    /// Maia's answer about the trial, once it has come.
    fn follow_policy(&mut self) {
        let Some(news) = &self.policy else {
            return;
        };
        let policy = match news.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            // Without an answer, its engine was put away.
            news => news.ok(),
        };
        self.policy = None;
        if let (Some(t), Some(policy)) = (&mut self.active, policy)
            && t.search_id() == policy.id
        {
            t.policy = policy
                .moves
                .unwrap_or_default()
                .into_iter()
                .filter(|(mv, p)| (0.0..=1.0).contains(p) && t.line.current().is_legal(*mv))
                .take(CANDIDATES)
                .collect();
        }
    }

    /// What the card said of the trial, once it has: whether it is still being read.
    fn is_reading(&mut self) -> bool {
        let Some(news) = &self.reading else {
            return false;
        };
        let card = match news.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return true,
            // Without an answer, its thread panicked: the trial goes on without the card.
            card => card.ok(),
        };
        self.reading = None;
        if let (Some(t), Some(card)) = (&mut self.active, card)
            && t.revision == card.revision
        {
            t.sample = card.sample;
            if let Some(table) = card.table {
                t.analysis = table;
                t.stage = Stage::Done;
            }
        }
        false
    }

    /// The analyst's news of the trial: whether a search still runs, this trial's or the one's
    /// before.
    fn is_searching(&mut self, now: Duration) -> bool {
        let Some(news) = &self.search else {
            return false;
        };
        loop {
            match news.try_recv() {
                Ok(info) => {
                    if let Some(t) = &mut self.active
                        && t.search_id() == info.id
                    {
                        t.analysis = info.analysis;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
        self.search = None;
        if let Some(t) = &mut self.active
            && let Stage::Thinking(start) = t.stage
        {
            t.stage = Stage::Measured(now.saturating_sub(start));
        }
        false
    }
}

#[derive(Clone, Copy)]
struct Comparison {
    elo: u32,
    band: bool,
}

struct Observation {
    mv: Move,
    results: femtochess_otree::Results,
    rating: Option<u16>,
}

struct Sample {
    moves: Vec<Observation>,
    total: u64,
    source: String,
    range: Option<(u16, Option<u16>)>,
}

impl Sample {
    fn select(
        header: &femtochess_otree::Header,
        moves: Vec<femtochess_otree::TreeMove>,
        comparison: Option<Comparison>,
    ) -> Self {
        let band = comparison.filter(|c| c.band).map(|c| header.band(c.elo));
        let mut moves: Vec<_> = moves
            .into_iter()
            .filter_map(|m| {
                let results = if let Some(i) = band {
                    *m.bands.get(i)?
                } else {
                    m.total()
                };
                (results.games() > 0).then_some(Observation {
                    mv: m.mv,
                    results,
                    rating: band.is_none().then_some(m.mean_rating),
                })
            })
            .collect();
        // Keep the full denominator even when the most popular moves change by band.
        let total = moves.iter().map(|m| m.results.games()).sum();
        moves.sort_by_key(|m| std::cmp::Reverse(m.results.games()));
        moves.truncate(CANDIDATES);
        Self {
            moves,
            total,
            source: header.source.chars().take(80).collect(),
            range: band.map(|i| header.band_range(i)),
        }
    }
}

struct Card {
    revision: u32,
    sample: Option<Sample>,
    table: Option<Analysis>,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Read,
    Search,
    Thinking(Duration),
    Measured(Duration),
    Done,
}

impl Stage {
    fn finished(self) -> bool {
        matches!(self, Self::Measured(_) | Self::Done)
    }

    fn elapsed(self, now: Duration) -> Option<u32> {
        match self {
            Self::Thinking(start) => Some(millis(now.saturating_sub(start))),
            Self::Measured(duration) => Some(millis(duration)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Purpose {
    Explore { resume: bool },
    Review,
}

struct Trial {
    game: u64,
    ply: usize,
    purpose: Purpose,
    line: Game,
    others: Vec<api::EngineResult>,
    revision: u32,
    last_poll: Duration,
    stage: Stage,
    sample: Option<Sample>,
    comparison: Option<Comparison>,
    policy: Vec<(Move, f32)>,
    analysis: Analysis,
}

impl Trial {
    fn search_id(&self) -> RequestId {
        RequestId::Trial(self.revision)
    }

    fn current(&self, app: &App) -> bool {
        let available = match self.purpose {
            Purpose::Explore { .. } => app.session.suspended(),
            Purpose::Review => app.review_ready(),
        };
        available
            && !matches!(app.activity(), Activity::Online | Activity::Phone)
            && self.game == app.session.game_id()
            && self.ply == app.session.game().ply_count()
            && app.now().saturating_sub(self.last_poll) < TIMEOUT
    }

    /// What the analyst said, once it has.
    fn verdict(&self) -> Option<Verdict> {
        if !self.stage.finished() {
            return None;
        }
        // No principal variation exists after mate, stalemate or a dead position.
        let position = self.line.current();
        let turn = position.turn();
        if position.is_game_over() {
            let (score, share) = match (position.is_checkmate(), turn) {
                (true, Color::White) => ("0-1", 0.0),
                (true, Color::Black) => ("1-0", 1.0),
                _ => ("½-½", 0.5),
            };
            return Some(Verdict {
                score: score.to_owned(),
                share: Some(share),
                best: None,
            });
        }
        let line = self.analysis.lines.first();
        let score = line.and_then(|l| l.score);
        Some(Verdict {
            score: ui_model::eval_text(score, turn),
            share: score.map(|s| ui_model::white_share(Some(s), turn)),
            best: line.and_then(|l| l.moves.first()).map(uci),
        })
    }

    fn exploration(&self, app: &App) -> Exploration {
        let position = self.line.current();
        let maia_busy = self.stage == Stage::Read || app.variations.policy.is_some();
        let lines = &self.analysis.lines;
        let has_table = lines
            .first()
            .is_some_and(|l| matches!(l.score, Some(Score::Tablebase { .. })));
        Exploration {
            busy: !self.stage.finished()
                || maia_busy
                || self.others.iter().any(|result| {
                    matches!(
                        result.search,
                        api::EngineSearch::Queued | api::EngineSearch::Searching
                    )
                }),
            computers: app.analysis_computers().collect(),
            max_extra: paired::MAX_EXTRA,
            other_engines: self.others.clone(),
            elapsed_ms: self.stage.elapsed(app.now()),
            opening: app
                .ui
                .openings()
                .of_position(position)
                .map(|o| format!("{} · {}", o.eco, o.name)),
            game_over: position.is_game_over(),
            elo: self.comparison.map(|c| c.elo),
            maia: self
                .policy
                .iter()
                .map(|(m, probability)| Candidate {
                    uci: uci(m),
                    probability: *probability,
                })
                .collect(),
            maia_busy,
            sample: self.sample.as_ref().map(|s| api::Sample {
                source: s.source.clone(),
                range: s.range.map(|(from, to)| EloRange { from, to }),
                games: s.total,
            }),
            sample_busy: self.stage == Stage::Read || app.variations.reading.is_some(),
            moves: self
                .sample
                .iter()
                .flat_map(|s| &s.moves)
                .map(Observation::told)
                .collect(),
            source: if has_table {
                "Syzygy"
            } else if app.roster.engines().computer.is_some() {
                "UCI / Gaia"
            } else {
                "Gaia"
            },
            depth: self.analysis.depth,
            lines: reported_lines(lines, position.turn()),
        }
    }
}

pub(super) fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX)
}

fn reported_lines(lines: &[Line], turn: Color) -> Vec<EngineLine> {
    lines
        .iter()
        .take(LINES)
        .map(|line| EngineLine {
            moves: line.moves.iter().take(PLIES).map(uci).collect(),
            score: ui_model::eval_text(line.score, turn),
            share: line
                .score
                .map(|score| ui_model::white_share(Some(score), turn)),
            dtz: match line.score {
                Some(Score::Tablebase { dtz, .. }) => dtz,
                _ => None,
            },
        })
        .collect()
}

fn uci(m: &Move) -> String {
    m.to_uci(CastlingMode::Standard).to_string()
}

impl Observation {
    fn told(&self) -> TreeMove {
        TreeMove {
            uci: uci(&self.mv),
            wins: self.results.wins,
            draws: self.results.draws,
            losses: self.results.losses,
            rating: self.rating,
        }
    }
}

impl App {
    /// Physical exercises reuse setup so the game never consumes a practice move.
    pub(super) fn practice_ready(&self) -> bool {
        let free = matches!(
            self.activity(),
            Activity::Idle | Activity::Begun | Activity::Paused
        );
        free && self.variations.active.is_none()
            && !self.hinting()
            && (!self.session.board_lost() || self.board.occupancy().is_some())
    }

    /// A replay analysis may borrow the analyst only while live play is idle.
    /// Check again each tick, even if the browser has stopped polling.
    pub(super) fn review_ready(&self) -> bool {
        self.activity() == Activity::Idle && !self.hinting() && self.tutor_idle()
    }

    /// The trial that a browser's request takes the place of, by its number. One browser at a
    /// time has a trial.
    fn replaced_trial(&self, number: Option<u32>) -> Result<Option<Purpose>, WebError> {
        match (&self.variations.active, number) {
            (Some(trial), Some(number)) if trial.revision == number && trial.current(self) => {
                Ok(Some(trial.purpose))
            }
            (_, Some(_)) => Err(WebError::StaleTrial),
            (None, None) if !self.hinting() => Ok(None),
            (_, None) => Err(WebError::BoardBusy),
        }
    }

    /// Looks at a position, with the game paused.
    pub(super) fn explore(
        &mut self,
        trial: Option<u32>,
        fen: &str,
        moves: &str,
        computers: &[String],
        compare: Option<api::Comparison>,
        confirmed: Confirmation,
    ) -> Outcome {
        let purpose = match self.replaced_trial(trial)? {
            Some(Purpose::Review) => return Err(WebError::StaleTrial),
            Some(purpose) => purpose,
            None => {
                self.is_confirmed(confirmed)?;
                Purpose::Explore {
                    resume: !self.session.suspended(),
                }
            }
        };
        if compare.is_some_and(|c| !(ELO_MIN..=ELO_MAX).contains(&c.elo)) {
            return Err(WebError::NotOffered);
        }
        let comparison = compare.map(|api::Comparison { elo, band }| Comparison { elo, band });
        let line = web::variation(fen, moves)?;
        let others = self.choose_analysts(computers)?;
        self.pause_for_web()?;
        let number = self.start_trial(purpose, line, comparison, others);
        Ok(Answer::Explore(number).into())
    }

    /// Judges a position while nothing is played.
    pub(super) fn review(&mut self, trial: Option<u32>, fen: &str) -> Outcome {
        match self.replaced_trial(trial)? {
            Some(Purpose::Explore { .. }) => return Err(WebError::StaleTrial),
            None if !self.review_ready() => return Err(WebError::BoardBusy),
            Some(Purpose::Review) | None => {}
        }
        let position = web::diagram(fen)?;
        let number = self.start_trial(
            Purpose::Review,
            Game::from_position(position),
            None,
            Vec::new(),
        );
        Ok(Answer::Review(number).into())
    }

    fn start_trial(
        &mut self,
        purpose: Purpose,
        line: Game,
        comparison: Option<Comparison>,
        others: Vec<api::EngineResult>,
    ) -> u32 {
        self.stop_variation();
        self.variations.revision = self.variations.revision.wrapping_add(1);
        let revision = self.variations.revision;
        self.variations.active = Some(Box::new(Trial {
            game: self.session.game_id(),
            ply: self.session.game().ply_count(),
            purpose,
            line,
            others,
            revision,
            last_poll: self.now(),
            stage: Stage::Read,
            sample: None,
            comparison,
            policy: Vec::new(),
            analysis: Analysis::default(),
        }));
        revision
    }

    /// The trial of this number, which the browser shows that it still follows.
    fn followed_trial(&mut self, number: u32) -> Result<&Trial, WebError> {
        self.replaced_trial(Some(number))?;
        let now = self.now();
        let trial = self
            .variations
            .active
            .as_mut()
            .ok_or(WebError::StaleTrial)?;
        trial.last_poll = now;
        Ok(trial)
    }

    pub(super) fn exploration(&mut self, trial: u32) -> Outcome {
        self.followed_trial(trial)?;
        let trial = self.variations.active.as_ref();
        let trial = trial
            .filter(|trial| trial.purpose != Purpose::Review)
            .ok_or(WebError::StaleTrial)?;
        Ok(Answer::ExploreStatus(Box::new(trial.exploration(self))).into())
    }

    pub(super) fn verdict(&mut self, trial: u32) -> Outcome {
        let trial = self.followed_trial(trial)?;
        if trial.purpose != Purpose::Review {
            return Err(WebError::StaleTrial);
        }
        Ok(Answer::ReviewStatus(trial.verdict()).into())
    }

    pub(super) fn end_trial(&mut self, trial: u32) -> Outcome {
        let purpose = self.followed_trial(trial)?.purpose;
        self.stop_variation();
        // Keep the clocks stopped if the player also tried a move on
        // the physical board. The live view will show the corrections.
        if purpose == (Purpose::Explore { resume: true })
            && self
                .session
                .actual_board()
                .is_none_or(|board| board == self.session.game().current().board())
        {
            self.command(Command::CloseSetup);
        }
        Ok(Reply::Done)
    }

    pub(super) fn stop_variation(&mut self) {
        if let Some(flight) = &self.variations.paired {
            flight.cancel();
        }
        if let Some(trial) = self.variations.active.take() {
            self.roster.cancel(trial.search_id());
        }
    }

    pub(super) fn variation_tick(&mut self) {
        if self
            .variations
            .active
            .as_ref()
            .is_some_and(|t| !t.current(self))
        {
            // If contact was lost, a clock must not restart behind the player's back.
            self.stop_variation();
        }
        self.follow_analysts();
        let now = self.now();
        let explorer = &mut self.variations;
        explorer.follow_policy();
        // Never queue a second prediction or start the CPU search during inference.
        if explorer.is_reading() || explorer.is_searching(now) || explorer.policy.is_some() {
            return;
        }
        // An engine beside the opponent takes its memory after it.
        if self.roster.is_building() {
            return;
        }
        let stage = explorer.active.as_ref().map(|t| t.stage);
        if stage == Some(Stage::Read) && self.gather() {
            return;
        }
        self.analyse_trial();
    }

    /// Asks the card and Maia about the trial: whether its analysis waits for them.
    fn gather(&mut self) -> bool {
        let explorer = &mut self.variations;
        let Some(t) = &mut explorer.active else {
            return true;
        };
        t.stage = Stage::Search;
        if t.purpose == Purpose::Review && t.line.current().is_game_over() {
            t.stage = Stage::Done;
            return true;
        }
        let tree = if t.purpose == Purpose::Review {
            None
        } else {
            self.card.tree()
        };
        let tables = self
            .roster
            .engines()
            .tables
            .clone()
            .filter(|tb| t.line.current().board().occupied().count() <= tb.max_pieces());
        if tree.is_some() || tables.is_some() {
            let (position, comparison, revision) =
                (t.line.current().clone(), t.comparison, t.revision);
            let (tx, rx) = mpsc::sync_channel(1);
            let job = move || {
                let sample = tree.and_then(|tree| {
                    let mut tree = tree.lock().unwrap_or_else(PoisonError::into_inner);
                    let moves = tree.moves(&position).inspect_err(|e| warn!("{e}")).ok()?;
                    Some(Sample::select(tree.header(), moves, comparison))
                });
                let table = tables
                    .and_then(|t| {
                        t.moves(&position).unwrap_or_else(|e| {
                            warn!("endgame tables: {e}");
                            None
                        })
                    })
                    .map(|moves| Analysis {
                        depth: 0,
                        lines: moves
                            .into_iter()
                            .take(LINES)
                            .map(|(mv, v)| Line {
                                moves: vec![mv],
                                score: Some(v.score()),
                            })
                            .collect(),
                    });
                // Another trial may have taken its place.
                let _ = tx.send(Card {
                    revision,
                    sample,
                    table,
                });
            };
            match self.threads.spawn(ThreadClass::Load, Box::new(job)) {
                Ok(_) => explorer.reading = Some(rx),
                Err(e) => warn!("no thread to read the card for a trial: {e}"),
            }
        }
        if let Some(c) = t.comparison
            && !t.line.current().is_game_over()
        {
            let elo = self.ui.preferences().elo;
            if let Some(worker) = self.roster.comparison_maia(elo) {
                let (tx, rx) = mpsc::channel();
                worker.policy(
                    t.search_id(),
                    t.line.current().clone(),
                    t.line.positions().to_vec(),
                    (c.elo, c.elo),
                    tx,
                );
                explorer.policy = Some(rx);
            }
            return true;
        }
        explorer.reading.is_some()
    }

    /// Starts the analyst on the trial, when the card and Maia have said what they know.
    fn analyse_trial(&mut self) {
        let elo = self.ui.preferences().elo;
        let explorer = &mut self.variations;
        let Some(t) = explorer
            .active
            .as_mut()
            .filter(|t| t.stage == Stage::Search)
        else {
            return;
        };
        t.stage = Stage::Done;
        // Never evict a game's Maia just to inspect a variation.
        if t.line.current().is_game_over() || self.roster.analyst_evicts_maia() {
            return;
        }
        let Some(worker) = self.roster.worker(Role::Analyst, elo) else {
            return;
        };
        t.stage = Stage::Thinking(self.clocks.now());
        let (think, lines) = match t.purpose {
            Purpose::Review => (REVIEW_THINK, 1),
            Purpose::Explore { .. } => (THINK, LINES),
        };
        let limits = Limits {
            movetime: Some(think),
            ..Limits::default()
        };
        let (news, search) = mpsc::channel();
        worker.analyze_with(
            t.search_id(),
            t.line.current().clone(),
            t.line.positions().to_vec(),
            limits,
            lines,
            move |mut info| {
                info.analysis.lines.truncate(lines);
                for line in &mut info.analysis.lines {
                    line.moves.truncate(PLIES);
                }
                // Nobody follows the trial any more: its search is cancelled too.
                let _ = news.send(info);
            },
        );
        explorer.search = Some(search);
    }
}
