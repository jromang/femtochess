//! A browser explores one diagram at a time. Only the browser keeps trial moves.
//! Neither engine news nor card lookups enter the game's reply or tutor queues.
use super::*;
use femtochess_core::shakmaty::Chess;
use femtochess_engines::{Analysis, Line, Score};
use serde_json::{Value, json};
use std::sync::Mutex;

const TIMEOUT: Duration = Duration::from_secs(15);
const REVIEW_THINK: Duration = Duration::from_millis(700);
const THINK: Duration = Duration::from_secs(4);
const LINES: usize = 3;
const PLIES: usize = 10;

#[derive(Default)]
pub(super) struct Explorer {
    revision: u32,
    active: Option<Box<Trial>>,
    // Even when the browser steps through positions faster than the SD card or
    // UCI bridge, wait for the previous job to finish before dispatching another.
    reading: Option<Receiver<Card>>,
    engine: Option<Arc<Mutex<Option<Info>>>>,
}

struct Card {
    revision: u32,
    moves: Vec<femtochess_otree::TreeMove>,
    table: Option<Analysis>,
}

#[derive(PartialEq)]
enum Stage {
    Read,
    Search,
    Thinking,
    Done,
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
    position: Chess,
    revision: u32,
    last_poll: Duration,
    stage: Stage,
    moves: Vec<femtochess_otree::TreeMove>,
    analysis: Analysis,
}

impl Trial {
    fn search_id(&self) -> u64 {
        // Separate from the tutor's 1 << 62 and the session's low ids.
        (1 << 61) | u64::from(self.revision)
    }

    fn current(&self, app: &App) -> bool {
        let available = match self.purpose {
            Purpose::Explore { .. } => app.session.suspended(),
            Purpose::Review => app.review_ready(),
        };
        available
            && !app.session.remote()
            && !app.ui.phone_mode()
            && self.game == app.session.game_id()
            && self.ply == app.session.game().ply_count()
            && app.now().saturating_sub(self.last_poll) < TIMEOUT
    }

    fn status(&self, app: &App) -> Value {
        let position = &self.position;
        if self.purpose == Purpose::Review {
            if self.stage != Stage::Done {
                return json!({"busy":true});
            }
            // No principal variation exists after mate, stalemate or a dead position.
            let turn = position.turn();
            if position.is_game_over() {
                let (score, share) = match (position.is_checkmate(), turn) {
                    (true, Color::White) => ("0-1", 0.0),
                    (true, Color::Black) => ("1-0", 1.0),
                    _ => ("½-½", 0.5),
                };
                return json!({"busy":false,"score":score,"share":share});
            }
            let line = self.analysis.lines.first();
            let score = line.and_then(|l| l.score);
            let best = line
                .and_then(|l| l.moves.first())
                .map(|m| m.to_uci(CastlingMode::Standard).to_string());
            return json!({"busy":false, "score":ui_model::eval_text(score,turn),
                "share":score.map(|s|ui_model::white_share(Some(s),turn)), "best":best});
        }
        let opening = app.ui.openings().of_position(position);
        let moves: Vec<_> = self
            .moves
            .iter()
            .map(|m| {
                let r = m.total();
                json!({"uci": m.mv.to_uci(CastlingMode::Standard).to_string(),
                "wins":r.wins, "draws":r.draws, "losses":r.losses, "rating":m.mean_rating})
            })
            .collect();
        let lines: Vec<_> = self.analysis.lines.iter().map(|line| {
            let moves: Vec<_> = line.moves.iter().take(PLIES)
                .map(|m| m.to_uci(CastlingMode::Standard).to_string()).collect();
            let dtz = match line.score {
                Some(Score::Tablebase { dtz,.. }) => dtz,
                _ => None,
            };
            json!({"moves":moves,"score":ui_model::eval_text(line.score, position.turn()),"dtz":dtz})
        }).collect();
        let syzygy = self
            .analysis
            .lines
            .first()
            .is_some_and(|l| matches!(l.score, Some(Score::Tablebase { .. })));
        json!({"revision":self.revision,"busy":self.stage!=Stage::Done,
            "opening":opening.map(|o|format!("{} · {}",o.eco,o.name)),
            "moves":moves, "depth":self.analysis.depth, "lines":lines,
            "source": if syzygy {"Syzygy"} else if app.engines.computer.is_some() {"UCI / Gaia"} else {"Gaia"}})
    }
}

impl App {
    /// Physical exercises reuse setup so the game never consumes a practice move.
    pub(super) fn practice_ready(&self) -> bool {
        let s = &self.session;
        self.variations.active.is_none()
            && !s.remote()
            && !self.ui.phone_mode()
            && self.ui.update_idle()
            && !self.ui.game_in_progress(s)
            && !s.replaying()
            && !s.watching()
            && self.hinting.is_none()
            && (!s.board_lost() || self.occupancy.is_some())
    }

    /// A replay analysis may borrow the analyst only while live play is idle.
    /// Check again each tick, even if the browser has stopped polling.
    pub(super) fn review_ready(&self) -> bool {
        let s = &self.session;
        !s.remote()
            && !s.suspended()
            && !s.replaying()
            && !s.watching()
            && !self.ui.phone_mode()
            && self.ui.update_idle()
            && !self.ui.game_in_progress(s)
            && s.clock().running().is_none()
            && !(s.phase() == Phase::HumanToMove
                && s.mode() == femtochess_core::commands::Mode::Brain)
            && self.hinting.is_none()
            && self.tutor_idle()
    }

    /// Called only after the paired, offline, game id, ply and FEN checks.
    pub(super) fn variation_action(&mut self, op: &str, a: &Value) -> Option<Value> {
        let now = self.now();
        let purpose = if let Some(trial) = &self.variations.active {
            if a["revision"].as_u64() != Some(u64::from(trial.revision)) || !trial.current(self) {
                return None;
            }
            trial.purpose
        } else {
            if !a["revision"].is_null() || self.hinting.is_some() {
                return None;
            }
            match op {
                "explore"
                    if a["paused"].as_bool() == Some(self.session.suspended())
                        && a["confirmed"] == true =>
                {
                    Purpose::Explore {
                        resume: !self.session.suspended(),
                    }
                }
                "reviewPosition" if self.review_ready() => Purpose::Review,
                _ => return None,
            }
        };
        match op {
            "endExplore" => {
                self.stop_variation();
                // Keep the clocks stopped if the player also tried a move on
                // the physical board. The live view will show the corrections.
                if matches!(purpose, Purpose::Explore { resume: true })
                    && self
                        .session
                        .actual_board()
                        .is_none_or(|board| board == self.session.game().current().board())
                {
                    self.command(Command::CloseSetup);
                }
                Some(json!(true))
            }
            "exploreStatus" => {
                self.variations.active.as_mut()?.last_poll = now;
                Some(self.variations.active.as_ref()?.status(self))
            }
            "explore" | "reviewPosition"
                if (op == "reviewPosition") == (purpose == Purpose::Review) =>
            {
                let position = web::diagram(a["value"].as_str()?)?;
                if purpose != Purpose::Review {
                    if !self.session.suspended() {
                        self.command(Command::OpenSetup);
                    }
                    if !self.session.suspended() {
                        return None;
                    }
                    self.session.require_position_on_resume();
                }
                self.stop_variation();
                self.variations.revision = self.variations.revision.wrapping_add(1);
                let revision = self.variations.revision;
                self.variations.active = Some(Box::new(Trial {
                    game: self.session.game_id(),
                    ply: self.session.game().ply_count(),
                    purpose,
                    position,
                    revision,
                    last_poll: now,
                    stage: Stage::Read,
                    moves: Vec::new(),
                    analysis: Analysis::default(),
                }));
                Some(json!(revision))
            }
            _ => None,
        }
    }

    pub(super) fn stop_variation(&mut self) {
        if let Some(trial) = self.variations.active.take() {
            for worker in [&mut self.engine, &mut self.analyst].into_iter().flatten() {
                if worker.current_id() == Some(trial.search_id()) {
                    worker.cancel();
                }
            }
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
        let explorer = &mut self.variations;
        if let Some(rx) = &explorer.reading {
            let card = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                other => other.ok(),
            };
            explorer.reading = None;
            if let (Some(t), Some(data)) = (&mut explorer.active, card)
                && t.revision == data.revision
            {
                t.moves = data.moves;
                if let Some(table) = data.table {
                    t.analysis = table;
                    t.stage = Stage::Done;
                }
            }
        }
        if let Some(slot) = &explorer.engine {
            // Check completion before draining, so the final report cannot be missed.
            let done = Arc::strong_count(slot) == 1;
            if let Some(info) = slot.try_lock().ok().and_then(|mut slot| slot.take())
                && let Some(t) = &mut explorer.active
                && t.search_id() == info.id
            {
                t.analysis = info.analysis;
            }
            if !done {
                return;
            }
            explorer.engine = None;
            if let Some(t) = &mut explorer.active
                && t.stage == Stage::Thinking
            {
                t.stage = Stage::Done;
            }
        }
        let Some(t) = &mut explorer.active else {
            return;
        };
        if t.stage == Stage::Read {
            t.stage = Stage::Search;
            if t.purpose == Purpose::Review && t.position.is_game_over() {
                t.stage = Stage::Done;
                return;
            }
            let tree = if t.purpose == Purpose::Review {
                None
            } else {
                self.ui.opening_tree()
            };
            let tables = self
                .engines
                .tables
                .clone()
                .filter(|tb| t.position.board().occupied().count() <= tb.max_pieces());
            if tree.is_some() || tables.is_some() {
                let position = t.position.clone();
                let revision = t.revision;
                let (tx, rx) = mpsc::sync_channel(1);
                let job = move || {
                    let mut moves = tree
                        .and_then(|tree| tree.lock().ok()?.moves(&position).ok())
                        .unwrap_or_default();
                    moves.sort_by_key(|m| std::cmp::Reverse(m.total().games()));
                    moves.truncate(8);
                    let table = tables
                        .and_then(|t| t.moves(&position))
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
                    let _ = tx.send(Card {
                        revision,
                        moves,
                        table,
                    });
                };
                if self.threads.spawn(LOAD_THREAD, Box::new(job)).is_ok() {
                    explorer.reading = Some(rx);
                    return;
                }
            }
        }
        if t.stage != Stage::Search {
            return;
        }
        if t.position.is_game_over()
            || (self.maia && !self.capabilities.maia_and_gaia && self.engines.has_gaia())
        {
            // Never evict a game's Maia just to inspect a variation.
            t.stage = Stage::Done;
            return;
        }
        let position = t.position.clone();
        let id = t.search_id();
        let (think, lines) = match t.purpose {
            Purpose::Review => (REVIEW_THINK, 1),
            Purpose::Explore { .. } => (THINK, LINES),
        };
        t.stage = Stage::Thinking;
        let Some(worker) = self.analyst() else {
            if let Some(t) = &mut self.variations.active {
                t.stage = Stage::Done;
            }
            return;
        };
        let latest = Arc::new(Mutex::new(None));
        let out = latest.clone();
        let limits = Limits {
            movetime: Some(think),
            ..Limits::default()
        };
        worker.analyze_with(
            id,
            position.clone(),
            vec![position],
            limits,
            lines,
            move |mut info| {
                info.analysis.lines.truncate(lines);
                for line in &mut info.analysis.lines {
                    line.moves.truncate(PLIES);
                }
                if let Ok(mut slot) = out.lock() {
                    *slot = Some(info);
                }
            },
        );
        self.variations.engine = Some(latest);
    }
}
