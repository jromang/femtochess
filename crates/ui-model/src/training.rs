//! What the trainings on the board share, the puzzles (#100) and the openings (#101): their first
//! screen, and an exercise's board, moves and corrections.

use femtochess_core::board::Orientation;
use femtochess_core::exercise::{Exercise, News, Script, from_to};
use femtochess_core::session::{Announcement, Session};
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{Board, Color, Move, Position, Square};

use crate::board::{board_view, correction_lines};
use crate::{Choice, Command, Language, Mark, ReplayView, Tone, figurine, text};

/// A training's first screen: what to train, two choices, Start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrainingView {
    pub title: String,
    /// At the title's right: the player's rating in the puzzles, "1512".
    pub status: String,
    /// What to train, and the list to choose it from.
    pub subject_label: String,
    pub subject: String,
    pub choose: Command,
    pub choices: [TrainingChoice; 2],
    pub start: String,
    pub begin: Command,
    /// In Start's place: why there is nothing to train.
    pub note: String,
    pub back: Command,
}

/// A choice of a training's first screen: each option, and its command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrainingChoice {
    pub label: String,
    pub options: Vec<Choice>,
    pub commands: Vec<Command>,
}

impl TrainingChoice {
    /// The options: their texts, whether they are chosen, their commands.
    pub(crate) fn new<const N: usize>(
        label: String,
        options: [(String, bool, Command); N],
    ) -> TrainingChoice {
        let commands = options.iter().map(|o| o.2).collect();
        TrainingChoice {
            label,
            options: options
                .into_iter()
                .map(|(label, selected, _)| Choice {
                    label,
                    selected,
                    enabled: true,
                })
                .collect(),
            commands,
        }
    }
}

/// The side at the bottom of the board.
pub(crate) fn facing(session: &Session) -> Color {
    match session.orientation() {
        Orientation::WhiteBottom => Color::White,
        Orientation::BlackBottom => Color::Black,
    }
}

/// What is said, or heard, of an exercise's news.
pub(crate) fn said(news: &News) -> Option<Announcement> {
    Some(match news {
        News::Ready | News::Fixed => Announcement::BoardFixed,
        News::Right(played) => Announcement::Moved(played.clone()),
        News::Wrong | News::Misplaced => Announcement::BoardWrong,
        News::Reply(played) => Announcement::EngineMove(played.clone()),
        News::Solved => Announcement::TrainingDone,
        News::Unread(_) | News::Replied | News::Scored(_) => return None,
    })
}

/// The exercise's position on the screen, its last move marked.
pub(crate) fn position_view<S: Script>(
    session: &Session,
    exercise: &Exercise<S>,
    back: Command,
) -> ReplayView {
    let game = exercise.game();
    ReplayView {
        board: board_view(
            game.current().board(),
            facing(session),
            &last_marks(exercise),
            &[],
            None,
        ),
        ..ReplayView::empty(back)
    }
}

fn last_marks<S: Script>(exercise: &Exercise<S>) -> Vec<(Square, Mark)> {
    let last = exercise.game().moves().last();
    last.and_then(|&m| from_to(m))
        .map(|(from, to)| vec![(from, Mark::Last), (to, Mark::Last)])
        .unwrap_or_default()
}

/// The board lost, or with pieces to put right: to be titled by the caller when a position is to
/// be set up, or a move taken back.
pub(crate) fn fixing_view<S: Script>(
    lang: Language,
    session: &Session,
    exercise: &Exercise<S>,
    back: Command,
) -> Option<ReplayView> {
    if session.board_lost() {
        return Some(ReplayView {
            tone: Tone::Fix,
            title: text::board_disconnected(lang),
            ..position_view(session, exercise, back)
        });
    }
    let corrections = exercise.corrections()?;
    let seen = session.board_seen(session.orientation());
    let (fixes, marks, ghosts) = correction_lines(lang, &corrections);
    Some(ReplayView {
        tone: Tone::Fix,
        title: text::fix_the_board(lang),
        board: board_view(
            &seen.unwrap_or_else(Board::empty),
            facing(session),
            &marks,
            &ghosts,
            None,
        ),
        fixes,
        ..ReplayView::empty(back)
    })
}

/// `m` shown, to be played on the board.
pub(crate) fn show_move<S: Script>(
    lang: Language,
    session: &Session,
    exercise: &Exercise<S>,
    view: &mut ReplayView,
    m: Move,
) {
    let position = exercise.game().current();
    let turn = position.turn();
    let squares = from_to(m);
    let marks: Vec<(Square, Mark)> = squares
        .into_iter()
        .flat_map(|(from, to)| [(from, Mark::Target), (to, Mark::Target)])
        .collect();
    view.tone = Tone::Play;
    view.board = board_view(position.board(), facing(session), &marks, &[], squares);
    view.caption = match turn {
        Color::White => text::white(lang),
        Color::Black => text::black(lang),
    };
    view.headline = figurine(&SanPlus::from_move(position.clone(), m).to_string(), turn);
    view.from_to = squares
        .map(|(from, to)| format!("{from} → {to}"))
        .unwrap_or_default();
    view.text = text::spoken(lang, position, m);
}

/// The opponent's last move, over the one to find.
pub(crate) fn show_last<S: Script>(lang: Language, exercise: &Exercise<S>, view: &mut ReplayView) {
    let game = exercise.game();
    let Some(&m) = game.moves().last() else {
        return;
    };
    let before = &game.positions()[game.ply_count() - 1];
    view.caption = match before.turn() {
        Color::White => text::puzzle_white_played(lang),
        Color::Black => text::puzzle_black_played(lang),
    };
    let san = SanPlus::from_move(before.clone(), m).to_string();
    view.headline = figurine(&san, before.turn());
}

/// The first hint: the piece that moves, marked.
pub(crate) fn show_piece<S: Script>(
    lang: Language,
    session: &Session,
    exercise: &Exercise<S>,
    view: &mut ReplayView,
) {
    let Some((from, _)) = exercise.answer().and_then(from_to) else {
        return;
    };
    let mut marks = vec![(from, Mark::Target)];
    marks.extend(last_marks(exercise));
    let board = exercise.game().current().board();
    view.board = board_view(board, facing(session), &marks, &[], None);
    view.text = text::puzzle_look(lang);
}
