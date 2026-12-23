//! The puzzles' screens (#100): the theme, the level and how many pieces, then the puzzles one
//! after the other, solved on the board: the position to set up (the next puzzle is the closest
//! to the pieces already there), the move to find, the reply to play, the result.
//!
//! While a puzzle is on the board the session is suspended: its board is read here
//! ([`Ui::puzzle_follow`]), and no game starts from it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use femtochess_core::board;
use femtochess_core::puzzle::{Help, Level, News, Progress, Solver, Stage};
use femtochess_core::session::{Announcement, Effect, Session};
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Color, Move, Position, Square};
use femtochess_puzzles::{Puzzle, Puzzles, THEMES, Wanted, themes};

use crate::analysis::line_text;
use crate::vintage::{RowSide, VintageItem, VintageRow};
use crate::{
    Action, Applied, Choice, Command, GamesView, Mark, Opponent, RatingSource, ReplayView, Tone,
    Ui, View, board_view, correction_lines, figurine, squares_of, text,
};

/// The card's puzzles, read a few thousand at a time.
pub type SharedPuzzles = Arc<Mutex<Puzzles<Box<dyn femtochess_platform::ReadSeek>>>>;

/// The pieces of a puzzle that is quick to set up.
const FEW: u32 = 10;
/// The rating a player without one starts from.
const FIRST_GUESS: u32 = 1500;
/// The themes in groups: the headings' messages, and each one's first theme.
const GROUPS: [(&str, usize); 3] = [
    ("puzzle-mates", 0),
    ("puzzle-tactics", 7),
    ("puzzle-stages", 27),
];

/// The puzzles' screens, while they are open.
#[derive(Clone, Debug, Default)]
pub(crate) struct Room {
    /// The list of themes is open.
    themes: bool,
    /// No puzzle on the card is as asked.
    none: bool,
    running: Option<Running>,
}

/// The puzzle on the board.
#[derive(Clone, Debug)]
struct Running {
    puzzle: Puzzle,
    solver: Solver,
    /// The player's rating before it.
    before: String,
}

/// The puzzles' first screen: what to train.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PuzzlesView {
    pub title: String,
    /// The player's rating: "1512", "1500?" while it is provisional.
    pub status: String,
    pub theme_label: String,
    pub theme: String,
    pub level_label: String,
    pub levels: Vec<Choice>,
    pub pieces_label: String,
    pub pieces: Vec<Choice>,
    pub start: String,
    /// No puzzle is as asked.
    pub note: String,
}

fn rating_text(progress: &Progress) -> String {
    let rating = progress.rating.rating.round() as u32;
    let doubt = if progress.rating.provisional() {
        "?"
    } else {
        ""
    };
    format!("{rating}{doubt}")
}

/// A move's squares.
fn from_to(m: Move) -> Option<(Square, Square)> {
    let (from, to) = squares_of(&UciMove::from_standard(m).to_string());
    from.zip(to)
}

impl Ui {
    /// The card's puzzles, and the player's progress as it was kept (its text), if any.
    pub fn set_puzzles(
        &mut self,
        puzzles: Puzzles<Box<dyn femtochess_platform::ReadSeek>>,
        progress: Option<&str>,
    ) {
        let rating = self.player_rating();
        let guess = match rating.source {
            RatingSource::Maia => FIRST_GUESS,
            _ => rating.elo,
        };
        self.progress = Some(match progress {
            Some(text) => Progress::from_toml(text, guess),
            None => Progress::new(guess),
        });
        self.puzzles = Some(Arc::new(Mutex::new(puzzles)));
    }

    /// The player's progress, to keep on the card.
    pub fn puzzle_progress(&self) -> Option<&Progress> {
        self.progress.as_ref()
    }

    /// The puzzles' tile on Home: the player's rating, or why there are none.
    pub(crate) fn puzzles_tile(&self) -> Result<String, String> {
        match &self.progress {
            Some(progress) => Ok(rating_text(progress)),
            None => Err(text::puzzles_missing(self.language())),
        }
    }

    /// A puzzle is being set up or solved: the clock at rest stays away.
    pub(crate) fn puzzle_on_board(&self) -> bool {
        self.running()
            .is_some_and(|r| r.solver.stage() != Stage::Solved)
    }

    /// The puzzle on the board.
    pub fn puzzle(&self) -> Option<&Solver> {
        self.running().map(|r| &r.solver)
    }

    fn running(&self) -> Option<&Running> {
        self.room.as_ref()?.running.as_ref()
    }

    pub(crate) fn puzzle_command(
        &mut self,
        session: &mut Session,
        command: Command,
        now: Duration,
        applied: &mut Applied,
    ) {
        match command {
            Command::OpenPuzzles if self.puzzles.is_some() => {
                self.room = Some(Room::default());
            }
            Command::ClosePuzzles => {
                let Some(room) = self.room.as_mut() else {
                    return;
                };
                if room.running.take().is_some() {
                    applied.effects = session.leave(self.prefs.mode, now);
                    self.enter_home(session);
                } else if !std::mem::take(&mut room.themes) {
                    self.room = None;
                }
            }
            Command::OpenThemes => {
                if let Some(room) = self.room.as_mut() {
                    room.themes = true;
                }
            }
            Command::PickTheme(theme) => {
                let theme = theme.and_then(|i| THEMES.get(i)).map(|t| t.to_string());
                self.puzzle_choice(applied, |progress| progress.theme = theme);
            }
            Command::PuzzleLevel(i) => {
                if let Some(&level) = Level::ALL.get(i) {
                    self.puzzle_choice(applied, |progress| progress.level = level);
                }
            }
            Command::PuzzleFew(few) => {
                self.puzzle_choice(applied, |progress| progress.few = few);
            }
            Command::NextPuzzle => applied.effects = self.next_puzzle(session, now),
            Command::PuzzleHint | Command::PuzzleSolution => {
                if let Some(running) = self.room.as_mut().and_then(|r| r.running.as_mut()) {
                    let news = if command == Command::PuzzleHint {
                        running.solver.hint()
                    } else {
                        running.solver.solution()
                    };
                    (applied.effects, applied.puzzles_changed) = self.puzzle_news(news);
                }
            }
            Command::AnalysePuzzle => {
                if self.offers(Opponent::Strong)
                    && let Some(running) = self.running()
                    && !running.solver.game().current().legal_moves().is_empty()
                {
                    let game = running.solver.game().clone();
                    let facing = facing(session);
                    self.room = None;
                    applied.effects =
                        self.analyse_game(session, &game, game.ply_count(), facing, now);
                }
            }
            _ => {}
        }
    }

    fn puzzle_choice(&mut self, applied: &mut Applied, choose: impl FnOnce(&mut Progress)) {
        if let (Some(room), Some(progress)) = (self.room.as_mut(), self.progress.as_mut()) {
            choose(progress);
            room.themes = false;
            room.none = false;
            applied.puzzles_changed = true;
        }
    }

    /// The next puzzle: as chosen, the closest to the pieces on the board. The session is
    /// suspended while it lasts.
    fn next_puzzle(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        let (Some(room), Some(progress), Some(puzzles)) =
            (self.room.as_mut(), &self.progress, &self.puzzles)
        else {
            return Vec::new();
        };
        let wanted = Wanted {
            rating: progress.wanted(),
            themes: progress.theme.as_deref().map_or(0, |t| themes([t])),
            pieces: progress.few.then_some(FEW),
        };
        let board = session
            .board_seen(session.orientation())
            .unwrap_or_default();
        // The one left without an answer is not proposed again at once.
        let left = room.running.as_ref().map(|r| r.puzzle.id.clone());
        let seen = |id: &[u8]| {
            progress.done(id) || left.as_ref().is_some_and(|left| left.as_bytes() == id)
        };
        let picked = match puzzles.lock() {
            Ok(mut puzzles) => puzzles.pick(&wanted, &board, &seen, &mut self.rng),
            Err(_) => return Vec::new(),
        };
        let running = picked.ok().flatten().and_then(|puzzle| {
            let solver = Solver::new(puzzle.start.clone(), puzzle.moves.clone())?;
            Some(Running {
                puzzle,
                solver,
                before: rating_text(progress),
            })
        });
        match running {
            Some(running) => {
                room.running = Some(running);
                self.home = None;
                self.set_up = false;
                session.suspend(now)
            }
            None => {
                room.none = true;
                match room.running.take() {
                    Some(_) => {
                        let effects = session.leave(self.prefs.mode, now);
                        self.enter_home(session);
                        effects
                    }
                    None => Vec::new(),
                }
            }
        }
    }

    /// The board as it was last read, for the puzzle on it, as time passes: what happened, and
    /// whether the progress changed. The starting position set up once the puzzle is solved
    /// starts a game.
    pub fn puzzle_follow(&mut self, session: &mut Session, now: Duration) -> (Vec<Effect>, bool) {
        let nothing = (Vec::new(), false);
        if session.board_lost() {
            return nothing;
        }
        let Some(running) = self.room.as_mut().and_then(|r| r.running.as_mut()) else {
            return nothing;
        };
        let Some(seen) = session.board_seen(session.orientation()) else {
            return nothing;
        };
        if running.solver.stage() == Stage::Solved
            && board::start_orientation(&board::codes_from_board(&seen, session.orientation()))
                .is_some()
        {
            self.room = None;
            self.home = None;
            return (session.leave(self.prefs.mode, now), false);
        }
        let news = running.solver.follow(&seen, now);
        self.puzzle_news(news)
    }

    fn puzzle_news(&mut self, news: Vec<News>) -> (Vec<Effect>, bool) {
        let mut scored = false;
        let mut said = Vec::new();
        for news in news {
            said.push(match news {
                News::Ready | News::Fixed => Announcement::BoardFixed,
                News::Right(played) => Announcement::Moved(played),
                News::Wrong | News::Misplaced => Announcement::BoardWrong,
                News::Reply(played) => Announcement::EngineMove(played),
                News::Solved => Announcement::PuzzleSolved,
                News::Replied => continue,
                News::Scored(solved) => {
                    let running = self.room.as_ref().and_then(|r| r.running.as_ref());
                    if let (Some(running), Some(progress)) = (running, self.progress.as_mut()) {
                        progress.score(&running.puzzle.id, running.puzzle.rating, solved);
                        scored = true;
                    }
                    continue;
                }
            });
        }
        (said.into_iter().map(Effect::Announce).collect(), scored)
    }

    /// The squares the board's lights show for the puzzle: those to correct, the reply to play,
    /// the help asked.
    pub fn puzzle_lights(&self) -> Option<Vec<Square>> {
        use femtochess_core::movedetect::Correction;
        let solver = &self.running()?.solver;
        if let Some(fixes) = solver.corrections() {
            let square = |fix: &Correction| match *fix {
                Correction::Put { square, .. } | Correction::Clear { square } => square,
            };
            return Some(fixes.iter().map(square).collect());
        }
        let both = |m: Move| from_to(m).map_or(Vec::new(), |(from, to)| vec![from, to]);
        Some(match (solver.stage(), solver.help(), solver.answer()) {
            (Stage::Reply(m), _, _) => both(m),
            (_, Help::Move, Some(m)) => both(m),
            (_, Help::Piece, Some(m)) => both(m).into_iter().take(1).collect(),
            _ => Vec::new(),
        })
    }

    /// The puzzles' screen, while one is open.
    pub(crate) fn puzzles_view(&self, session: &Session) -> Option<View> {
        let room = self.room.as_ref()?;
        let progress = self.progress.as_ref()?;
        Some(match &room.running {
            Some(running) => View::Replay(Box::new(self.running_view(session, running, progress))),
            None if room.themes => View::Games(self.themes_view(progress)),
            None => View::Puzzles(self.start_view(room, progress)),
        })
    }

    fn start_view(&self, room: &Room, progress: &Progress) -> PuzzlesView {
        let lang = self.language();
        let choice = |label, selected| Choice {
            label,
            selected,
            enabled: true,
        };
        PuzzlesView {
            title: text::puzzles(lang),
            status: rating_text(progress),
            theme_label: text::puzzle_theme(lang),
            theme: match &progress.theme {
                Some(theme) => text::theme(lang, theme),
                None => text::puzzle_any(lang),
            },
            level_label: text::puzzle_level(lang),
            levels: [
                (Level::Easier, text::puzzle_easier(lang)),
                (Level::Mine, text::puzzle_mine(lang)),
                (Level::Harder, text::puzzle_harder(lang)),
            ]
            .into_iter()
            .map(|(level, label)| choice(label, progress.level == level))
            .collect(),
            pieces_label: text::puzzle_pieces(lang),
            pieces: vec![
                choice(text::puzzle_pieces_any(lang), !progress.few),
                choice(text::puzzle_pieces_few(lang), progress.few),
            ],
            start: text::start(lang),
            note: if room.none {
                text::puzzle_none(lang)
            } else {
                String::new()
            },
        }
    }

    fn themes_view(&self, progress: &Progress) -> GamesView {
        let lang = self.language();
        let row = |name, detail, selected, theme| {
            VintageItem::Row(VintageRow {
                name,
                detail,
                elo: String::new(),
                side: if selected {
                    RowSide::Chosen
                } else {
                    RowSide::None
                },
                selected,
                missing: false,
                command: Command::PickTheme(theme),
            })
        };
        let mut items = vec![row(
            text::puzzle_any(lang),
            text::puzzle_any_about(lang),
            progress.theme.is_none(),
            None,
        )];
        for (i, theme) in THEMES.iter().enumerate() {
            if let Some((heading, _)) = GROUPS.iter().find(|(_, first)| *first == i) {
                items.push(VintageItem::Heading(lang.text(heading)));
            }
            items.push(row(
                text::theme(lang, theme),
                text::theme_about(lang, theme),
                progress.theme.as_deref() == Some(*theme),
                Some(i),
            ));
        }
        GamesView {
            title: text::puzzle_theme(lang),
            tabs: Vec::new(),
            items,
            key: "themes".into(),
            back: Command::ClosePuzzles,
        }
    }

    fn running_view(
        &self,
        session: &Session,
        running: &Running,
        progress: &Progress,
    ) -> ReplayView {
        let lang = self.language();
        let solver = &running.solver;
        let game = solver.game();
        let position = game.current();
        let facing = facing(session);
        let turn = position.turn();
        let empty = Board::empty();
        let hint = Action::new(text::hint(lang), Command::PuzzleHint);
        let solution = Action::new(text::puzzle_solution(lang), Command::PuzzleSolution);
        let last = game.moves().last().copied();
        let last_marks: Vec<(Square, Mark)> = last
            .and_then(from_to)
            .map(|(from, to)| vec![(from, Mark::Last), (to, Mark::Last)])
            .unwrap_or_default();
        let mut view = ReplayView {
            board: board_view(position.board(), facing, &last_marks, &[], None),
            ..ReplayView::empty(Command::ClosePuzzles)
        };
        if session.board_lost() {
            view.tone = Tone::Fix;
            view.title = text::board_disconnected(lang);
            return view;
        }
        if let Some(corrections) = solver.corrections() {
            let seen = session.board_seen(session.orientation());
            let (lines, marks, ghosts) = correction_lines(lang, &corrections);
            view.tone = Tone::Fix;
            view.board = board_view(
                seen.as_ref().unwrap_or(&empty),
                facing,
                &marks,
                &ghosts,
                None,
            );
            view.fixes = lines;
            match solver.stage() {
                Stage::SetUp => {
                    view.title = text::puzzle_set_up(lang);
                    view.actions =
                        vec![Action::new(text::puzzle_another(lang), Command::NextPuzzle)];
                }
                Stage::Wrong => {
                    view.title = text::puzzle_wrong(lang);
                    // The move to take back is short: room for what to do.
                    if view.fixes.len() < 3 {
                        view.text = text::puzzle_wrong_text(lang);
                    }
                    view.actions = vec![hint, solution];
                }
                _ => view.title = text::fix_the_board(lang),
            }
            return view;
        }
        let show_move = |view: &mut ReplayView, m: Move| {
            let squares = from_to(m);
            let marks: Vec<(Square, Mark)> = squares
                .into_iter()
                .flat_map(|(from, to)| [(from, Mark::Target), (to, Mark::Target)])
                .collect();
            view.tone = Tone::Play;
            view.board = board_view(position.board(), facing, &marks, &[], squares);
            view.caption = match turn {
                Color::White => text::white(lang),
                Color::Black => text::black(lang),
            };
            view.headline = figurine(&SanPlus::from_move(position.clone(), m).to_string(), turn);
            view.from_to = squares
                .map(|(from, to)| format!("{from} → {to}"))
                .unwrap_or_default();
            view.text = text::spoken(lang, position, m);
        };
        let (found, all) = solver.found();
        match solver.stage() {
            Stage::Reply(m) => {
                show_move(&mut view, m);
                view.title = text::puzzle_right(lang);
                view.status = format!("{found} / {all}");
            }
            Stage::Solved => {
                view.tone = Tone::Good;
                view.title = if solver.failed() {
                    text::puzzle_over(lang)
                } else {
                    text::puzzle_solved(lang)
                };
                view.status = format!("{} → {}", running.before, rating_text(progress));
                let plies = game.ply_count();
                view.headline =
                    line_text(&game.positions()[plies - 1], &game.moves()[plies - 1..], 1);
                let names: Vec<String> = THEMES
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| running.puzzle.themes >> i & 1 == 1)
                    // The themes to learn from first; three fit.
                    .map(|(_, theme)| text::theme(lang, theme))
                    .take(3)
                    .collect();
                view.text = names.join(", ");
                view.caption = text::puzzle_rated(lang, u32::from(running.puzzle.rating));
                view.note = String::new();
                if progress.streak > 1 && !solver.failed() {
                    view.text = format!(
                        "{}. {}",
                        view.text,
                        text::puzzle_streak(lang, progress.streak)
                    );
                }
                if self.offers(Opponent::Strong) && !position.legal_moves().is_empty() {
                    view.actions
                        .push(Action::new(text::analyse(lang), Command::AnalysePuzzle));
                }
                view.main = Some(view.actions.len());
                view.actions
                    .push(Action::new(text::puzzle_next(lang), Command::NextPuzzle));
            }
            _ => {
                let to_move = match turn {
                    Color::White => text::white_to_move(lang),
                    Color::Black => text::black_to_move(lang),
                };
                match (solver.help(), solver.answer()) {
                    (Help::Move, Some(m)) => {
                        show_move(&mut view, m);
                        view.title = text::replay_play(lang);
                    }
                    (help, answer) => {
                        view.title = to_move;
                        view.caption = match turn {
                            Color::White => text::puzzle_black_played(lang),
                            Color::Black => text::puzzle_white_played(lang),
                        };
                        view.headline = last
                            .map(|m| {
                                let before = &game.positions()[game.ply_count() - 1];
                                let san = SanPlus::from_move(before.clone(), m).to_string();
                                figurine(&san, before.turn())
                            })
                            .unwrap_or_default();
                        view.text = text::puzzle_find(lang);
                        if let (Help::Piece, Some((from, _))) = (help, answer.and_then(from_to)) {
                            view.text = text::puzzle_look(lang);
                            let mut marks = vec![(from, Mark::Target)];
                            marks.extend(last_marks);
                            view.board = board_view(position.board(), facing, &marks, &[], None);
                        }
                        view.actions = vec![hint, solution];
                    }
                }
                if all > 1 {
                    view.status = format!("{} / {all}", found + 1);
                }
            }
        }
        view
    }
}

/// The side at the bottom of the board.
fn facing(session: &Session) -> Color {
    match session.orientation() {
        board::Orientation::WhiteBottom => Color::White,
        board::Orientation::BlackBottom => Color::Black,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view;
    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::commands::Mode;
    use femtochess_core::preferences::Preferences;
    use femtochess_core::session::{Phase, Settings};
    use femtochess_puzzles::Builder;
    use std::io::Cursor;

    fn t(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// A card of two puzzles: a fork (Lichess's 01243), and a mate in one.
    fn with_puzzles(kept: Option<&str>) -> (Session, Ui) {
        let mut builder = Builder::new();
        let mut add = |id, fen, moves, rating, names: &str| {
            let bits = themes(names.split(' '));
            builder.add(id, fen, moves, rating, bits).expect("added");
        };
        add(
            "01243",
            "r7/pp1Qp1B1/8/3kb3/4q3/8/PP3PP1/5K2 b - - 4 34",
            "e5d6 d7b7 d5e6 b7e4",
            1556,
            "deflection endgame fork skewer",
        );
        add(
            "0000H",
            "r4rk1/pp3ppp/8/2bqp2b/3N4/P2Bn2P/1PPN1P2/R1BQ1RK1 w - - 1 15",
            "d1h5 d5g2",
            916,
            "mateIn1 middlegame",
        );
        let mut bytes = Vec::new();
        builder.write("test", &mut bytes).expect("written");
        let file: Box<dyn femtochess_platform::ReadSeek> = Box::new(Cursor::new(bytes));
        let available = vec![Opponent::HumanLike, Opponent::Strong];
        let mut ui = Ui::new(Preferences::default(), available, 1);
        ui.set_puzzles(Puzzles::open(file).expect("opened"), kept);
        let mut s = Session::new(Settings::default());
        show(&mut s, &mut ui, &Board::new(), 0);
        (s, ui)
    }

    fn show(s: &mut Session, ui: &mut Ui, board: &Board, at: u64) -> Vec<Effect> {
        let codes = codes_from_board(board, Orientation::WhiteBottom);
        let mut effects = s.on_board(&codes, t(at));
        ui.on_board(s);
        effects.extend(ui.puzzle_follow(s, t(at)).0);
        effects
    }

    fn shown(s: &Session, ui: &Ui) -> ReplayView {
        match view(s, ui, "Maia", t(0)) {
            View::Replay(v) => *v,
            other => panic!("no puzzle: {other:?}"),
        }
    }

    fn commands(v: &ReplayView) -> Vec<Command> {
        v.actions.iter().map(|a| a.command).collect()
    }

    fn fork(ui: &mut Ui, s: &mut Session) {
        ui.apply(s, Command::OpenPuzzles, t(0));
        let place = THEMES.iter().position(|t| *t == "fork");
        assert!(ui.apply(s, Command::PickTheme(place), t(0)).puzzles_changed);
        ui.apply(s, Command::NextPuzzle, t(0));
    }

    fn expected(ui: &Ui) -> Board {
        ui.running().expect("a puzzle").solver.expected()
    }

    fn after(ui: &Ui, uci: &str) -> Board {
        let mut position = ui.running().expect("one").solver.game().current().clone();
        let m = uci.parse::<UciMove>().expect("uci").to_move(&position);
        position.play_unchecked(m.expect("legal"));
        position.board().clone()
    }

    /// Without the file, the tile says so and does nothing.
    #[test]
    fn without_puzzles() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        assert_eq!(ui.puzzles_tile(), Err("Not on card".into()));
        ui.apply(&mut s, Command::OpenPuzzles, t(0));
        assert!(matches!(view(&s, &ui, "Maia", t(0)), View::Home(_)));
    }

    #[test]
    fn what_to_train() {
        let (mut s, mut ui) = with_puzzles(None);
        assert_eq!(ui.puzzles_tile(), Ok("1500?".into()));
        ui.apply(&mut s, Command::OpenPuzzles, t(0));
        ui.apply(&mut s, Command::PuzzleLevel(2), t(0));
        ui.apply(&mut s, Command::PuzzleFew(true), t(0));
        ui.apply(&mut s, Command::OpenThemes, t(0));
        let View::Games(list) = view(&s, &ui, "Maia", t(0)) else {
            panic!("the themes")
        };
        assert_eq!(list.items.len(), 1 + THEMES.len() + GROUPS.len());
        ui.apply(&mut s, Command::PickTheme(Some(26)), t(0));
        let View::Puzzles(start) = view(&s, &ui, "Maia", t(0)) else {
            panic!("the first screen")
        };
        assert_eq!(start.theme, "Zugzwang");
        assert!(start.levels[2].selected && start.pieces[1].selected && start.note.is_empty());
        // None like this on the card: said, until another choice.
        ui.apply(&mut s, Command::NextPuzzle, t(0));
        let View::Puzzles(start) = view(&s, &ui, "Maia", t(0)) else {
            panic!("the first screen")
        };
        assert!(!start.note.is_empty());
        // Kept.
        let kept = ui.puzzle_progress().expect("kept").to_toml();
        let (_, again) = with_puzzles(Some(&kept));
        assert_eq!(again.puzzle_progress(), ui.puzzle_progress());
        ui.apply(&mut s, Command::ClosePuzzles, t(0));
        assert!(matches!(view(&s, &ui, "Maia", t(0)), View::Home(_)));
    }

    /// From the pieces set up to the result; the session starts no game meanwhile; the starting
    /// position then does.
    #[test]
    fn a_puzzle_solved_on_the_board() {
        let (mut s, mut ui) = with_puzzles(None);
        fork(&mut ui, &mut s);
        let v = shown(&s, &ui);
        assert_eq!((v.tone, v.title.as_str()), (Tone::Fix, "Set up the puzzle"));
        assert_eq!(commands(&v), [Command::NextPuzzle]);
        assert!(!ui.puzzle_lights().expect("lights").is_empty());
        // Touched and put back: no game starts.
        show(&mut s, &mut ui, &Board::empty(), 100);
        show(&mut s, &mut ui, &Board::new(), 200);
        assert_eq!(shown(&s, &ui).title, "Set up the puzzle");
        let board = expected(&ui);
        show(&mut s, &mut ui, &board, 1000);
        let v = shown(&s, &ui);
        assert_eq!(
            (v.title.as_str(), v.caption.as_str(), v.headline.as_str()),
            ("White to move", "Black played", "♝d6")
        );
        assert_eq!(v.status, "1 / 2");
        assert_eq!(
            ui.puzzle_lights(),
            Some(Vec::new()),
            "no light gives it away"
        );
        let board = after(&ui, "d7b7");
        let effects = show(&mut s, &mut ui, &board, 2000);
        assert_eq!(
            effects.len(),
            2,
            "the move, then the reply to play: {effects:?}"
        );
        let v = shown(&s, &ui);
        assert_eq!((v.tone, v.headline.as_str()), (Tone::Play, "♚e6"));
        assert_eq!(ui.puzzle_lights(), Some(vec![Square::D5, Square::E6]));
        let board = expected(&ui);
        show(&mut s, &mut ui, &board, 3000);
        let board = after(&ui, "b7e4");
        show(&mut s, &mut ui, &board, 4000);
        let v = shown(&s, &ui);
        assert_eq!((v.tone, v.title.as_str()), (Tone::Good, "Solved"));
        assert!(v.status.starts_with("1500? → 1"), "{}", v.status);
        assert_eq!(v.text, "Fork, Skewer, Deflection");
        assert_eq!(commands(&v), [Command::AnalysePuzzle, Command::NextPuzzle]);
        assert_eq!(
            ui.puzzle_progress().map(|p| (p.solved, p.streak)),
            Some((1, 1))
        );
        assert_eq!(
            s.phase(),
            Phase::HumanToMove,
            "the game ready before, suspended"
        );
        show(&mut s, &mut ui, &Board::new(), 9000);
        assert!(!s.suspended() && s.game().ply_count() == 0);
        assert!(matches!(view(&s, &ui, "Maia", t(0)), View::Game(_)));
    }

    /// Another move, then the solution asked: the move shown, played, no more points.
    #[test]
    fn a_puzzle_failed() {
        let (mut s, mut ui) = with_puzzles(None);
        fork(&mut ui, &mut s);
        let board = expected(&ui);
        show(&mut s, &mut ui, &board, 1000);
        let wrong = after(&ui, "d7d6");
        show(&mut s, &mut ui, &wrong, 2000);
        assert_eq!(shown(&s, &ui).title, "White to move");
        // As time passes, the board still.
        let (_, changed) = ui.puzzle_follow(&mut s, t(3100));
        assert!(changed);
        let v = shown(&s, &ui);
        assert_eq!(
            (v.tone, v.title.as_str(), v.fixes.len()),
            (Tone::Fix, "Not this move", 2)
        );
        let failed = ui.puzzle_progress().expect("kept").clone();
        assert!(failed.failed == 1 && failed.rating.rating < 1500.0);
        show(&mut s, &mut ui, &board, 4000);
        let applied = ui.apply(&mut s, Command::PuzzleHint, t(5000));
        assert!(!applied.puzzles_changed);
        assert_eq!(ui.puzzle_lights(), Some(vec![Square::D7]));
        ui.apply(&mut s, Command::PuzzleSolution, t(5000));
        let v = shown(&s, &ui);
        assert_eq!((v.tone, v.from_to.as_str()), (Tone::Play, "d7 → b7"));
        for uci in ["d7b7", "b7e4"] {
            let board = after(&ui, uci);
            show(&mut s, &mut ui, &board, 6000);
            let board = expected(&ui);
            show(&mut s, &mut ui, &board, 7000);
        }
        assert_eq!(shown(&s, &ui).title, "Finished");
        assert_eq!(ui.puzzle_progress(), Some(&failed));
        // The next one, then back Home: the session as before.
        ui.apply(&mut s, Command::NextPuzzle, t(8000));
        ui.apply(&mut s, Command::ClosePuzzles, t(8000));
        assert!(matches!(view(&s, &ui, "Maia", t(0)), View::Puzzles(_)));
        assert!(!s.suspended());
    }

    /// Analysed once solved, Home after; no game saved.
    #[test]
    fn analysed_after() {
        let (mut s, mut ui) = with_puzzles(None);
        fork(&mut ui, &mut s);
        let board = expected(&ui);
        show(&mut s, &mut ui, &board, 1000);
        for uci in ["d7b7", "b7e4"] {
            let board = after(&ui, uci);
            show(&mut s, &mut ui, &board, 2000);
            let board = expected(&ui);
            show(&mut s, &mut ui, &board, 3000);
        }
        let effects = ui.apply(&mut s, Command::AnalysePuzzle, t(4000)).effects;
        assert!(effects.iter().any(|e| matches!(e, Effect::Analyze { .. })));
        assert!(matches!(view(&s, &ui, "Maia", t(0)), View::Analysis(_)));
        let effects = ui.apply(&mut s, Command::Home, t(5000)).effects;
        assert!(!effects.iter().any(|e| matches!(e, Effect::GameFinished(_))));
        assert_eq!(s.mode(), Mode::Normal);
    }

    /// The board lost and back; a phone app or the clock at rest, as for a game.
    #[test]
    fn the_board_lost() {
        let (mut s, mut ui) = with_puzzles(None);
        fork(&mut ui, &mut s);
        let board = expected(&ui);
        show(&mut s, &mut ui, &board, 1000);
        s.on_board_lost(t(2000));
        assert_eq!(shown(&s, &ui).title, "Board disconnected");
        show(&mut s, &mut ui, &board, 3000);
        assert_eq!(shown(&s, &ui).title, "White to move");
        ui.activity(t(3000));
        ui.rest(&s, t(3_000_000));
        assert!(!ui.resting(), "thinking");
        ui.phone_connected(&mut s, t(4000));
        ui.phone_disconnected(&mut s, t(5000));
        assert!(ui.room.is_none() && !s.suspended());
    }
}
