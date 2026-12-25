//! The game on the board: the glance view and its buttons, the engine's move to play, the board to
//! put right, and a game that a power cut interrupted.

use std::time::Duration;

use femtochess_core::commands::Mode;
use femtochess_core::interrupted::Interrupted;
use femtochess_core::movedetect::Correction;
use femtochess_core::preferences::Opponent;
use femtochess_core::session::{Phase, Session};
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Color, Move, Piece, Position, Role, Square};

use crate::board::{board_view, correction_lines, figure, figurine, squares_of};
use crate::{
    Action, BoardView, Command, CorrectionLine, Language, Mark, Told, Ui, WhoView, analysis, home,
    text,
};

/// One player's line: name, detail, clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerLine {
    pub name: String,
    pub detail: String,
    pub clock: String,
    pub running: bool,
}

/// The glance view during a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameView {
    pub opponent: PlayerLine,
    pub you: PlayerLine,
    /// Above the move: who played it.
    pub caption: String,
    /// The last move, large, in figurine notation.
    pub headline: String,
    /// Below the move: news, thinking, result, else the opening's name.
    pub detail: String,
    pub game_over: bool,
    /// The buttons.
    pub actions: Vec<Action>,
    /// The first button is "move now", in blue.
    pub hurry: bool,
    /// The menu's rows, while it is open.
    pub menu: Vec<MenuRow>,
    /// The game over: what it did to the player's rating.
    pub rating: Option<Told>,
    /// Who played it, being asked.
    pub who: Option<WhoView>,
}

/// The label of the button that opens the game's menu: three dots, drawn.
pub const MORE: &str = "…";

/// A row of the game's menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuRow {
    pub icon: MenuIcon,
    pub label: String,
    pub detail: String,
    pub command: Command,
    /// It turns something on and off: whether it is on.
    pub on: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuIcon {
    Switch,
    SetUp,
    Guest,
}

/// The engine's move, to be played on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineMoveView {
    pub title: String,
    pub status: String,
    pub san: String,
    pub from_to: String,
    pub spoken: String,
    pub board: BoardView,
    /// The side the player has now, when they just switched.
    pub news: String,
    /// Take back the player's move, or their change of sides; not online.
    pub undo: Option<Action>,
}

/// A game a power cut interrupted: its position to set up, and the choice.
#[derive(Clone, Debug, PartialEq)]
pub struct InterruptedView {
    pub title: String,
    /// Its move and the player's side.
    pub detail: String,
    pub hint: String,
    /// The game's position (the engine's move still to be made as an arrow).
    pub board: BoardView,
    /// Resume, New game.
    pub actions: Vec<Action>,
}

/// The board does not match the game.
#[derive(Clone, Debug, PartialEq)]
pub struct FixView {
    pub title: String,
    pub status: String,
    pub corrections: Vec<CorrectionLine>,
    pub board: BoardView,
    /// Under the board: the other way out, taking moves back.
    pub hint: String,
}

/// The buttons while Gaia watches: observing, its analysis on request; back to playing.
pub(crate) fn watch_actions(lang: Language, mode: Mode) -> Vec<Action> {
    let mut actions = vec![
        Action::new(text::undo(lang), Command::Undo),
        Action::new(text::new_game(lang), Command::OpenNewGame),
        Action::new(text::play(lang), Command::SetMode(Mode::Normal)),
    ];
    if mode == Mode::Observe {
        actions.insert(0, Action::new(text::analysis(lang), Command::ShowAnalysis));
        actions.remove(2);
    }
    actions
}

#[expect(clippy::too_many_lines, reason = "to be split by #287")]
pub(crate) fn game_view(
    lang: Language,
    session: &Session,
    ui: &Ui,
    opponent: &str,
    now: Duration,
) -> GameView {
    let human = session.human();
    let clock = session.clock();
    let game = session.game();
    let watched = ui.current_analysis(session);
    let ponder_best = (session.mode() == Mode::Ponder && session.watching())
        .then(|| watched.and_then(|a| analysis::best(lang, game.current(), a)))
        .flatten();
    let (caption, headline) = match (game.last_san(), game.last_move_number()) {
        _ if ponder_best.is_some() => (
            text::best_move(lang),
            ponder_best.clone().map(|(san, _)| san).unwrap_or_default(),
        ),
        (Some(san), Some(number)) => {
            let mover = !game.current().turn();
            let caption = if mover == human {
                text::you_played(lang, number)
            } else {
                text::played(lang, opponent, number)
            };
            (caption, figurine(&san.to_string(), mover))
        }
        _ => {
            let colour = match human {
                Color::White => text::you_play_white(lang),
                Color::Black => text::you_play_black(lang),
            };
            let pawn = figure(Piece {
                color: human,
                role: Role::Pawn,
            });
            (colour, pawn.to_string())
        }
    };
    let online = ui.online_game(session);
    let over = matches!(session.phase(), Phase::Over(_));
    let claimable = online.is_some_and(|g| g.claim_at.is_some_and(|at| now >= at)) && !over;
    let news = online.and_then(|g| {
        if ui.connection_lost && !over {
            Some(text::reconnecting(lang))
        } else if claimable {
            Some(text::claim_hint(lang))
        } else if let Some(problem) = ui.problem.as_ref().filter(|_| !over) {
            Some(text::failure(lang, problem))
        } else if g.opponent_offers_draw && !over {
            Some(text::draw_offered(lang))
        } else if g.opponent_gone && !over {
            Some(text::opponent_gone(lang))
        } else if ui.confirm_resign {
            Some(text::confirm_resign_hint(lang))
        } else {
            None
        }
    });
    let detail = match (session.phase(), news) {
        (Phase::Over(end), _) => text::game_end(lang, end, human),
        _ if session.board_lost() && session.remote() => text::board_lost_online(lang),
        _ if session.board_lost() => text::board_lost(lang),
        (_, Some(news)) => news,
        _ => match (ui.notice(now), session.note(now)) {
            (Some(notice), _) => notice.to_string(),
            (None, Some(note)) => text::note(lang, note),
            (None, None) if session.engine_lost() => text::engine_lost(lang, opponent),
            (None, None) if session.phase() == Phase::EngineThinking => {
                text::thinking(lang, opponent)
            }
            // Gaia kibitzing: its evaluation and depth.
            (None, None) if session.watching() && session.mode() != Mode::Observe => {
                match watched {
                    Some(a) if !a.lines.is_empty() => analysis::kibitz(lang, game.current(), a),
                    _ => analysis::engine_line(lang, None),
                }
            }
            (None, None) if ui.current_hint(session).is_some() => {
                text::hint_move(lang, ui.current_hint(session).unwrap_or_default())
            }
            (None, None) => ui
                .opening(session)
                .map(|o| o.name.clone())
                .unwrap_or_default(),
        },
    };
    let rating = |color: Color| {
        online
            .and_then(|g| g.rating(color))
            .map(|r| r.to_string())
            .unwrap_or_default()
    };
    let to_move = session.phase() == Phase::HumanToMove;
    // Against the engine, the player's side, which can change: theirs is not always the one in
    // front of them.
    let playing = online.is_none() && !session.watching() && !over;
    let side = match human {
        _ if !playing => rating(human),
        Color::White => text::white(lang),
        Color::Black => text::black(lang),
    };
    let you_detail = match (side, to_move) {
        (side, true) if side.is_empty() => text::to_move(lang),
        (side, true) => format!("{side} · {}", text::to_move(lang)),
        (side, false) => side,
    };
    let hurry = playing
        && session.phase() == Phase::EngineThinking
        && !session.engine_lost()
        && ui.moves_now();
    let mut actions = match online {
        Some(game) if !over => {
            let mut actions = vec![
                Action::new(
                    if game.opponent_offers_draw {
                        text::accept_draw(lang)
                    } else {
                        text::offer_draw(lang)
                    },
                    Command::OfferDraw,
                ),
                Action::new(
                    if ui.confirm_resign {
                        text::confirm_resign(lang)
                    } else {
                        text::resign(lang)
                    },
                    Command::Resign,
                ),
            ];
            if session.game().ply_count() < 2 {
                actions.push(Action::new(text::abort(lang), Command::Abort));
            }
            if claimable {
                actions.insert(
                    0,
                    Action::new(text::claim_victory(lang), Command::ClaimVictory),
                );
                actions.truncate(3);
            }
            actions
        }
        Some(_) => vec![
            Action::new(text::LICHESS, Command::OpenLichess),
            Action::new(text::new_game(lang), Command::OpenNewGame),
        ],
        None if session.watching() => watch_actions(lang, session.mode()),
        // A hint from Gaia, never online.
        None => {
            let mut actions = vec![
                Action::new(text::undo(lang), Command::Undo),
                Action::new(text::new_game(lang), Command::OpenNewGame),
                if over {
                    Action::new(text::set_up(lang), Command::OpenSetup)
                } else {
                    Action::new(MORE, Command::OpenMore)
                },
            ];
            if hurry {
                actions.insert(0, Action::new(text::move_now(lang), Command::MoveNow));
            } else if ui.offers(Opponent::Strong) && !over {
                actions.insert(0, Action::new(text::hint(lang), Command::Hint));
            }
            actions
        }
    };
    // No game in progress (none played yet, or over): the way Home.
    if !ui.game_in_progress(session) {
        home::with_home(lang, &mut actions, game.ply_count() == 0);
    }
    // Depth and nodes have no clocks.
    let shown = |color: Color| {
        if clock.timed() {
            format_clock(clock.remaining(color, now))
        } else {
            String::new()
        }
    };
    GameView {
        opponent: PlayerLine {
            name: opponent.to_string(),
            detail: rating(!human),
            clock: shown(!human),
            running: clock.running() == Some(!human),
        },
        you: PlayerLine {
            name: if online.is_none() && ui.guest_plays(session) {
                text::guest(lang)
            } else {
                text::you(lang)
            },
            detail: you_detail,
            clock: shown(human),
            running: clock.running() == Some(human),
        },
        caption,
        headline,
        detail,
        game_over: over,
        hurry: actions
            .first()
            .is_some_and(|a| a.command == Command::MoveNow),
        actions,
        menu: ui.menu(session, opponent),
        rating: ui.rating_told(session),
        who: ui.who_view(session),
    }
}

pub(crate) fn engine_move_view(
    lang: Language,
    session: &Session,
    m: Move,
    opponent: &str,
    online: bool,
    now: Duration,
) -> EngineMoveView {
    let current = session.game().current();
    let mover = current.turn();
    let uci = UciMove::from_standard(m).to_string();
    let (from, to) = (squares_of(&uci).0, squares_of(&uci).1);
    let marks: Vec<(Square, Mark)> = [from, to]
        .into_iter()
        .flatten()
        .map(|s| (s, Mark::Target))
        .collect();
    let arrow = from.zip(to);
    EngineMoveView {
        title: text::plays(lang, opponent),
        // Online, the player's clock runs from the opponent's move.
        status: if online {
            text::your_clock(
                lang,
                &format_clock(session.clock().remaining(session.human(), now)),
            )
        } else {
            text::clocks_paused(lang)
        },
        san: figurine(&SanPlus::from_move(current.clone(), m).to_string(), mover),
        from_to: format!(
            "{} → {}",
            uci.get(0..2).unwrap_or(""),
            uci.get(2..4).unwrap_or("")
        ),
        spoken: text::spoken(lang, current, m),
        board: board_view(current.board(), session.facing(), &marks, &[], arrow),
        news: if session.can_switch_back() {
            match session.human() {
                Color::White => text::now_white(lang),
                Color::Black => text::now_black(lang),
            }
        } else {
            String::new()
        },
        undo: (!online).then(|| {
            if session.can_switch_back() {
                Action::new(text::switch_back(lang), Command::SwitchBack)
            } else {
                Action::new(text::undo_my_move(lang), Command::Undo)
            }
        }),
    }
}

pub(crate) fn interrupted_view(lang: Language, kept: &Interrupted) -> InterruptedView {
    let position = kept.game.current();
    let arrow = kept.engine_move.and_then(|m| Some((m.from()?, m.to())));
    InterruptedView {
        title: text::interrupted_title(lang),
        detail: text::interrupted_detail(lang, position.fullmoves().get(), kept.human),
        hint: text::interrupted_hint(lang),
        board: board_view(position.board(), kept.human, &[], &[], arrow),
        actions: vec![
            Action::new(text::resume(lang), Command::ResumeInterrupted),
            Action::new(text::new_game(lang), Command::ForgetInterrupted),
        ],
    }
}

pub(crate) fn fix_view(lang: Language, session: &Session, corrections: &[Correction]) -> FixView {
    let (lines, marks, ghosts) = correction_lines(lang, corrections);
    let empty = Board::empty();
    let actual = session.actual_board().unwrap_or(&empty);
    FixView {
        title: text::fix_the_board(lang),
        status: if session.clock().running().is_none() {
            text::clocks_paused(lang)
        } else {
            String::new()
        },
        corrections: lines,
        board: board_view(actual, session.facing(), &marks, &ghosts, None),
        hint: text::fix_the_board_hint(lang),
    }
}

/// A clock: "14:32", or "1:02:03" from one hour. Seconds round up, so that "0:00" means the
/// time is out.
pub fn format_clock(left: Duration) -> String {
    let s = left.as_millis().div_ceil(1000);
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests;
