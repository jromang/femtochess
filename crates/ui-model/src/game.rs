//! The game on the board: the glance view and its buttons, the engine's move to play, the board to
//! put right, and a game that a power cut interrupted.

use std::time::Duration;

use femtochess_core::commands::Mode;
use femtochess_core::interrupted::Interrupted;
use femtochess_core::movedetect::Correction;
use femtochess_core::preferences::Opponent;
use femtochess_core::session::{NOTE_DURATION, Phase, Session};
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Color, Move, Piece, Position, Role, Square};
use femtochess_lichess::play::Followed;

use crate::board::{board_view, correction_lines, figure, figurine, squares_of};
use crate::command::GameCommand;
use crate::home::HomeAt;
use crate::navigation::{Asked, GamePage, Touch};
use crate::{
    Action, BoardView, Command, CorrectionLine, Language, Mark, TalkView, Told, Ui, WhoView,
    analysis, home, text,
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
    /// The voice commands.
    pub talk: TalkView,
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
    /// The player's side after switching and the source of a book reply.
    pub news: String,
    /// Take back the player's move, or their change of sides; not online.
    pub undo: Option<Action>,
    pub another: Option<Action>,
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

impl Ui {
    pub(crate) fn game_command(&mut self, command: GameCommand, touch: &mut Touch<'_>) {
        let (session, now) = (&mut *touch.session, touch.now);
        let applied = &mut touch.applied;
        match command {
            GameCommand::Undo | GameCommand::SwitchBack if session.can_switch_back() => {
                applied.effects = session.switch_back(now);
            }
            GameCommand::Undo if self.led_by_voice(session) => {
                applied.effects = session.undo_without_board(now);
            }
            GameCommand::Undo => applied.effects = session.undo(now),
            GameCommand::AnotherReply => {
                if self.another_reply(session).is_some() {
                    applied.effects = session.another_reply(now);
                    self.show_game();
                }
            }
            // Nothing to come back from, or not what the opponent can do.
            GameCommand::SwitchBack => {}
            GameCommand::MoveNow => {
                if self.moves_now() {
                    applied.effects = session.move_now();
                }
            }
            GameCommand::SwitchSides => {
                if self.switches_sides() && session.can_switch_sides() {
                    applied.effects = session.switch_sides(now);
                    self.show_game();
                }
            }
            GameCommand::Hint => {
                if self.offers(Opponent::Strong) {
                    applied.effects = session.hint();
                }
            }
            GameCommand::ResumeInterrupted => {
                if session.interrupted_offer().is_some() {
                    applied.effects = session.resume_interrupted(now);
                    self.show_game();
                }
            }
            // Home, after the offer.
            GameCommand::ForgetInterrupted => {
                if session.interrupted_offer().is_some() {
                    applied.effects = session.forget_interrupted(now);
                    self.enter_home(session);
                }
            }
            GameCommand::OpenMore => self.asked = Asked::Menu(HomeAt::of(session)),
            GameCommand::ShowBroadcast => self.show_broadcast(session),
            GameCommand::AskWho => self.ask_who(),
            // Closed by any touch.
            GameCommand::CloseMore | GameCommand::CloseWho => {}
            GameCommand::WhoPlayed(guest) => {
                if self.visitor() {
                    return;
                }
                applied.estimate_changed = self.rating.who_played(guest);
                applied.save_again = applied.estimate_changed;
            }
            GameCommand::ToggleGuest => {
                if self.visitor() {
                    return;
                }
                self.rating.set_guest(!self.rating.guest());
                // Maia's opponent rating changes.
                applied.preferences_changed = true;
            }
            GameCommand::SetMode(mode) => {
                let (notice, effects) = self.choose_mode(session, mode, now);
                self.notice = Some((notice, now + NOTE_DURATION));
                applied.preferences_changed = true;
                applied.effects = effects;
            }
            GameCommand::ShowAnalysis => {
                if session.watching() {
                    self.root.game = GamePage::Analysis;
                }
            }
            GameCommand::CloseAnalysis => self.close_analysis(),
            GameCommand::KeepMove => self.keep_move(),
        }
    }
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

/// Above the move and the move itself: the last one, Gaia's while it ponders, or the player's side.
fn last_move(lang: Language, session: &Session, ui: &Ui, opponent: &str) -> (String, String) {
    let human = session.human();
    let game = session.game();
    if session.mode() == Mode::Ponder
        && session.watching()
        && let Some(watched) = ui.current_analysis(session)
        && let Some((san, _)) = analysis::best(lang, game.current(), watched)
    {
        return (text::best_move(lang), san);
    }
    if let (Some(san), Some(number)) = (game.last_san(), game.last_move_number()) {
        let mover = !game.current().turn();
        let caption = if mover == human {
            text::you_played(lang, number)
        } else {
            text::played(lang, opponent, number)
        };
        return (caption, figurine(&san.to_string(), mover));
    }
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

/// Whether the opponent of an online game has been gone long enough for the win.
fn claimable(game: &Followed, now: Duration) -> bool {
    game.claim_at.is_some_and(|at| now >= at)
}

/// What an online game in progress has to say.
fn online_news(lang: Language, ui: &Ui, game: &Followed, now: Duration) -> Option<String> {
    if ui.lichess.connection_lost {
        Some(text::reconnecting(lang))
    } else if claimable(game, now) {
        Some(text::claim_hint(lang))
    } else if let Some(problem) = &ui.lichess.problem {
        Some(text::failure(lang, problem))
    } else if game.opponent_offers_draw {
        Some(text::draw_offered(lang))
    } else if game.opponent_gone {
        Some(text::opponent_gone(lang))
    } else if ui.asked == Asked::Resign {
        Some(text::confirm_resign_hint(lang))
    } else {
        None
    }
}

/// Below the move: the end, what is wrong, the news, what the engine does; nothing else than the
/// opening when none.
fn news(
    lang: Language,
    session: &Session,
    ui: &Ui,
    opponent: &str,
    now: Duration,
) -> Option<String> {
    if let Phase::Over(end) = session.phase() {
        return Some(text::game_end(lang, end, session.human()));
    }
    if let Some(words) = ui.words_heard().filter(|words| !words.is_empty()) {
        return Some(text::said_words(lang, words));
    }
    if session.board_lost() {
        return Some(if session.remote() {
            text::board_lost_online(lang)
        } else {
            text::board_lost(lang)
        });
    }
    let online = ui.online_game(session);
    if let Some(news) = online.and_then(|game| online_news(lang, ui, game, now)) {
        return Some(news);
    }
    if let Some(notice) = ui.notice(now) {
        return Some(notice.to_string());
    }
    if let Some(note) = session.note(now) {
        return Some(text::note(lang, note));
    }
    if let Some(why) = session.engine_failure() {
        return Some(text::engine_lost(lang, opponent, why));
    }
    if session.taking_up() {
        return Some(text::taking_up(lang, opponent));
    }
    if session.phase() == Phase::EngineThinking {
        return Some(text::thinking(lang, opponent));
    }
    // Gaia kibitzing: its evaluation and depth.
    if session.watching() && session.mode() != Mode::Observe {
        return Some(match ui.current_analysis(session) {
            Some(a) if !a.lines.is_empty() => analysis::kibitz(lang, session.game().current(), a),
            _ => analysis::engine_line(lang, None),
        });
    }
    ui.current_hint(session)
        .map(|hint| text::hint_move(lang, hint))
}

/// The buttons of an online game in progress.
fn online_actions(
    lang: Language,
    session: &Session,
    ui: &Ui,
    game: &Followed,
    now: Duration,
) -> Vec<Action> {
    let draw = if game.opponent_offers_draw {
        text::accept_draw(lang)
    } else {
        text::offer_draw(lang)
    };
    let resign = if ui.asked == Asked::Resign {
        text::confirm_resign(lang)
    } else {
        text::resign(lang)
    };
    let mut actions = vec![
        Action::new(draw, Command::OfferDraw),
        Action::new(resign, Command::Resign),
    ];
    if session.game().ply_count() < 2 {
        actions.push(Action::new(text::abort(lang), Command::Abort));
    }
    if claimable(game, now) {
        let claim = Action::new(text::claim_victory(lang), Command::ClaimVictory);
        actions.insert(0, claim);
        actions.truncate(3);
    }
    actions
}

/// The buttons of the game, "move now" the first when `hurry`.
fn actions(lang: Language, session: &Session, ui: &Ui, hurry: bool, now: Duration) -> Vec<Action> {
    let over = matches!(session.phase(), Phase::Over(_));
    let mut actions = match ui.online_game(session) {
        Some(game) if !over => online_actions(lang, session, ui, game, now),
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
            } else if ui.offers(Opponent::Strong) && !over && !session.two_players() {
                actions.insert(0, Action::new(text::hint(lang), Command::Hint));
            }
            actions
        }
    };
    // No game in progress (none played yet, or over): the way Home.
    if !ui.game_in_progress(session) {
        home::with_home(lang, &mut actions, session.game().ply_count() == 0);
    }
    actions
}

pub(crate) fn game_view(
    lang: Language,
    session: &Session,
    ui: &Ui,
    opponent: &str,
    now: Duration,
) -> GameView {
    let human = session.human();
    let clock = session.clock();
    let online = ui.online_game(session);
    let over = matches!(session.phase(), Phase::Over(_));
    let (caption, headline) = last_move(lang, session, ui, opponent);
    let rating = |color: Color| {
        online
            .and_then(|game| game.player(color).rating)
            .map_or_default(|r| r.to_string())
    };
    // Against the engine, the player's side, which can change: theirs is not always the one in
    // front of them.
    let playing = online.is_none() && !session.watching() && !over;
    let side = match human {
        _ if !playing => rating(human),
        Color::White => text::white(lang),
        Color::Black => text::black(lang),
    };
    let you_detail = match (side, session.phase() == Phase::HumanToMove) {
        (side, true) if side.is_empty() => text::to_move(lang),
        (side, true) => format!("{side} · {}", text::to_move(lang)),
        (side, false) => side,
    };
    let hurry = playing && session.can_move_now() && ui.moves_now();
    // Depth and nodes have no clocks.
    let shown = |color: Color| {
        if clock.timed() {
            format_clock(clock.remaining(color, now))
        } else {
            String::new()
        }
    };
    let talk = ui.talk_view(session);
    let actions = ui
        .talk_actions(session)
        .unwrap_or_else(|| actions(lang, session, ui, hurry, now));
    let news = news(lang, session, ui, opponent, now);
    let opening = || ui.opening(session).map(|opening| opening.name.clone());
    // The button that offers to speak takes the news' place: they go over the move.
    let (caption, detail) = match (&talk, news) {
        (TalkView::Offer(_), news) => (news.unwrap_or(caption), String::new()),
        (_, news) => (caption, news.or_else(opening).unwrap_or_default()),
    };
    GameView {
        opponent: PlayerLine {
            name: opponent.to_string(),
            detail: book_progress(lang, session).unwrap_or_else(|| rating(!human)),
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
        talk,
    }
}

fn book_progress(lang: Language, session: &Session) -> Option<String> {
    let replies = session.book_replies()?;
    let share = text::book_move(lang, replies.selected().share);
    Some(format!(
        "{}/{} · {share}",
        replies.number(),
        replies.total()
    ))
}

pub(crate) fn engine_move_view(
    lang: Language,
    session: &Session,
    m: Move,
    opponent: &str,
    online: bool,
    now: Duration,
    another: Option<Action>,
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
    let mut news = Vec::new();
    if session.can_switch_back() {
        news.push(match session.human() {
            Color::White => text::now_white(lang),
            Color::Black => text::now_black(lang),
        });
    }
    if let Some(progress) = book_progress(lang, session) {
        news.push(progress);
    }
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
        news: news.join(" · "),
        undo: (!online).then(|| {
            if another.is_some() {
                Action::new(text::undo(lang), Command::Undo)
            } else if session.can_switch_back() {
                Action::new(text::switch_back(lang), Command::SwitchBack)
            } else {
                Action::new(text::undo_my_move(lang), Command::Undo)
            }
        }),
        another,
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
