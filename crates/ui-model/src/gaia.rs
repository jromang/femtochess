//! What is known of the position on the board while Gaia watches it, or once a hint is asked for:
//! Gaia's news, the card's opening tree, Lichess's help. Each is kept with the number of what it
//! answers, and shown only while the session still waits for that one.

use femtochess_core::commands::Mode;
use femtochess_core::session::Session;
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{Move, Position};
use femtochess_engines::Analysis;
use femtochess_platform::Part;

use crate::{OnlineRequest, Ui, analysis, figurine, tutor};

/// The card's opening tree, read a position at a time.
pub type SharedTree = std::sync::Arc<
    std::sync::Mutex<femtochess_otree::Tree<Box<dyn femtochess_platform::ReadSeek>>>,
>;

impl Ui {
    /// Gaia's news of the analysis `id`: kept while it is the session's; in Observe, the
    /// tutor's lines of the position too.
    pub fn on_analysis(&mut self, session: &Session, id: u64, analysis: Analysis) {
        if session.analysis_id() == Some(id) {
            if session.mode() == Mode::Observe && self.tutor_on(session) {
                let game = session.game();
                self.on_tutor_lines(
                    game.ply_count(),
                    game.current(),
                    analysis.clone(),
                    tutor::Lines::Many,
                );
            }
            self.analysis = Some((id, analysis));
        }
    }

    /// Gaia analyses a new position (`id`): what the card's opening tree knows of it, and what
    /// to ask Lichess (never online: the session asks no analysis there; nothing without the
    /// network). Lichess's explorer is not asked about a position the tree knows.
    pub fn on_analyze(&mut self, session: &Session, id: u64) -> Option<OnlineRequest> {
        if session.analysis_id() != Some(id) || !session.watching() {
            return None;
        }
        let position = session.game().current();
        let known = self
            .tree
            .as_ref()
            .and_then(|(tree, _)| tree.lock().ok()?.moves(position).ok())
            .unwrap_or_default();
        let mut ask = analysis::ask(position, self.signed_in(), self.player_rating().elo);
        if !known.is_empty() {
            ask.explorer = None;
        }
        self.tree_moves = Some((id, known));
        self.missing(Part::Wifi)
            .is_none()
            .then_some(OnlineRequest::Analyse { id, ask })
    }

    /// A handle for read-only position lookups off the screen thread.
    pub fn opening_tree(&self) -> Option<SharedTree> {
        self.tree.as_ref().map(|(tree, _)| tree.clone())
    }

    /// The card's opening tree, for the analysis.
    pub fn set_tree(
        &mut self,
        tree: femtochess_otree::Tree<Box<dyn femtochess_platform::ReadSeek>>,
    ) {
        let header = tree.header().clone();
        self.tree = Some((std::sync::Arc::new(std::sync::Mutex::new(tree)), header));
    }

    /// What the opening tree knows of the position on the board, with what the tree holds.
    pub(crate) fn current_tree(
        &self,
        session: &Session,
    ) -> Option<(&[femtochess_otree::TreeMove], &femtochess_otree::Header)> {
        let (id, moves) = self.tree_moves.as_ref()?;
        let (_, header) = self.tree.as_ref()?;
        (session.analysis_id() == Some(*id) && !moves.is_empty())
            .then_some((moves.as_slice(), header))
    }

    /// Lichess's help to the analysis `id`: kept while it is the session's.
    pub(crate) fn on_lichess_help(
        &mut self,
        session: &Session,
        id: u64,
        help: femtochess_lichess::analysis::Help,
    ) {
        if session.analysis_id() == Some(id) {
            self.lichess_help = Some((id, help));
        }
    }

    /// Lichess's help, if it is of the position on the board.
    pub(crate) fn current_help(
        &self,
        session: &Session,
    ) -> Option<&femtochess_lichess::analysis::Help> {
        self.lichess_help
            .as_ref()
            .filter(|(id, _)| session.analysis_id() == Some(*id))
            .map(|(_, h)| h)
    }

    /// The hint asked with `id`: kept while it is the session's.
    pub fn on_hint(&mut self, session: &Session, id: u64, best: Move) {
        let position = session.game().current();
        if session.hint_id() == Some(id) && position.is_legal(best) {
            let san = SanPlus::from_move(position.clone(), best).to_string();
            self.hint = Some((id, figurine(&san, position.turn()), best));
        }
    }

    /// Gaia's latest news, if they are of the position on the board.
    pub(crate) fn current_analysis(&self, session: &Session) -> Option<&Analysis> {
        self.analysis
            .as_ref()
            .filter(|(id, _)| session.analysis_id() == Some(*id))
            .map(|(_, a)| a)
    }

    /// The hint, while it is of the position on the board.
    pub(crate) fn current_hint(&self, session: &Session) -> Option<&str> {
        self.hint
            .as_ref()
            .filter(|(id, ..)| session.hint_id() == Some(*id))
            .map(|(_, h, _)| h.as_str())
    }

    /// The hint's move, while it is of the position on the board (for the board's lights).
    pub fn hint_move(&self, session: &Session) -> Option<Move> {
        self.hint
            .as_ref()
            .filter(|(id, ..)| session.hint_id() == Some(*id))
            .map(|&(_, _, m)| m)
    }

    pub fn engine_lines(&self, session: &Session) -> Vec<String> {
        self.current_analysis(session)
            .into_iter()
            .flat_map(|a| a.lines.iter())
            .take(5)
            .map(|line| {
                format!(
                    "{}  {}",
                    analysis::eval_text(line.score, session.game().current().turn()),
                    analysis::line_text(session.game().current(), &line.moves, 8)
                )
            })
            .collect()
    }
}
