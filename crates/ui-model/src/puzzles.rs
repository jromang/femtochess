//! The puzzles' screens (#100): the theme, the level and how many pieces, then the puzzles one
//! after the other, solved on the board: the position to set up (the next puzzle is the closest
//! to the pieces already there), the move to find, the reply to play, the result.
//!
//! While a puzzle is on the board the session is suspended: its board is read here
//! ([`Ui::puzzle_follow`]), and no game starts from it.

use std::time::Duration;

use femtochess_core::board;
use femtochess_core::puzzle::{Help, Level, News, Progress, Solver, Stage};
use femtochess_core::session::{Effect, Session};
use femtochess_core::shakmaty::{Color, Position, Square};
use femtochess_puzzles::{Puzzle, Request, THEMES, Wanted, themes};

use crate::analysis::line_text;
use crate::command::PuzzleCommand;
use crate::navigation::Touch;
use crate::training::{
    TrainingChoice, TrainingView, facing, fixing_view, position_view, said, show_last, show_move,
    show_piece,
};
use crate::vintage::{RowSide, Text, VintageItem, VintageRow};
use crate::{
    Action, Applied, Command, GamesView, Opponent, RatingSource, ReplayView, Tone, Ui, View, text,
};

/// The pieces of a puzzle that is quick to set up.
const FEW: u32 = 10;
/// The rating a player without one starts from.
const FIRST_GUESS: u32 = 1500;
/// The themes in groups: the headings, and each one's first theme.
const GROUPS: [(Text, usize); 3] = [
    (text::puzzle_mates, 0),
    (text::puzzle_tactics, 7),
    (text::puzzle_stages, 27),
];

/// The puzzles' screens, while they are open.
#[derive(Clone, Debug, Default)]
pub(crate) struct Room {
    /// The list of themes is open.
    themes: bool,
    /// The card is asked for a puzzle.
    asked: bool,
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

fn rating_text(progress: &Progress) -> String {
    let rating = progress.rating.rating.round() as u32;
    let doubt = if progress.rating.provisional() {
        "?"
    } else {
        ""
    };
    format!("{rating}{doubt}")
}

impl Ui {
    /// The rating a player who has done no puzzle starts from: theirs, when it is known.
    pub fn first_guess(&self) -> u32 {
        let rating = self.player_rating();
        match rating.source {
            RatingSource::Maia => FIRST_GUESS,
            _ => rating.elo,
        }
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
        self.stack.puzzles.as_ref()?.running.as_ref()
    }

    /// Opens the puzzles, when the card has them.
    pub(crate) fn open_puzzles(&mut self) {
        if self.progress.is_some() {
            self.stack.puzzles = Some(Room::default());
        }
    }

    /// A command of the puzzles' screens, while they are open.
    pub(crate) fn puzzle_command(&mut self, command: PuzzleCommand, touch: &mut Touch<'_>) {
        let (session, now) = (&mut *touch.session, touch.now);
        let applied = &mut touch.applied;
        let gaia = self.offers(Opponent::Strong);
        let Some(room) = self.stack.puzzles.as_mut() else {
            return;
        };
        match command {
            PuzzleCommand::ClosePuzzles => {
                if room.running.take().is_some() {
                    applied.effects = session.leave(self.prefs.mode, now);
                    self.enter_home(session);
                } else if !std::mem::take(&mut room.themes) {
                    self.stack.puzzles = None;
                }
            }
            PuzzleCommand::OpenThemes => room.themes = true,
            PuzzleCommand::PickTheme(theme) => {
                let theme = theme.and_then(|i| THEMES.get(i)).map(ToString::to_string);
                self.puzzle_choice(applied, |progress| progress.theme = theme);
            }
            PuzzleCommand::PuzzleLevel(i) => {
                if let Some(&level) = Level::ALL.get(i) {
                    self.puzzle_choice(applied, |progress| progress.level = level);
                }
            }
            PuzzleCommand::PuzzleFew(few) => {
                self.puzzle_choice(applied, |progress| progress.few = few);
            }
            PuzzleCommand::NextPuzzle => applied.puzzle = self.next_puzzle(session),
            PuzzleCommand::PuzzleHint | PuzzleCommand::PuzzleSolution => {
                if let Some(running) = room.running.as_mut() {
                    let news = if command == PuzzleCommand::PuzzleHint {
                        running.solver.hint()
                    } else {
                        running.solver.solution()
                    };
                    (applied.effects, applied.puzzles_changed) = self.puzzle_news(news);
                }
            }
            PuzzleCommand::AnalysePuzzle => {
                if gaia
                    && let Some(running) = &room.running
                    && !running.solver.game().current().legal_moves().is_empty()
                {
                    let game = running.solver.game().clone();
                    let facing = facing(session);
                    self.stack.puzzles = None;
                    applied.effects =
                        self.analyse_game(session, &game, game.ply_count(), facing, now);
                }
            }
        }
    }

    fn puzzle_choice(&mut self, applied: &mut Applied, choose: impl FnOnce(&mut Progress)) {
        if let (Some(room), Some(progress)) = (self.stack.puzzles.as_mut(), self.progress.as_mut())
        {
            choose(progress);
            room.themes = false;
            room.none = false;
            applied.puzzles_changed = true;
        }
    }

    /// Asks the card for the next puzzle: as chosen, the closest to the pieces on the board.
    fn next_puzzle(&mut self, session: &Session) -> Option<Request> {
        let (Some(room), Some(progress)) = (self.stack.puzzles.as_mut(), &self.progress) else {
            return None;
        };
        if std::mem::replace(&mut room.asked, true) {
            return None;
        }
        // The one left without an answer is not proposed again at once.
        let left = room.running.as_ref().map(|r| r.puzzle.id.clone());
        let random = self.random;
        self.random.draw();
        Some(Request {
            wanted: Wanted {
                rating: progress.wanted(),
                themes: progress.theme.as_deref().map_or(0, |t| themes([t])),
                pieces: progress.few.then_some(FEW),
            },
            board: session
                .board_seen(session.orientation())
                .unwrap_or_default(),
            seen: progress.recent().iter().cloned().chain(left).collect(),
            random,
        })
    }

    /// The card's answer: the session is suspended while the puzzle lasts. Nothing when the
    /// player has left the puzzles meanwhile.
    pub(crate) fn on_puzzle(
        &mut self,
        session: &mut Session,
        puzzle: Option<Puzzle>,
        now: Duration,
    ) -> Vec<Effect> {
        let (Some(room), Some(progress)) = (self.stack.puzzles.as_mut(), &self.progress) else {
            return Vec::new();
        };
        if !std::mem::take(&mut room.asked) {
            return Vec::new();
        }
        let running = puzzle.and_then(|puzzle| {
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
                self.show_game();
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
    pub(crate) fn puzzle_follow(
        &mut self,
        session: &mut Session,
        now: Duration,
    ) -> (Vec<Effect>, bool) {
        let nothing = (Vec::new(), false);
        if session.board_lost() {
            return nothing;
        }
        let Some(running) = self.stack.puzzles.as_mut().and_then(|r| r.running.as_mut()) else {
            return nothing;
        };
        let Some(seen) = session.board_seen(session.orientation()) else {
            return nothing;
        };
        if running.solver.stage() == Stage::Solved
            && board::start_orientation(&board::codes_from_board(&seen, session.orientation()))
                .is_some()
        {
            self.stack.puzzles = None;
            self.show_game();
            return (session.leave(self.prefs.mode, now), false);
        }
        let news = running.solver.follow(&seen, now);
        self.puzzle_news(news)
    }

    fn puzzle_news(&mut self, news: Vec<News>) -> (Vec<Effect>, bool) {
        let mut scored = false;
        for news in &news {
            if let News::Scored(solved) = news {
                let running = self.stack.puzzles.as_ref().and_then(|r| r.running.as_ref());
                if let (Some(running), Some(progress)) = (running, self.progress.as_mut()) {
                    progress.score(&running.puzzle.id, running.puzzle.rating, *solved);
                    scored = true;
                }
            }
        }
        let effects = news.iter().filter_map(said).map(Effect::Announce).collect();
        (effects, scored)
    }

    /// The squares the board's lights show for the puzzle: those to correct, the reply to play,
    /// the help asked.
    pub fn puzzle_lights(&self) -> Option<Vec<Square>> {
        Some(self.running()?.solver.lights())
    }

    /// The puzzles' screen, while one is open.
    pub(crate) fn puzzles_screen(&self, room: &Room, session: &Session) -> Option<View> {
        let progress = self.progress.as_ref()?;
        Some(match &room.running {
            Some(running) => View::Replay(Box::new(self.running_view(session, running, progress))),
            None if room.themes => View::Games(self.themes_view(progress)),
            None => View::Training(self.start_view(room, progress)),
        })
    }

    fn start_view(&self, room: &Room, progress: &Progress) -> TrainingView {
        let lang = self.language();
        let level = |i: usize, label| {
            (
                label,
                progress.level == Level::ALL[i],
                Command::PuzzleLevel(i),
            )
        };
        TrainingView {
            title: text::puzzles(lang),
            status: rating_text(progress),
            subject_label: text::puzzle_theme(lang),
            subject: match &progress.theme {
                Some(theme) => text::theme(lang, theme),
                None => text::puzzle_any(lang),
            },
            choose: Command::OpenThemes,
            choices: [
                TrainingChoice::new(
                    text::puzzle_level(lang),
                    [
                        level(0, text::puzzle_easier(lang)),
                        level(1, text::puzzle_mine(lang)),
                        level(2, text::puzzle_harder(lang)),
                    ],
                ),
                TrainingChoice::new(
                    text::puzzle_pieces(lang),
                    [
                        (
                            text::puzzle_pieces_any(lang),
                            !progress.few,
                            Command::PuzzleFew(false),
                        ),
                        (
                            text::puzzle_pieces_few(lang),
                            progress.few,
                            Command::PuzzleFew(true),
                        ),
                    ],
                ),
            ],
            start: text::start(lang),
            begin: Command::NextPuzzle,
            // No puzzle is as asked: said there until another choice.
            note: if room.none {
                text::puzzle_none(lang)
            } else {
                String::new()
            },
            back: Command::ClosePuzzles,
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
                items.push(VintageItem::Heading(heading(lang)));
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
            tab_commands: Vec::new(),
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
        let hint = Action::new(text::hint(lang), Command::PuzzleHint);
        let solution = Action::new(text::puzzle_solution(lang), Command::PuzzleSolution);
        if let Some(mut view) = fixing_view(lang, session, solver, Command::ClosePuzzles) {
            match solver.stage() {
                _ if session.board_lost() => {}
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
                _ => {}
            }
            return view;
        }
        let mut view = position_view(session, solver, Command::ClosePuzzles);
        let (found, all) = solver.found();
        match solver.stage() {
            Stage::Reply(m) => {
                show_move(lang, session, solver, &mut view, m);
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
                let to_move = match position.turn() {
                    Color::White => text::white_to_move(lang),
                    Color::Black => text::black_to_move(lang),
                };
                match (solver.help(), solver.answer()) {
                    (Help::Move, Some(m)) => {
                        show_move(lang, session, solver, &mut view, m);
                        view.title = text::replay_play(lang);
                    }
                    (help, _) => {
                        view.title = to_move;
                        show_last(lang, solver, &mut view);
                        view.text = text::puzzle_find(lang);
                        if help == Help::Piece {
                            show_piece(lang, session, solver, &mut view);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Found, view};
    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::commands::Mode;
    use femtochess_core::preferences::Preferences;
    use femtochess_core::session::{Phase, Settings};
    use femtochess_core::shakmaty::Board;
    use femtochess_core::shakmaty::uci::UciMove;
    use femtochess_puzzles::{Builder, Puzzles};
    use std::io::Cursor;

    const EN: crate::Language = crate::Language::En;

    fn t(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// A card of two puzzles: a fork (Lichess's 01243), and a mate in one.
    fn card() -> Puzzles<Cursor<Vec<u8>>> {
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
        Puzzles::open(Cursor::new(bytes)).expect("opened")
    }

    fn with_puzzles(kept: Option<&str>) -> (Session, Ui) {
        let available = vec![Opponent::HumanLike, Opponent::Strong];
        let mut ui = Ui::new(Preferences::default(), available, 1);
        let guess = ui.first_guess();
        ui.found(Found::Puzzles(match kept {
            Some(text) => Progress::from_toml(text, guess).0,
            None => Progress::new(guess),
        }));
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

    /// The next puzzle, picked on the card.
    fn next(ui: &mut Ui, s: &mut Session, now: Duration) {
        let asked = ui.apply(s, Command::NextPuzzle, now).puzzle;
        let puzzle = card().answer(asked.expect("a request")).expect("read");
        ui.on_puzzle(s, puzzle, now);
    }

    fn fork(ui: &mut Ui, s: &mut Session) {
        ui.apply(s, Command::OpenPuzzles, t(0));
        let place = THEMES.iter().position(|t| *t == "fork");
        assert!(ui.apply(s, Command::PickTheme(place), t(0)).puzzles_changed);
        next(ui, s, t(0));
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
        assert_eq!(ui.puzzles_tile(), Err(text::puzzles_missing(EN)));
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
        let View::Training(start) = view(&s, &ui, "Maia", t(0)) else {
            panic!("the first screen")
        };
        assert_eq!(start.subject, text::theme(EN, "zugzwang"));
        assert!(
            start.choices[0].options[2].selected
                && start.choices[1].options[1].selected
                && start.note.is_empty()
        );
        // None like this on the card: said, until another choice.
        next(&mut ui, &mut s, t(0));
        let View::Training(start) = view(&s, &ui, "Maia", t(0)) else {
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

    /// The card is asked once at a time, and its answer counts for nothing once the player has
    /// left.
    #[test]
    fn the_card_answers_later() {
        let (mut s, mut ui) = with_puzzles(None);
        ui.apply(&mut s, Command::OpenPuzzles, t(0));
        let request = ui.apply(&mut s, Command::NextPuzzle, t(0)).puzzle;
        let puzzle = card().answer(request.expect("a request")).expect("read");
        assert!(puzzle.is_some());
        assert!(matches!(view(&s, &ui, "Maia", t(0)), View::Training(_)));
        let again = ui.apply(&mut s, Command::NextPuzzle, t(10));
        assert!(again.puzzle.is_none(), "already asked");
        ui.apply(&mut s, Command::ClosePuzzles, t(20));
        ui.on_puzzle(&mut s, puzzle.clone(), t(30));
        ui.apply(&mut s, Command::OpenPuzzles, t(40));
        ui.on_puzzle(&mut s, puzzle, t(50));
        assert!(matches!(view(&s, &ui, "Maia", t(60)), View::Training(_)));
        assert!(!s.suspended());
    }

    /// From the pieces set up to the result; the session starts no game meanwhile; the starting
    /// position then does.
    #[test]
    fn a_puzzle_solved_on_the_board() {
        let (mut s, mut ui) = with_puzzles(None);
        fork(&mut ui, &mut s);
        let v = shown(&s, &ui);
        assert_eq!((v.tone, &v.title), (Tone::Fix, &text::puzzle_set_up(EN)));
        assert_eq!(commands(&v), [Command::NextPuzzle]);
        assert!(!ui.puzzle_lights().expect("lights").is_empty());
        // Touched and put back: no game starts.
        show(&mut s, &mut ui, &Board::empty(), 100);
        show(&mut s, &mut ui, &Board::new(), 200);
        assert_eq!(shown(&s, &ui).title, text::puzzle_set_up(EN));
        let board = expected(&ui);
        show(&mut s, &mut ui, &board, 1000);
        let v = shown(&s, &ui);
        assert_eq!(
            (v.title, v.caption, v.headline.as_str()),
            (
                text::white_to_move(EN),
                text::puzzle_black_played(EN),
                "♝d6"
            )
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
        assert_eq!((v.tone, &v.title), (Tone::Good, &text::puzzle_solved(EN)));
        assert!(v.status.starts_with("1500? → 1"), "{}", v.status);
        let themes = ["fork", "skewer", "deflection"].map(|theme| text::theme(EN, theme));
        assert_eq!(v.text, themes.join(", "));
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
        assert_eq!(shown(&s, &ui).title, text::white_to_move(EN));
        // As time passes, the board still.
        let (_, changed) = ui.puzzle_follow(&mut s, t(3100));
        assert!(changed);
        let v = shown(&s, &ui);
        assert_eq!(
            (v.tone, v.title, v.fixes.len()),
            (Tone::Fix, text::puzzle_wrong(EN), 2)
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
        assert_eq!(shown(&s, &ui).title, text::puzzle_over(EN));
        assert_eq!(ui.puzzle_progress(), Some(&failed));
        // The next one, then back Home: the session as before.
        next(&mut ui, &mut s, t(8000));
        ui.apply(&mut s, Command::ClosePuzzles, t(8000));
        assert!(matches!(view(&s, &ui, "Maia", t(0)), View::Training(_)));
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
        assert_eq!(shown(&s, &ui).title, text::board_disconnected(EN));
        show(&mut s, &mut ui, &board, 3000);
        assert_eq!(shown(&s, &ui).title, text::white_to_move(EN));
        ui.activity(t(3000));
        ui.rest(&s, t(3_000_000));
        assert!(!ui.resting(), "thinking");
        ui.phone_connected(&mut s, t(4000));
        ui.phone_disconnected(&mut s, t(5000));
        assert!(ui.stack.puzzles.is_none() && !s.suspended());
    }
}
