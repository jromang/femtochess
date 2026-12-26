//! The tutor's screen, its news, and what it writes in the saved game.

use femtochess_core::commands::Mode;
use femtochess_core::game::Game;
use femtochess_core::pgn::Annotation;
use femtochess_core::session::{FinishedGame, Session};
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{Chess, Color, Move, Position};
use femtochess_engines::Score;

use super::judge::{BAD_MOVE, Mark, VERY_BAD_MOVE};
use super::{PlayersShare, State, Verdict};
use crate::{Action, BoardView, Command, Language, Mark as SquareMark, Ui, figurine, text};

/// The moves of a better line written in the saved game.
const VARIATION_PLIES: usize = 6;

/// The tutor's screen (mock-up "Tutor"): the mark, the evaluation before and after, a small board
/// with the threat or the better move, the move and why it is bad, what players of the player's
/// rating play, and Take back or Keep it.
#[derive(Clone, Debug, PartialEq)]
pub struct TutorView {
    /// "??", "?".
    pub mark: String,
    /// "Blunder".
    pub name: String,
    /// "+0.3 → −2.6", from White's side.
    pub eval: String,
    /// After the move with the threat (a coral arrow), else before it with the better move.
    pub board: BoardView,
    pub threat: bool,
    /// The move, in figurines: "♘xe5".
    pub san: String,
    /// "loses a piece".
    pub reason: String,
    /// "Threat …♞xe5", or "Better ♗b5".
    pub line: String,
    /// "6% of players at 1500 play it", or nothing.
    pub players: String,
    /// Take back (the game's takeback), Keep it.
    pub actions: Vec<Action>,
}

/// A score from White's side, in pawns with one decimal: "+0.3", "−2.6" (a true minus sign),
/// "#3"; the tables' "1-0", "½-½".
pub fn pawns(score: Score, mover: Color) -> String {
    let text = match score {
        Score::Centipawns(cp) => {
            let cp = if mover == Color::White { cp } else { -cp };
            if cp.abs() >= 10_000 {
                crate::analysis::eval_text(Some(score), mover)
            } else if cp.abs() < 5 {
                "0.0".to_string()
            } else {
                format!("{:+.1}", f64::from(cp) / 100.0)
            }
        }
        other => crate::analysis::eval_text(Some(other), mover),
    };
    text.replace('-', "\u{2212}")
        .replace("1\u{2212}0", "1-0")
        .replace("0\u{2212}1", "0-1")
}

/// The evaluation before and after a move, from White's side: "+0.3 → −2.6".
fn eval_line(verdict: &Verdict, mover: Color) -> String {
    let before = pawns(verdict.before, mover);
    match verdict.after {
        Some(after) => format!("{before} → {}", pawns(after, mover)),
        None => before,
    }
}

/// A share in percent: one decimal under 1%, "<0.1%" under its half (none for none), else
/// none.
fn percent(lang: Language, share: f32) -> String {
    let percent = f64::from(share) * 100.0;
    let written = |value: f64, places: usize| text::percent_of(lang, value, places);
    if percent > 0.0 && percent < 0.05 {
        format!("<{}", written(0.1, 1))
    } else if percent > 0.0 && percent < 0.95 {
        written(percent, 1)
    } else {
        written(percent, 0)
    }
}

/// "6% of players at 1400–1599 play it": the tutor's screen's, the saved game's.
pub fn players_text(lang: Language, share: &PlayersShare) -> String {
    text::tutor_players(lang, &percent(lang, share.share), &share.rating)
}

/// "6% of players at 1500 play it", at the player's own rating: the game's news, on one line.
pub fn players_news(lang: Language, share: &PlayersShare) -> String {
    text::tutor_players(lang, &percent(lang, share.share), &share.near.to_string())
}

/// A move's annotation in the saved game.
fn annotation(
    lang: Language,
    before: &Chess,
    m: Move,
    mark: Mark,
    verdict: &Verdict,
    share: Option<&PlayersShare>,
) -> Annotation {
    let mover = before.turn();
    let mut parts = Vec::new();
    let better = verdict
        .best
        .first()
        .copied()
        .filter(|&b| b != m && before.is_legal(b));
    if mark.bad() {
        parts.push(eval_line(verdict, mover));
        if let Some(b) = better {
            let san = SanPlus::from_move(before.clone(), b).to_string();
            parts.push(text::tutor_pgn_better(
                lang,
                &san,
                &pawns(verdict.before, mover),
            ));
        }
    }
    if let Some(share) = share {
        parts.push(players_text(lang, share));
    }
    let comment = (!parts.is_empty()).then(|| format!("{}.", parts.join(". ")));
    Annotation {
        nag: Some(mark.nag()),
        comment,
        variation: if mark.bad() && better.is_some() {
            verdict.best.iter().copied().take(VARIATION_PLIES).collect()
        } else {
            Vec::new()
        },
    }
}

/// SAN in figurines for the opponent's move, with the ellipsis of a Black move: "…♞xe5".
fn figurine_after(san: &str, mover: Color) -> String {
    let figures = figurine(san, mover);
    match mover {
        Color::Black => format!("…{figures}"),
        Color::White => figures,
    }
}

impl Ui {
    /// Keep it: the tutor's screen goes, the move stays.
    pub(crate) fn keep_move(&mut self) {
        self.tutor.screen = None;
    }

    /// The tutor's screen, while it shows a verdict on a move still in the game.
    pub(crate) fn tutor_view(&self, session: &Session) -> Option<TutorView> {
        let ply = self.tutor.screen?;
        let game = session.game();
        if self.tutor.game != session.game_id()
            || game.moves().get(ply) != self.tutor.judged(ply).map(|j| &j.m)
        {
            return None;
        }
        let judged = self.tutor.judged(ply)?;
        let State::Done(verdict) = &judged.state else {
            return None;
        };
        let mark = verdict.mark?;
        let lang = self.language();
        let (m, before) = (judged.m, &judged.before);
        let mover = before.turn();
        let mut after = before.clone();
        after.play_unchecked(m);
        let side = if session.mode() == Mode::Observe {
            mover
        } else {
            session.human()
        };
        let threat = verdict
            .reply
            .first()
            .copied()
            .filter(|&t| after.is_legal(t));
        let better = verdict
            .best
            .first()
            .copied()
            .filter(|&b| b != m && before.is_legal(b));
        let squares = |mv: Move| mv.from().zip(Some(mv.to()));
        let (board, line, is_threat) = match (threat, better) {
            (Some(t), _) => {
                let marks: Vec<_> = squares(m)
                    .map(|(f, t)| vec![(f, SquareMark::Last), (t, SquareMark::Last)])
                    .unwrap_or_default();
                let san = SanPlus::from_move(after.clone(), t).to_string();
                (
                    crate::board::board_view(after.board(), side, &marks, &[], squares(t)),
                    text::tutor_threat(lang, &figurine_after(&san, !mover)),
                    true,
                )
            }
            (None, Some(b)) => {
                let san = SanPlus::from_move(before.clone(), b).to_string();
                (
                    crate::board::board_view(before.board(), side, &[], &[], squares(b)),
                    text::tutor_better(lang, &figurine(&san, mover)),
                    false,
                )
            }
            (None, None) => (
                crate::board::board_view(after.board(), side, &[], &[], None),
                String::new(),
                false,
            ),
        };
        let san = SanPlus::from_move(before.clone(), m).to_string();
        Some(TutorView {
            mark: mark.symbol().to_string(),
            name: text::tutor_mark(lang, mark),
            eval: eval_line(verdict, mover),
            board,
            threat: is_threat,
            san: figurine(&san, mover),
            reason: verdict
                .reason
                .map(|r| text::tutor_reason(lang, r))
                .unwrap_or_default(),
            line,
            players: judged
                .share
                .as_ref()
                .map(|s| players_text(lang, s))
                .unwrap_or_default(),
            actions: vec![
                Action::new(text::tutor_take_back(lang), Command::Undo),
                Action::new(text::tutor_keep(lang), Command::KeepMove),
            ],
        })
    }

    /// The tutor's marks and comments for a game to save: each marked move's NAG, its evaluation
    /// before and after with the better move, the players' share; the better line as a
    /// variation for a bad move. In the screens' language. None for another game than the
    /// tutor's.
    pub fn tutor_annotations(&self, finished: &FinishedGame) -> Vec<Option<Annotation>> {
        if finished.id != self.tutor.game || finished.online {
            return Vec::new();
        }
        let lang = self.language();
        let game: &Game = &finished.game;
        game.moves()
            .iter()
            .enumerate()
            .map(|(i, &m)| {
                let judged = self.tutor.judged(i).filter(|j| j.m == m)?;
                let verdict = match &judged.state {
                    State::Done(verdict) => verdict.clone(),
                    // Waiting still: the bound's verdict, as at the end of the game.
                    State::Pending {
                        bound,
                        before,
                        best,
                        depth,
                    } => Verdict {
                        mark: match bound {
                            Some(b) if *b > VERY_BAD_MOVE => Some(Mark::Blunder),
                            Some(b) if *b > BAD_MOVE => Some(Mark::Mistake),
                            _ => None,
                        },
                        before: *before,
                        after: None,
                        best: best.clone(),
                        reply: Vec::new(),
                        reason: None,
                        depth: *depth,
                        played: None,
                    },
                    State::Unrated => return None,
                };
                let mark = verdict.mark?;
                Some(annotation(
                    lang,
                    &judged.before,
                    m,
                    mark,
                    &verdict,
                    judged.share.as_ref(),
                ))
            })
            .collect()
    }
}
