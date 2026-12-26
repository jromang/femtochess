//! The tutor's engines at work (#90): what [`femtochess_ui_model::tutor`] asks for, run on the
//! engine [`femtochess_ui_model::tutor::sources`] chose, and their news brought back.
//!
//! - **The judge** analyses the position the player moves from while they think, as Gaia thinks
//!   on the player's time in the Brain mode: on the opponent when it is Gaia (or the computer in
//!   its place: in the Brain mode its analysis is the thinking on the player's time), else on Gaia
//!   beside the opponent, or the computer of the network alone. Never while the opponent
//!   searches: its jobs are stopped as the opponent's search starts (an engine stops within 50 ms:
//!   Gaia's helper raises its stop within 5; Maia gives up between two of its network's
//!   products). The score after a move outside its lines comes from the opponent's own search
//!   when it judges (it tells its line, [`femtochess_engines::Engine::go_reporting`]), else from a
//!   one-line search of the judge's, once the opponent has answered.
//! - **Maia's policy** for the players' share, on Maia the opponent while the player thinks, or a
//!   Maia of the tutor's own beside the opponent where both fit (the PC, the CoreP4X).
//!
//! Each job has an id of its own (above [`IDS`], far from the session's), which routes its news.
//!
//! **The log** says what the tutor found, for a board's console: the judge's lines once deep
//! enough to judge a move ([`MIN_DEPTH`]) and once at their end ([`DEEP_DEPTH`]); each move's
//! players' share, and where it came from; each verdict, and whether it stops the game.

use femtochess_core::session::Phase;
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{Chess, Color, Move, Position};
use femtochess_engines::worker::EngineWorker;
use femtochess_engines::{Analysis, Limits};
use femtochess_ui_model::tutor::judge::{DEEP_DEPTH, MIN_DEPTH};
use femtochess_ui_model::tutor::{
    Heard, Judge, JudgeWork, Lines, News, Said, ShareFrom, ShareWork, pawns, players_text,
};
use femtochess_ui_model::{EngineNews, HostEvent, Language};
use log::info;

use crate::App;

/// The tutor's jobs' ids start here: the session's count from 1.
pub(crate) const IDS: u64 = 1 << 62;
/// The jobs whose news are still routed: the last ones.
const KEPT: usize = 8;

/// Where a job runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum On {
    /// The opponent's worker.
    Opponent,
    /// The analysing Gaia beside it.
    Analyst,
    /// The computer of the network alone (beside Maia, where Gaia does not fit).
    Computer,
    /// A Maia of the tutor's own.
    Maia,
}

/// A job: its id, its worker, the position it is about.
#[derive(Clone, Debug)]
struct Job {
    id: u64,
    on: On,
    ply: usize,
    position: Chess,
    /// What the job is: lines, the score after a move, Maia's policy.
    what: What,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Lines,
    After,
    Policy,
}

/// What the log told of a move: its players' share, its verdict.
#[derive(Clone, Copy, Debug)]
struct Told {
    m: Move,
    share: bool,
    verdict: bool,
}

/// The tutor's jobs.
#[derive(Debug, Default)]
pub(crate) struct Runner {
    next: u64,
    judge: Option<Job>,
    share: Option<Job>,
    /// The jobs whose news are routed (the opponent's searches telling their line too), the
    /// latest last.
    routes: Vec<Job>,
    /// The judge's lines the log told last: their job, their depth.
    told_lines: Option<(u64, u32)>,
    /// What the log told of the moves: the session's game, and each move's by its place.
    told: (u64, Vec<Option<Told>>),
}

impl Runner {
    fn id(&mut self) -> u64 {
        self.next += 1;
        IDS + self.next
    }

    fn route(&mut self, job: Job) {
        self.routes.push(job);
        if self.routes.len() > KEPT {
            self.routes.remove(0);
        }
    }

    /// The job an id is of, if it is one of the tutor's (or an opponent's search heard).
    fn job(&self, id: u64) -> Option<&Job> {
        self.routes.iter().rev().find(|j| j.id == id)
    }

    /// Whether `id` is one of the tutor's own jobs (not a search of the session's).
    pub(crate) fn owns(&self, id: u64) -> bool {
        id > IDS
    }

    /// The opponent's search `id` of the position at `ply` tells the tutor its line.
    pub(crate) fn hear(&mut self, id: u64, ply: usize, position: Chess) {
        self.route(Job {
            id,
            on: On::Opponent,
            ply,
            position,
            what: What::After,
        });
    }
}

impl App {
    /// A paused game can lend its Maia. Only load a second engine where both fit.
    pub(super) fn comparison_maia(&mut self) -> Option<&mut EngineWorker> {
        if self.maia {
            self.engine.as_mut()
        } else if self.capabilities.maia_and_gaia {
            self.tutor_worker(On::Maia)
        } else {
            None
        }
    }

    /// The worker of a job.
    fn tutor_worker(&mut self, on: On) -> Option<&mut EngineWorker> {
        match on {
            On::Opponent => self.engine.as_mut(),
            On::Analyst => self.analyst(),
            On::Computer => {
                if self.judge.is_none()
                    && let Some(ready) = self.engines.computer_judge()
                {
                    self.judge = crate::launch(self.threads.as_ref(), ready, self.reply_tx.clone())
                        .map_err(|e| log::warn!("tutor: {e}"))
                        .ok();
                }
                self.judge.as_mut()
            }
            On::Maia => {
                if self.tutor_maia.is_none()
                    && let Some(ready) = self.engines.tutor_maia(self.ui.preferences().elo)
                {
                    self.tutor_maia =
                        crate::launch(self.threads.as_ref(), ready, self.reply_tx.clone())
                            .map_err(|e| log::warn!("tutor: {e}"))
                            .ok();
                }
                self.tutor_maia.as_mut()
            }
        }
    }

    /// Whether a job is still its worker's request (not replaced, not cancelled).
    fn tutor_running(&self, job: &Job) -> bool {
        let worker = match job.on {
            On::Opponent => self.engine.as_ref(),
            On::Analyst if self.kind.0 == femtochess_core::preferences::Opponent::Strong => {
                self.engine.as_ref()
            }
            On::Analyst => self.analyst.as_ref(),
            On::Computer => self.judge.as_ref(),
            On::Maia => self.tutor_maia.as_ref(),
        };
        worker.is_some_and(|w| w.current_id() == Some(job.id))
    }

    /// Whether none of the tutor's jobs is running (its judge's, Maia's policy).
    pub(crate) fn tutor_idle(&self) -> bool {
        let running = |job: &Option<Job>| job.as_ref().is_some_and(|j| self.tutor_running(j));
        !running(&self.tutor.judge) && !running(&self.tutor.share)
    }

    /// Stops a job if it is still running.
    fn tutor_stop(&mut self, job: &Job) {
        if self.tutor_running(job) {
            let worker = match job.on {
                On::Opponent => self.engine.as_mut(),
                On::Analyst if self.kind.0 == femtochess_core::preferences::Opponent::Strong => {
                    self.engine.as_mut()
                }
                On::Analyst => self.analyst.as_mut(),
                On::Computer => self.judge.as_mut(),
                On::Maia => self.tutor_maia.as_mut(),
            };
            if let Some(worker) = worker {
                worker.cancel();
            }
        }
    }

    /// The tutor, each tick once the engines' news are in and the screens told: its verdicts in
    /// the log, and its engines' work (started, kept, or stopped).
    pub(crate) fn tutor_tick(&mut self) {
        self.tell_moves();
        let work = self.ui.tutor_work(&self.session);
        let sources = self.ui.tutor_sources(&self.session);
        // Never while the opponent searches: its search has the core (the opponent judging, its
        // search has replaced the judge's analysis already). Nor while Gaia searches a hint: the
        // judge's analysis would take its place on the same Gaia, and the hint would never come.
        let searching = self.session.phase() == Phase::EngineThinking;
        let hinting = self.hinting.is_some_and(|id| {
            [self.engine.as_ref(), self.analyst.as_ref()]
                .into_iter()
                .flatten()
                .any(|worker| worker.current_id() == Some(id))
        });
        let judge_on = match sources.judge {
            Judge::Opponent => Some(On::Opponent),
            Judge::Beside => Some(On::Analyst),
            Judge::Computer => Some(On::Computer),
            Judge::Watching | Judge::Missing(_) => None,
        };
        let wanted = work.judge.filter(|_| !searching && !hinting).zip(judge_on);
        self.tutor_judge(wanted);
        let share_on = match sources.share {
            ShareFrom::Opponent => Some(On::Opponent),
            ShareFrom::Beside => Some(On::Maia),
            ShareFrom::Tree => None,
        };
        let wanted = work.share.filter(|_| !searching).zip(share_on);
        self.tutor_share(wanted);
    }

    /// The judge's job: `wanted`, kept if it runs already, else started in place of the one
    /// before.
    fn tutor_judge(&mut self, wanted: Option<(JudgeWork, On)>) {
        let same = |job: &Job, work: &JudgeWork, on: On| {
            let (ply, position, what) = match work {
                JudgeWork::Lines { ply, position, .. } => (*ply, position, What::Lines),
                JudgeWork::After { ply, position, .. } => (*ply, position, What::After),
            };
            job.on == on && job.ply == ply && &job.position == position && job.what == what
        };
        if let Some(job) = self.tutor.judge.clone() {
            let kept = wanted.as_ref().is_some_and(|(w, on)| same(&job, w, *on));
            if kept && self.tutor_running(&job) {
                return;
            }
            if !kept {
                self.tutor_stop(&job);
                self.tutor.judge = None;
            }
        }
        // Wanted and not running (cancelled for a hint, or the work changed): started again. A
        // job over keeps its place on its worker (it is not run twice), and is no longer wanted
        // once its news are in.
        let Some((work, on)) = wanted else {
            return;
        };
        let id = self.tutor.id();
        let infos = self.infos_tx.clone();
        let job = match work {
            JudgeWork::Lines {
                ply,
                position,
                history,
                lines,
                infinite,
                depth,
            } => {
                let limits = Limits {
                    infinite,
                    depth: (!infinite).then_some(depth),
                    ..Limits::default()
                };
                let Some(worker) = self.tutor_worker(on) else {
                    return;
                };
                worker.analyze(id, position.clone(), history, limits, lines, infos);
                Job {
                    id,
                    on,
                    ply,
                    position,
                    what: What::Lines,
                }
            }
            JudgeWork::After {
                ply,
                position,
                history,
                depth,
            } => {
                let limits = Limits {
                    depth: Some(depth),
                    ..Limits::default()
                };
                let Some(worker) = self.tutor_worker(on) else {
                    return;
                };
                // A search, which answers once over: done, even without a score (a computer
                // that does not answer), it is not asked again.
                worker.search_reporting(id, position.clone(), history, limits, infos);
                Job {
                    id,
                    on,
                    ply,
                    position,
                    what: What::After,
                }
            }
        };
        self.tutor.route(job.clone());
        self.tutor.judge = Some(job);
    }

    /// Maia's policy: asked once for a position, kept while it runs.
    fn tutor_share(&mut self, wanted: Option<(ShareWork, On)>) {
        if let Some(job) = self.tutor.share.clone() {
            let kept = wanted.as_ref().is_some_and(|(w, on)| {
                job.on == *on && job.ply == w.ply && job.position == w.position
            });
            if kept {
                return;
            }
            self.tutor_stop(&job);
            self.tutor.share = None;
        }
        let Some((work, on)) = wanted else {
            return;
        };
        let id = self.tutor.id();
        let replies = self.policies_tx.clone();
        let Some(worker) = self.tutor_worker(on) else {
            return;
        };
        worker.policy(
            id,
            work.position.clone(),
            work.history,
            work.ratings,
            replies,
        );
        let job = Job {
            id,
            on,
            ply: work.ply,
            position: work.position,
            what: What::Policy,
        };
        self.tutor.route(job.clone());
        self.tutor.share = Some(job);
    }

    /// An analysis's news, to the tutor if its id is one of the tutor's jobs (or an opponent's
    /// search it hears); else given back.
    pub(crate) fn tutor_info(
        &mut self,
        info: femtochess_engines::worker::Info,
    ) -> Option<femtochess_engines::worker::Info> {
        let Some(job) = self.tutor.job(info.id).cloned() else {
            return Some(info);
        };
        if job.what == What::Lines {
            self.tell_lines(&job, &info.analysis);
        }
        let kind = match job.what {
            What::Lines => Lines::Many,
            What::After | What::Policy => Lines::One,
        };
        self.tell_tutor(&job, Heard::Lines(kind, info.analysis));
        None
    }

    /// A search of the tutor's is over (its answer counts for nobody).
    pub(crate) fn tutor_searched(&mut self, id: u64) {
        if let Some(job) = self.tutor.job(id).cloned()
            && job.what == What::After
        {
            self.tell_tutor(&job, Heard::Searched);
        }
    }

    /// Maia's policy, for the position its job was about.
    pub(crate) fn tutor_policy(&mut self, policy: femtochess_engines::worker::Policy) {
        let Some(job) = self.tutor.job(policy.id).cloned() else {
            return;
        };
        if let Some(moves) = policy.moves {
            self.tell_tutor(&job, Heard::Policy(moves));
        }
    }

    /// What `job` says of its position.
    fn tell_tutor(&mut self, job: &Job, heard: Heard) {
        self.tell(HostEvent::Engine(EngineNews::Tutor(News {
            ply: job.ply,
            position: job.position.clone(),
            heard,
        })));
    }

    /// The judge's lines in the log: the first deep enough to judge a move, then the deepest it
    /// goes (one line or two a position).
    fn tell_lines(&mut self, job: &Job, analysis: &Analysis) {
        if analysis.depth < MIN_DEPTH {
            return;
        }
        let told = self
            .tutor
            .told_lines
            .filter(|&(id, _)| id == job.id)
            .map(|(_, depth)| depth);
        if told.is_some_and(|depth| depth >= DEEP_DEPTH || analysis.depth < DEEP_DEPTH) {
            return;
        }
        self.tutor.told_lines = Some((job.id, analysis.depth));
        let mover = job.position.turn();
        let lines: Vec<String> = analysis
            .lines
            .iter()
            .filter_map(|line| {
                let m = *line.moves.first()?;
                let san = SanPlus::from_move(job.position.clone(), m);
                Some(match line.score {
                    Some(score) => format!("{san} {}", pawns(score, mover)),
                    None => san.to_string(),
                })
            })
            .collect();
        info!(
            "tutor: the judge's lines before {}, depth {}: {}",
            move_number(&job.position),
            analysis.depth,
            lines.join(", ")
        );
    }

    /// The moves' players' shares and verdicts in the log, each once, as they come.
    fn tell_moves(&mut self) {
        let game = self.session.game();
        if self.tutor.told.0 != self.session.game_id() {
            self.tutor.told = (self.session.game_id(), Vec::new());
        }
        let told = &mut self.tutor.told.1;
        told.resize(game.ply_count(), None);
        for (ply, (&m, before)) in game.moves().iter().zip(game.positions()).enumerate() {
            let slot = told[ply].get_or_insert(Told {
                m,
                share: false,
                verdict: false,
            });
            // Taken back and played again: another move.
            if slot.m != m {
                *slot = Told {
                    m,
                    share: false,
                    verdict: false,
                };
            }
            let moved = || {
                format!(
                    "{} {}",
                    move_number(before),
                    SanPlus::from_move(before.clone(), m)
                )
            };
            if !slot.share
                && let Some(share) = self.ui.tutor_share(ply)
            {
                slot.share = true;
                info!(
                    "tutor: {}: {} (from {})",
                    moved(),
                    players_text(Language::En, share),
                    if share.maia {
                        "Maia"
                    } else {
                        "the opening tree"
                    }
                );
            }
            if !slot.verdict
                && let Some(verdict) = self.ui.tutor_verdict(ply)
            {
                slot.verdict = true;
                let mover = before.turn();
                let after = verdict
                    .after
                    .map(|after| format!(" → {}", pawns(after, mover)))
                    .unwrap_or_default();
                let reason = verdict
                    .reason
                    .map(|reason| format!(", {reason:?}"))
                    .unwrap_or_default();
                info!(
                    "tutor: {} {}: {}{after} at depth {}{reason}{}",
                    moved(),
                    verdict.mark.map_or("(no mark)", |mark| mark.symbol()),
                    pawns(verdict.before, mover),
                    verdict.depth,
                    if verdict
                        .mark
                        .is_some_and(femtochess_ui_model::tutor::Mark::stops)
                    {
                        "; it stops the game on the tutor's screen"
                    } else {
                        ""
                    }
                );
            }
        }
    }

    /// Says a verdict with the voice ([`sentences`]), each sentence after the other.
    pub(crate) fn say_tutor(&mut self, said: &Said) {
        for sentence in sentences(said) {
            self.speak(sentence);
        }
    }
}

/// What the voice says of a verdict, with the PicoChess voices' tutor clips, as PicoChess says
/// them: its chime, the mark ("very bad move", "bad move", "dubious move"); for a `??`, the
/// threat and the better move ("threat move is …", "hint move is …"). One sentence each: a voice
/// without a clip (French and Spanish have only the chime) says the others.
pub(crate) fn sentences(said: &Said) -> Vec<Vec<String>> {
    use femtochess_audio::voice;
    use femtochess_ui_model::tutor::Mark;
    let mark = match said.mark {
        Mark::Blunder => "pico.verybadmove",
        Mark::Mistake => "pico.badmove",
        Mark::Dubious => "pico.dubiousmove",
        Mark::Brilliant | Mark::Good | Mark::Interesting => return Vec::new(),
    };
    let mut sentences = vec![
        vec!["pico.picotutor_notify".to_string()],
        vec![mark.to_string()],
    ];
    if said.mark == Mark::Blunder {
        for (clip, line) in [
            ("pico.picotutor_threatmove", &said.threat),
            ("pico.picotutor_hintmove", &said.better),
        ] {
            if let Some((position, m)) = line {
                let mut ids = vec![clip.to_string()];
                ids.extend(voice::move_clips(position, *m));
                sentences.push(ids);
            }
        }
    }
    sentences
}

/// The move number before a move from `position`: "5." for White's, "5..." for Black's.
fn move_number(position: &Chess) -> String {
    let dots = if position.turn() == Color::White {
        "."
    } else {
        "..."
    };
    format!("{}{dots}", position.fullmoves())
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::shakmaty::uci::UciMove;
    use femtochess_ui_model::tutor::Mark;

    /// A blunder: the chime, "very bad move", the threat, the better move; a lesser mark, its
    /// sentence alone; a good move, nothing.
    #[test]
    fn a_verdict_is_said_with_its_threat_and_the_better_move() {
        let legal = |position: &Chess, uci: &str| {
            let uci: UciMove = uci.parse().expect("UCI");
            uci.to_move(position).expect("legal")
        };
        let start = Chess::default();
        let mut after = start.clone();
        after.play_unchecked(legal(&start, "g2g4"));
        let said = |mark| Said {
            mark,
            threat: Some((after.clone(), legal(&after, "e7e5"))),
            better: Some((start.clone(), legal(&start, "e2e4"))),
        };
        assert_eq!(
            sentences(&said(Mark::Blunder)),
            [
                vec!["pico.picotutor_notify"],
                vec!["pico.verybadmove"],
                vec!["pico.picotutor_threatmove", "sq.e5.end"],
                vec!["pico.picotutor_hintmove", "sq.e4.end"],
            ]
        );
        assert_eq!(
            sentences(&said(Mark::Mistake)),
            [vec!["pico.picotutor_notify"], vec!["pico.badmove"]]
        );
        assert!(sentences(&said(Mark::Good)).is_empty());
    }
}
