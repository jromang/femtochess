//! What is known of the position on the board while Gaia watches it, or once a hint is asked for:
//! Gaia's news, the card's opening tree, Lichess's help. Each is kept with the number of what it
//! answers, and shown only while the session still waits for that one.

use std::time::Duration;

use femtochess_core::commands::Mode;
use femtochess_core::session::{Phase, Session};
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{Chess, Move, Position};
use femtochess_engines::{Analysis, Score};
use femtochess_otree::{Header, TreeMove};
use femtochess_platform::Part;

use crate::game::watch_actions;
use crate::home::with_home;
use crate::navigation::GamePage;
use crate::{
    Action, AnalysisView, Applied, Command, OnlineRequest, Ui, analysis, figurine, text, tutor,
};

/// A position to look up in the card's opening tree.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeRequest {
    pub asked_for: TreeFor,
    pub position: Chess,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeFor {
    /// Gaia's analysis, by its number.
    Analysis(u64),
    /// The tutor: the position's place in the game.
    Tutor { ply: usize },
}

/// What the opening tree knows of it: nothing when it is not there.
#[derive(Clone, Debug)]
pub struct TreeNews {
    pub request: TreeRequest,
    pub moves: Vec<TreeMove>,
}

/// What is known of the position on the board, each with the number of what it answers.
#[derive(Clone, Debug, Default)]
pub(crate) struct Watched {
    /// Gaia's latest news.
    pub(crate) analysis: Option<(u64, Analysis)>,
    /// The hint, and its move.
    pub(crate) hint: Option<(u64, String, Move)>,
    /// Lichess's help to the analysis.
    pub(crate) help: Option<(u64, femtochess_lichess::analysis::Help)>,
    /// What the card's opening tree knows.
    pub(crate) tree_moves: Option<(u64, Vec<TreeMove>)>,
}

impl Ui {
    /// Gaia's analysis, when it is what the game shows: in the analysis mode, or asked for while
    /// Gaia observes.
    pub(crate) fn analysis_screen(&self, session: &Session) -> Option<AnalysisView> {
        let lang = self.language();
        let asked = self.root.game == GamePage::Analysis;
        let shown = session.watching()
            && session.phase() == Phase::HumanToMove
            && (session.mode() == Mode::Analysis || asked);
        if !shown {
            return None;
        }
        let actions = if asked && session.mode() != Mode::Analysis {
            vec![Action::new(text::close(lang), Command::CloseAnalysis)]
        } else {
            let mut actions = watch_actions(lang, session.mode());
            // Gaia analysing is no game in progress: Home.
            if !self.game_in_progress(session) {
                with_home(lang, &mut actions, session.game().ply_count() == 0);
            }
            actions
        };
        let position = session.game().current();
        let help = self.current_help(session);
        // The tables on the card first, then Lichess's (6 and 7 pieces), then Gaia's search.
        let gaia = self.current_analysis(session);
        let local_tables = gaia
            .and_then(|a| a.lines.first())
            .is_some_and(|l| matches!(l.score, Some(Score::Tablebase { .. })));
        let online_tables = help
            .and_then(|h| h.tablebase.as_ref())
            .and_then(|t| analysis::tablebase_analysis(position, t));
        let analysed = if local_tables {
            gaia
        } else {
            online_tables.as_ref().or(gaia)
        };
        // What players do here: the card's opening tree, else Lichess's explorer or cloud.
        let rating = self.player_rating().elo;
        let players = self
            .current_tree(session)
            .and_then(|(moves, header)| {
                analysis::tree_section(lang, position, moves, header, rating)
            })
            .or_else(|| help.and_then(|h| analysis::lichess_section(lang, position, h, rating)));
        Some(analysis::analysis_view(
            lang, position, analysed, players, actions,
        ))
    }

    /// Gaia's news of the analysis `id`: kept while it is the session's; in Observe, the
    /// tutor's lines of the position too.
    pub(crate) fn on_analysis(&mut self, session: &Session, id: u64, analysis: Analysis) {
        if session.analysis_id() == Some(id) {
            if session.mode() == Mode::Observe && self.tutor_on(session) {
                let game = session.game();
                self.tutor.hear(tutor::News {
                    ply: game.ply_count(),
                    position: game.current().clone(),
                    heard: tutor::Heard::Lines(tutor::Lines::Many, analysis.clone()),
                });
            }
            self.gaia.analysis = Some((id, analysis));
        }
    }

    /// Gaia analyses a new position (`id`): what the card's opening tree knows of it is asked
    /// first, then Lichess ([`Ui::ask_lichess`]).
    pub(crate) fn on_analyze(&mut self, session: &Session, id: u64) -> Applied {
        let mut applied = Applied::default();
        if session.analysis_id() != Some(id) || !session.watching() {
            return applied;
        }
        if self.card.tree.is_some() {
            applied.tree = Some(TreeRequest {
                asked_for: TreeFor::Analysis(id),
                position: session.game().current().clone(),
            });
        } else {
            applied.online.extend(self.ask_lichess(session, id));
        }
        applied
    }

    /// The card's answer to a [`TreeRequest`].
    pub(crate) fn on_tree(&mut self, session: &Session, news: TreeNews, now: Duration) -> Applied {
        let mut applied = Applied::default();
        let TreeRequest {
            asked_for,
            position,
        } = news.request;
        match asked_for {
            TreeFor::Analysis(id) if session.analysis_id() == Some(id) => {
                self.gaia.tree_moves = Some((id, news.moves));
                applied.online.extend(self.ask_lichess(session, id));
            }
            // The board has left it.
            TreeFor::Analysis(_) => {}
            TreeFor::Tutor { ply } => {
                self.tutor.tree_read(ply, &position, news.moves);
                applied.tree = self.tutor_follow(session, now);
            }
        }
        applied
    }

    /// What to ask Lichess of the position Gaia analyses (never online: the session asks no
    /// analysis there; nothing without the network). Its explorer is not asked about a position
    /// the card's tree knows.
    fn ask_lichess(&self, session: &Session, id: u64) -> Option<OnlineRequest> {
        self.missing(Part::Wifi).is_none().then(|| {
            let position = session.game().current();
            let mut ask = analysis::ask(position, self.signed_in(), self.player_rating().elo);
            if self.current_tree(session).is_some() {
                ask.explorer = None;
            }
            OnlineRequest::Analyse { id, ask }
        })
    }

    /// What the opening tree knows of the position on the board, with what the tree holds.
    pub(crate) fn current_tree(&self, session: &Session) -> Option<(&[TreeMove], &Header)> {
        let (id, moves) = self.gaia.tree_moves.as_ref()?;
        let header = self.card.tree.as_ref()?;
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
            self.gaia.help = Some((id, help));
        }
    }

    /// Lichess's help, if it is of the position on the board.
    pub(crate) fn current_help(
        &self,
        session: &Session,
    ) -> Option<&femtochess_lichess::analysis::Help> {
        self.gaia
            .help
            .as_ref()
            .filter(|(id, _)| session.analysis_id() == Some(*id))
            .map(|(_, h)| h)
    }

    /// The hint asked with `id`: kept while it is the session's.
    pub(crate) fn on_hint(&mut self, session: &Session, id: u64, best: Move) {
        let position = session.game().current();
        if session.hint_id() == Some(id) && position.is_legal(best) {
            let san = SanPlus::from_move(position.clone(), best).to_string();
            self.gaia.hint = Some((id, figurine(&san, position.turn()), best));
        }
    }

    /// Gaia's latest news, if they are of the position on the board.
    pub(crate) fn current_analysis(&self, session: &Session) -> Option<&Analysis> {
        self.gaia
            .analysis
            .as_ref()
            .filter(|(id, _)| session.analysis_id() == Some(*id))
            .map(|(_, a)| a)
    }

    /// The hint, while it is of the position on the board.
    pub(crate) fn current_hint(&self, session: &Session) -> Option<&str> {
        self.gaia
            .hint
            .as_ref()
            .filter(|(id, ..)| session.hint_id() == Some(*id))
            .map(|(_, h, _)| h.as_str())
    }

    /// The hint's move, while it is of the position on the board (for the board's lights).
    pub fn hint_move(&self, session: &Session) -> Option<Move> {
        self.gaia
            .hint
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
