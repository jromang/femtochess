//! Gaia's searches, on the caller's thread, each with its helper: it turns FemtoChess's stop into
//! Gaia's, and reads what Gaia writes as it goes deeper.

use std::panic::resume_unwind;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use femtochess_engines::uci::{InfoReader, read_move};
use femtochess_engines::{Analysis, Engine, EngineError, Limits, SearchResult, StopFlag};
use gaiachess::threads::STOP;
use log::warn;
use shakmaty::{Chess, Position};

use crate::position::{gaia_position, search_limits};
use crate::{Gaia, GaiaError, HELPER_STACK};

/// How often the helper looks at FemtoChess's stop: well within the 50 ms an engine has to stop.
const WATCH: Duration = Duration::from_millis(5);

/// Who is told what Gaia sees as it goes deeper.
type Report<'a> = &'a mut (dyn FnMut(Analysis) + Send);

/// What a search is for.
enum Mode<'a> {
    /// A move.
    Play,
    /// A move, and the best lines, `lines` of them, told as they come.
    Analyze { lines: usize, report: Report<'a> },
}

/// Gaia's protocol lines (`info`, `bestmove`) go to a channel until this is dropped, which ends
/// the channel. The rest of the time they are dropped.
struct Listening(());

impl Listening {
    fn start() -> (Listening, Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        gaiachess::out::set_sink(Some(Box::new(move |line: &str| {
            // Nobody reads without a helper: the search goes on.
            let _ = tx.send(line.to_string());
        })));
        (Listening(()), rx)
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        gaiachess::out::set_sink(None);
    }
}

/// The helper's work, until the lines end: their last analysis.
fn follow(
    position: &Chess,
    stop: &StopFlag,
    lines: &Receiver<String>,
    mut report: Option<Report>,
) -> Analysis {
    let mut seen = InfoReader::default();
    loop {
        // Stopped, it says so again until the search returns: the search lowers Gaia's flag as it
        // starts, which may come after.
        if stop.is_stopped() {
            STOP.store(true, Ordering::Relaxed);
        }
        match lines.recv_timeout(WATCH) {
            Ok(line) => {
                let analysis = seen.read(&line, position);
                if let (Some(analysis), Some(report)) = (analysis, &mut report) {
                    report(analysis.clone());
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return seen.into_analysis(),
        }
    }
}

impl Gaia {
    /// Searches `position`: Gaia's move, `None` if it has none.
    fn search(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        mode: Mode,
    ) -> Result<Option<SearchResult>, EngineError> {
        let gaia = gaia_position(position, history).map_err(EngineError::no_search)?;
        let (lines, report) = match mode {
            Mode::Play => (1, None),
            Mode::Analyze { lines, report } => (lines.max(1), Some(report)),
        };
        self.pool.multi_pv = lines;
        // Without its helper, a search within limits still ends at them. But nothing would stop an
        // endless one (thinking on the player's time), and nobody would tell an analysis.
        let needed = report.is_some() || limits.infinite;
        let (listening, written) = Listening::start();
        let (best, ponder, seen) = thread::scope(|scope| {
            let helper = thread::Builder::new()
                .name("gaia-helper".into())
                .stack_size(HELPER_STACK)
                .spawn_scoped(scope, move || {
                    follow(position, &limits.stop, &written, report)
                });
            let helper = match helper {
                Err(e) if needed => {
                    return Err(EngineError::no_search(GaiaError::Helper(e)));
                }
                Err(e) => {
                    warn!("Gaia searches without its helper: {e}");
                    None
                }
                Ok(helper) => Some(helper),
            };
            let limits = search_limits(position, limits);
            let (best, ponder) = self.pool.start_search(&gaia, limits);
            // The helper reads the lines written so far, then ends.
            drop(listening);
            let seen = helper.map(|h| h.join().unwrap_or_else(|panic| resume_unwind(panic)));
            Ok((best, ponder, seen.unwrap_or_default()))
        })?;
        let Some(best) = read_move(position, &best.to_uci()) else {
            return Ok(None);
        };
        let mut after = position.clone();
        after.play_unchecked(best);
        let line = seen.lines.first();
        Ok(Some(SearchResult {
            best,
            ponder: ponder.and_then(|m| read_move(&after, &m.to_uci())),
            // Stopped, it may play another move than its last line's.
            score: line
                .filter(|l| l.moves.first() == Some(&best))
                .and_then(|l| l.score),
        }))
    }

    /// [`Gaia::search`], its failure kept for [`Engine::failure`].
    fn answer(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        mode: Mode,
    ) -> Option<SearchResult> {
        let found = self.search(position, history, limits, mode);
        self.failed = found.as_ref().err().cloned();
        found.unwrap_or_default()
    }
}

impl Engine for Gaia {
    fn name(&self) -> &'static str {
        "Gaia"
    }

    /// None: Gaia plays at full strength.
    fn set_option(&mut self, _name: &str, _value: &str) {}

    fn new_game(&mut self) {
        self.pool.clear();
    }

    fn failure(&self) -> Option<EngineError> {
        self.failed.clone()
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        self.answer(position, history, limits, Mode::Play)
    }

    /// The one-line analysis within the same limits: the same search as [`Engine::go`]'s.
    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: Report,
    ) -> Option<SearchResult> {
        self.analyze(position, history, limits, 1, report)
    }

    /// Gaia's own lines, as it goes deeper: `report` is called from its helper's thread.
    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: Report,
    ) -> Option<SearchResult> {
        self.answer(position, history, limits, Mode::Analyze { lines, report })
    }
}
